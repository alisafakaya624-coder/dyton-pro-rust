#!/usr/bin/env python3
"""
DYTON PRO+ — Live .so Hot-Swap Loader GUI (PyQt6)
Zero-restart Linux dlopen/dlclose client loader with automatic old-.so eviction.
"""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

from PyQt6.QtCore import Qt, QThread, QTimer, pyqtSignal, QPoint
from PyQt6.QtGui import QColor, QFont, QLinearGradient, QPainter, QPen, QBrush
from PyQt6.QtWidgets import (
    QApplication,
    QComboBox,
    QFileDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QMainWindow,
    QProgressBar,
    QPushButton,
    QTextEdit,
    QVBoxLayout,
    QWidget,
    QGraphicsDropShadowEffect,
)

REPO_DIR = Path(__file__).resolve().parent.parent
HORIZON_HOME = Path(os.environ.get("HORIZON_HOME", str(Path.home() / ".local/share/horizon")))
HORIZON_RUST_BIN = Path.home() / ".local/share/horizon-launcher/rust/1.99.1-x86_64-unknown-linux-gnu/bin"

INSTANCES = {
    "Her İki Instance (horizon + horizon-m)": [
        HORIZON_HOME,
        HORIZON_HOME / "instances/horizon-m",
    ],
    "horizon (Varsayılan)": [HORIZON_HOME],
    "horizon-m (Horizon'ım)": [HORIZON_HOME / "instances/horizon-m"],
}


def short_sha256(path: Path) -> str:
    try:
        h = hashlib.sha256()
        with open(path, "rb") as f:
            while chunk := f.read(65536):
                h.update(chunk)
        return h.hexdigest()[:10]
    except Exception:
        return "----------"


class BuildAndSwapWorker(QThread):
    log_signal = pyqtSignal(str, str)  # (tag, message)
    progress_signal = pyqtSignal(int)
    done_signal = pyqtSignal(bool, str)

    def __init__(self, target_instances: list[Path], custom_so: Path | None = None):
        super().__init__()
        self.target_instances = target_instances
        self.custom_so = custom_so

    def run(self):
        try:
            if self.custom_so is not None:
                so_src = self.custom_so
                self.log_signal.emit("SWAP", f"Harici .so seçildi: {so_src.name}")
                self.progress_signal.emit(45)
            else:
                self.log_signal.emit("BUILD", "Horizon rustc 1.99.1 ile libdyton_pro.so derleniyor...")
                self.progress_signal.emit(12)
                env = os.environ.copy()
                if HORIZON_RUST_BIN.is_dir():
                    env["PATH"] = f"{HORIZON_RUST_BIN}:{env.get('PATH', '')}"
                    env["RUSTC"] = str(HORIZON_RUST_BIN / "rustc")
                    cargo_bin = str(HORIZON_RUST_BIN / "cargo")
                else:
                    cargo_bin = "cargo"
                # Separate target dir so Horizon's rustc 1.99.1 cache never fights system rustc 1.97
                env["CARGO_TARGET_DIR"] = str(REPO_DIR / "target_hotswap")
                cmd = [cargo_bin, "build", "--release", "--lib"]
                proc = subprocess.Popen(
                    cmd,
                    cwd=str(REPO_DIR),
                    env=env,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                    text=True,
                    bufsize=1,
                )
                pct = 15
                assert proc.stdout is not None
                for raw_line in proc.stdout:
                    line = raw_line.rstrip()
                    if not line:
                        continue
                    if "Compiling" in line:
                        pct = min(72, pct + 14)
                        self.progress_signal.emit(pct)
                        self.log_signal.emit("BUILD", line)
                    elif "Finished" in line:
                        self.progress_signal.emit(78)
                        self.log_signal.emit("OK", line)
                    elif "error" in line.lower():
                        self.log_signal.emit("ERR", line)
                rc = proc.wait()
                if rc != 0:
                    self.done_signal.emit(False, f"Cargo build hata koduyla durdu ({rc}).")
                    return
                so_src = REPO_DIR / "target_hotswap/release/libdyton_pro.so"
                if not so_src.is_file():
                    self.done_signal.emit(False, f"Üretilen .so bulunamadı: {so_src}")
                    return

            sha = short_sha256(so_src)
            ts = int(time.time() * 1000)
            nonce = f"{ts}_{sha}"
            self.progress_signal.emit(85)

            for inst in self.target_instances:
                if not inst.exists():
                    continue
                hot_dir = inst / "hot_mods"
                hot_dir.mkdir(parents=True, exist_ok=True)
                dest_so = hot_dir / f"libdyton_pro_{ts}_{sha}.so"
                shutil.copy2(so_src, dest_so)
                cmd_file = hot_dir / "command.txt"
                tmp_file = hot_dir / "command.txt.tmp"
                tmp_file.write_text(f"LOAD {nonce} {dest_so}\n", encoding="utf-8")
                tmp_file.replace(cmd_file)
                self.log_signal.emit("SWAP", f"[{inst.name}] Sinyal gönderildi -> {dest_so.name}")

            self.progress_signal.emit(94)
            # Wait briefly for live game confirmation via status.json
            confirmed = False
            deadline = time.time() + 3.5
            while time.time() < deadline:
                for inst in self.target_instances:
                    st_path = inst / "hot_mods/status.json"
                    if st_path.is_file():
                        try:
                            st = json.loads(st_path.read_text(encoding="utf-8"))
                            if st.get("last_nonce") == nonce:
                                if st.get("last_error"):
                                    self.log_signal.emit("ERR", f"Oyun hatası: {st['last_error']}")
                                    self.done_signal.emit(False, st["last_error"])
                                    return
                                ev = st.get("last_event", "HOT-SWAP OK")
                                self.log_signal.emit("OK", f"[{inst.name}] CANLI ONAY: {ev}")
                                confirmed = True
                                break
                        except Exception:
                            pass
                if confirmed:
                    break
                time.sleep(0.15)

            self.progress_signal.emit(100)
            if confirmed:
                self.done_signal.emit(True, f"Canlı Hot-Swap tamamlandı (eski .so çıkarıldı, SHA {sha})!")
            else:
                self.done_signal.emit(
                    True,
                    f"Yeni .so hazırlandı ({sha}). Oyun açıksa 1 saniye içinde otomatik yüklenecek.",
                )
        except Exception as exc:
            self.log_signal.emit("ERR", str(exc))
            self.done_signal.emit(False, str(exc))


class NeonFrame(QFrame):
    """Custom dark obsidian card with crisp gradient neon border."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.phase = 0.0

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        rect = self.rect().adjusted(1, 1, -1, -1)

        # Deep obsidian glass background
        bg = QLinearGradient(0, 0, self.width(), self.height())
        bg.setColorAt(0.0, QColor(12, 16, 26, 248))
        bg.setColorAt(0.55, QColor(15, 20, 32, 248))
        bg.setColorAt(1.0, QColor(10, 14, 22, 250))
        painter.setBrush(QBrush(bg))

        # Subtle neon cyan -> coral-orange rim
        border = QLinearGradient(0, 0, self.width(), self.height())
        border.setColorAt(0.0, QColor(56, 189, 248, 190))
        border.setColorAt(0.5, QColor(99, 102, 241, 140))
        border.setColorAt(1.0, QColor(249, 115, 22, 190))
        painter.setPen(QPen(QBrush(border), 1.6))
        painter.drawRoundedRect(rect, 16, 16)


class DytonLoaderWindow(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("DYTON PRO+ // LIVE HOT-SWAP LOADER")
        self.setFixedSize(840, 590)
        self.setWindowFlags(Qt.WindowType.FramelessWindowHint | Qt.WindowType.Window)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
        self._drag_pos: QPoint | None = None
        self.worker: BuildAndSwapWorker | None = None
        self._pulse_on = True

        self._build_ui()
        self._apply_styles()

        self.poll_timer = QTimer(self)
        self.poll_timer.timeout.connect(self.refresh_live_status)
        self.poll_timer.start(450)
        self.refresh_live_status()

    def _build_ui(self):
        root = QWidget(self)
        self.setCentralWidget(root)
        outer = QVBoxLayout(root)
        outer.setContentsMargins(10, 10, 10, 10)

        self.shell = NeonFrame(root)
        shadow = QGraphicsDropShadowEffect(self)
        shadow.setBlurRadius(28)
        shadow.setColor(QColor(0, 0, 0, 185))
        shadow.setOffset(0, 6)
        self.shell.setGraphicsEffect(shadow)
        outer.addWidget(self.shell)

        layout = QVBoxLayout(self.shell)
        layout.setContentsMargins(22, 16, 22, 18)
        layout.setSpacing(14)

        # --- Top Titlebar ---
        top_bar = QHBoxLayout()
        top_bar.setSpacing(10)

        self.led_label = QLabel("●")
        self.led_label.setObjectName("statusLed")
        top_bar.addWidget(self.led_label)

        title_col = QVBoxLayout()
        title_col.setSpacing(1)
        title = QLabel("DYTON PRO+  //  LIVE .SO HOT-SWAP LOADER")
        title.setObjectName("titleLabel")
        subtitle = QLabel("Zero-Restart Linux dlopen / dlclose Engine  •  Otomatik Eski Dosya Çıkarma")
        subtitle.setObjectName("subtitleLabel")
        title_col.addWidget(title)
        title_col.addWidget(subtitle)
        top_bar.addLayout(title_col)
        top_bar.addStretch()

        self.instance_combo = QComboBox()
        self.instance_combo.setObjectName("instanceCombo")
        self.instance_combo.addItems(list(INSTANCES.keys()))
        self.instance_combo.setMinimumWidth(235)
        top_bar.addWidget(self.instance_combo)

        btn_min = QPushButton("—")
        btn_min.setObjectName("winBtn")
        btn_min.setFixedSize(30, 28)
        btn_min.clicked.connect(self.showMinimized)
        top_bar.addWidget(btn_min)

        btn_close = QPushButton("✕")
        btn_close.setObjectName("winCloseBtn")
        btn_close.setFixedSize(30, 28)
        btn_close.clicked.connect(self.close)
        top_bar.addWidget(btn_close)
        layout.addLayout(top_bar)

        # --- Live Telemetry Cards ---
        cards_row = QHBoxLayout()
        cards_row.setSpacing(12)

        self.card_game, self.val_game = self._make_card("OYUN DURUMU", "KONTROL EDİLİYOR...")
        self.card_mode, self.val_mode = self._make_card("AKTİF ÇEKİRDEK", "BUILTIN")
        self.card_gen, self.val_gen = self._make_card("JENERASYON", "GEN #0")
        self.card_so, self.val_so = self._make_card("YÜKLÜ PAYLOAD", "Yerleşik (Builtin)")

        cards_row.addWidget(self.card_game, 2)
        cards_row.addWidget(self.card_mode, 2)
        cards_row.addWidget(self.card_gen, 1)
        cards_row.addWidget(self.card_so, 3)
        layout.addLayout(cards_row)

        # --- Primary & Secondary Action Buttons ---
        btn_row_1 = QHBoxLayout()
        btn_row_1.setSpacing(12)

        self.btn_hotswap = QPushButton("⚡  DERLE & CANLI YÜKLE (HOT-SWAP)")
        self.btn_hotswap.setObjectName("primaryBtn")
        self.btn_hotswap.setFixedHeight(48)
        self.btn_hotswap.clicked.connect(self.on_build_and_hotswap)
        btn_row_1.addWidget(self.btn_hotswap, 3)

        self.btn_pick_so = QPushButton("📂  HAZIR .SO YÜKLE")
        self.btn_pick_so.setObjectName("secondaryBtn")
        self.btn_pick_so.setFixedHeight(48)
        self.btn_pick_so.clicked.connect(self.on_pick_and_swap)
        btn_row_1.addWidget(self.btn_pick_so, 1)
        layout.addLayout(btn_row_1)

        btn_row_2 = QHBoxLayout()
        btn_row_2.setSpacing(10)

        self.btn_unload = QPushButton("⏏  ESKİ MODU ÇIKAR (UNLOAD)")
        self.btn_unload.setObjectName("dangerBtn")
        self.btn_unload.setFixedHeight(38)
        self.btn_unload.clicked.connect(self.on_unload_mod)
        btn_row_2.addWidget(self.btn_unload, 2)

        self.btn_builtin = QPushButton("↩  BUILTIN'E DÖN")
        self.btn_builtin.setObjectName("ghostBtn")
        self.btn_builtin.setFixedHeight(38)
        self.btn_builtin.clicked.connect(self.on_revert_builtin)
        btn_row_2.addWidget(self.btn_builtin, 1)

        self.btn_cfg = QPushButton("🔄  CONFIG RELOAD")
        self.btn_cfg.setObjectName("ghostBtn")
        self.btn_cfg.setFixedHeight(38)
        self.btn_cfg.clicked.connect(self.on_config_reload)
        btn_row_2.addWidget(self.btn_cfg, 1)

        self.btn_turbo = QPushButton("🚀  TURBO BAŞLAT")
        self.btn_turbo.setObjectName("accentBtn")
        self.btn_turbo.setFixedHeight(38)
        self.btn_turbo.clicked.connect(self.on_launch_turbo)
        btn_row_2.addWidget(self.btn_turbo, 1)
        layout.addLayout(btn_row_2)

        # --- Progress Bar ---
        self.progress = QProgressBar()
        self.progress.setObjectName("neonProgress")
        self.progress.setFixedHeight(10)
        self.progress.setRange(0, 100)
        self.progress.setValue(0)
        self.progress.setTextVisible(False)
        layout.addWidget(self.progress)

        # --- Terminal Console ---
        self.console = QTextEdit()
        self.console.setObjectName("consoleLog")
        self.console.setReadOnly(True)
        self.console.setFont(QFont("DejaVu Sans Mono", 9))
        layout.addWidget(self.console, 1)

        # --- Footer ---
        footer = QHBoxLayout()
        self.footer_info = QLabel("Durum: Hazır — Oyun açıkken tek tıkla yeni sürümü yükleyebilirsin.")
        self.footer_info.setObjectName("footerLabel")
        footer.addWidget(self.footer_info)
        footer.addStretch()
        abi_badge = QLabel("ABI v1 • rustc 1.99.1")
        abi_badge.setObjectName("abiBadge")
        footer.addWidget(abi_badge)
        layout.addLayout(footer)

        self.append_log("INFO", "DYTON PRO+ Live Hot-Swap Loader hazır.")
        self.append_log("INFO", "Yeni .so yüklendiğinde eski .so otomatik dlclose edilir ve diskten silinir.")

    def _make_card(self, label_text: str, value_text: str) -> tuple[QFrame, QLabel]:
        card = QFrame()
        card.setObjectName("statCard")
        v = QVBoxLayout(card)
        v.setContentsMargins(12, 10, 12, 10)
        v.setSpacing(4)
        lbl = QLabel(label_text)
        lbl.setObjectName("cardTitle")
        val = QLabel(value_text)
        val.setObjectName("cardValue")
        v.addWidget(lbl)
        v.addWidget(val)
        return card, val

    def _apply_styles(self):
        self.setStyleSheet(
            """
            #titleLabel {
                color: #F8FAFC;
                font-size: 16px;
                font-weight: 800;
                letter-spacing: 0.8px;
            }
            #subtitleLabel {
                color: #94A3B8;
                font-size: 11px;
            }
            #statusLed {
                color: #22C55E;
                font-size: 20px;
            }
            #instanceCombo {
                background: #131B2E;
                color: #E2E8F0;
                border: 1px solid #334155;
                border-radius: 8px;
                padding: 5px 10px;
                font-size: 12px;
            }
            #instanceCombo QAbstractItemView {
                background: #0F172A;
                color: #E2E8F0;
                selection-background-color: #1D4ED8;
            }
            #winBtn, #winCloseBtn {
                background: #161F33;
                color: #CBD5E1;
                border: 1px solid #2A3650;
                border-radius: 8px;
                font-weight: bold;
            }
            #winBtn:hover { background: #23314F; color: #FFFFFF; }
            #winCloseBtn:hover { background: #DC2626; border-color: #EF4444; color: #FFFFFF; }
            #statCard {
                background: rgba(20, 27, 44, 215);
                border: 1px solid rgba(56, 189, 248, 55);
                border-radius: 11px;
            }
            #cardTitle {
                color: #64748B;
                font-size: 10px;
                font-weight: 700;
                letter-spacing: 0.9px;
            }
            #cardValue {
                color: #F1F5F9;
                font-size: 13px;
                font-weight: 700;
            }
            #primaryBtn {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
                    stop:0 #0284C7, stop:0.55 #2563EB, stop:1 #F97316);
                color: #FFFFFF;
                border: none;
                border-radius: 11px;
                font-size: 14px;
                font-weight: 800;
                letter-spacing: 0.5px;
            }
            #primaryBtn:hover {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
                    stop:0 #0EA5E9, stop:0.55 #3B82F6, stop:1 #FB923C);
            }
            #primaryBtn:disabled {
                background: #1E293B;
                color: #64748B;
            }
            #secondaryBtn {
                background: #17233A;
                color: #38BDF8;
                border: 1px solid #0284C7;
                border-radius: 11px;
                font-size: 12px;
                font-weight: 700;
            }
            #secondaryBtn:hover { background: #1E3252; color: #FFFFFF; }
            #dangerBtn {
                background: rgba(153, 27, 27, 150);
                color: #FCA5A5;
                border: 1px solid #DC2626;
                border-radius: 9px;
                font-size: 12px;
                font-weight: 700;
            }
            #dangerBtn:hover { background: #DC2626; color: #FFFFFF; }
            #ghostBtn {
                background: #131C2F;
                color: #CBD5E1;
                border: 1px solid #2D3B55;
                border-radius: 9px;
                font-size: 12px;
                font-weight: 600;
            }
            #ghostBtn:hover { background: #1E2C47; color: #FFFFFF; border-color: #38BDF8; }
            #accentBtn {
                background: rgba(234, 88, 12, 160);
                color: #FFEDD5;
                border: 1px solid #F97316;
                border-radius: 9px;
                font-size: 12px;
                font-weight: 700;
            }
            #accentBtn:hover { background: #EA580C; color: #FFFFFF; }
            #neonProgress {
                background: #0F172A;
                border: 1px solid #1E293B;
                border-radius: 5px;
            }
            #neonProgress::chunk {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
                    stop:0 #38BDF8, stop:0.6 #6366F1, stop:1 #F97316);
                border-radius: 4px;
            }
            #consoleLog {
                background: #080C15;
                color: #CBD5E1;
                border: 1px solid #1E293B;
                border-radius: 10px;
                padding: 8px;
            }
            #footerLabel {
                color: #94A3B8;
                font-size: 11px;
            }
            #abiBadge {
                color: #38BDF8;
                background: rgba(14, 165, 233, 25);
                border: 1px solid rgba(56, 189, 248, 80);
                border-radius: 6px;
                padding: 2px 8px;
                font-size: 10px;
                font-weight: 700;
            }
            """
        )

    def mousePressEvent(self, event):
        if event.button() == Qt.MouseButton.LeftButton:
            self._drag_pos = event.globalPosition().toPoint() - self.frameGeometry().topLeft()

    def mouseMoveEvent(self, event):
        if self._drag_pos is not None and event.buttons() & Qt.MouseButton.LeftButton:
            self.move(event.globalPosition().toPoint() - self._drag_pos)

    def mouseReleaseEvent(self, event):
        self._drag_pos = None

    def selected_instances(self) -> list[Path]:
        return INSTANCES.get(self.instance_combo.currentText(), [HORIZON_HOME])

    def append_log(self, tag: str, msg: str):
        colors = {
            "BUILD": "#38BDF8",
            "SWAP": "#A78BFA",
            "EVICT": "#FB923C",
            "OK": "#4ADE80",
            "ERR": "#F87171",
            "INFO": "#94A3B8",
        }
        col = colors.get(tag, "#CBD5E1")
        ts = time.strftime("%H:%M:%S")
        safe = msg.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
        self.console.append(
            f'<span style="color:#475569">[{ts}]</span> '
            f'<span style="color:{col};font-weight:700">[{tag}]</span> '
            f'<span style="color:#E2E8F0">{safe}</span>'
        )

    def _set_busy(self, busy: bool):
        self.btn_hotswap.setEnabled(not busy)
        self.btn_pick_so.setEnabled(not busy)
        self.btn_unload.setEnabled(not busy)
        self.btn_builtin.setEnabled(not busy)

    def _pid_alive(self, pid: int) -> bool:
        return pid > 0 and Path(f"/proc/{pid}").exists()

    def refresh_live_status(self):
        self._pulse_on = not self._pulse_on
        best_status = None
        best_ts = -1
        for inst in self.selected_instances():
            st_path = inst / "hot_mods/status.json"
            if st_path.is_file():
                try:
                    data = json.loads(st_path.read_text(encoding="utf-8"))
                    ts = int(data.get("updated_ms", 0))
                    if ts > best_ts:
                        best_ts = ts
                        best_status = data
                except Exception:
                    pass

        sock_live = Path(f"/run/user/{os.getuid()}/horizon-control.sock").exists()
        pid_live = best_status is not None and self._pid_alive(int(best_status.get("pid", 0)))

        if pid_live or sock_live:
            self.led_label.setStyleSheet(
                f"color: {'#22C55E' if self._pulse_on else '#15803D'}; font-size: 20px;"
            )
            pid_txt = f"PID {best_status['pid']}" if pid_live else "SOCKET AKTİF"
            self.val_game.setText(f"AÇIK ({pid_txt})")
            self.val_game.setStyleSheet("color: #4ADE80; font-size: 13px; font-weight: 700;")
        else:
            self.led_label.setStyleSheet("color: #F59E0B; font-size: 20px;")
            self.val_game.setText("KAPALI / BEKLEMEDE")
            self.val_game.setStyleSheet("color: #FBBF24; font-size: 13px; font-weight: 700;")

        if best_status:
            mode = best_status.get("mode", "builtin")
            gen = best_status.get("generation", 0)
            so_path = best_status.get("so_path", "")
            self.val_gen.setText(f"GEN #{gen}")
            if mode == "external_so":
                self.val_mode.setText("CANLI .SO AKTİF")
                self.val_mode.setStyleSheet("color: #38BDF8; font-size: 13px; font-weight: 700;")
                self.val_so.setText(Path(so_path).name if so_path else "external.so")
            elif mode == "unloaded":
                self.val_mode.setText("ÇIKARILDI (UNLOADED)")
                self.val_mode.setStyleSheet("color: #F87171; font-size: 13px; font-weight: 700;")
                self.val_so.setText("Eski .so silindi")
            else:
                self.val_mode.setText("YERLEŞİK (BUILTIN)")
                self.val_mode.setStyleSheet("color: #E2E8F0; font-size: 13px; font-weight: 700;")
                self.val_so.setText("Gömülü çekirdek")
            if best_status.get("last_event"):
                self.footer_info.setText(f"Son Olay: {best_status['last_event']}")

    def _send_simple_command(self, op: str, tag: str, desc: str):
        nonce = f"{int(time.time() * 1000)}_{op.lower()}"
        for inst in self.selected_instances():
            if not inst.exists():
                continue
            hot_dir = inst / "hot_mods"
            hot_dir.mkdir(parents=True, exist_ok=True)
            tmp = hot_dir / "command.txt.tmp"
            tmp.write_text(f"{op} {nonce}\n", encoding="utf-8")
            tmp.replace(hot_dir / "command.txt")
        self.append_log(tag, desc)
        QTimer.singleShot(500, self.refresh_live_status)

    def on_build_and_hotswap(self):
        self._set_busy(True)
        self.progress.setValue(4)
        self.worker = BuildAndSwapWorker(self.selected_instances(), custom_so=None)
        self.worker.log_signal.connect(self.append_log)
        self.worker.progress_signal.connect(self.progress.setValue)
        self.worker.done_signal.connect(self._on_worker_done)
        self.worker.start()

    def on_pick_and_swap(self):
        path_str, _ = QFileDialog.getOpenFileName(
            self, "Yüklenecek libdyton_pro.so Seç", str(REPO_DIR), "Shared Library (*.so)"
        )
        if not path_str:
            return
        self._set_busy(True)
        self.progress.setValue(10)
        self.worker = BuildAndSwapWorker(self.selected_instances(), custom_so=Path(path_str))
        self.worker.log_signal.connect(self.append_log)
        self.worker.progress_signal.connect(self.progress.setValue)
        self.worker.done_signal.connect(self._on_worker_done)
        self.worker.start()

    def _on_worker_done(self, ok: bool, msg: str):
        self._set_busy(False)
        self.append_log("OK" if ok else "ERR", msg)
        self.footer_info.setText(msg)
        self.refresh_live_status()

    def on_unload_mod(self):
        self._send_simple_command(
            "UNLOAD", "EVICT", "UNLOAD sinyali gönderildi — aktif .so dlclose edilecek ve silinecek."
        )

    def on_revert_builtin(self):
        self._send_simple_command(
            "BUILTIN", "SWAP", "BUILTIN sinyali gönderildi — harici .so çıkarılıp yerleşik çekirdeğe dönülüyor."
        )

    def on_config_reload(self):
        for inst in self.selected_instances():
            if not inst.exists():
                continue
            cfg_dir = inst / "config"
            cfg_dir.mkdir(parents=True, exist_ok=True)
            (cfg_dir / "dyton_reload.trigger").write_text(str(time.time_ns()), encoding="utf-8")
        self.append_log("OK", "Config / HUD / Tema canlı reload tetiklendi.")

    def on_launch_turbo(self):
        turbo = REPO_DIR / "scripts/play-horizon-turbo.sh"
        if turbo.is_file():
            subprocess.Popen(["bash", str(turbo)], cwd=str(REPO_DIR))
            self.append_log("OK", "Horizon Turbo (Radeon R5 M445) başlatılıyor...")
        else:
            self.append_log("ERR", f"Turbo script bulunamadı: {turbo}")


def main():
    app = QApplication(sys.argv)
    app.setFont(QFont("Adwaita Sans", 10))
    win = DytonLoaderWindow()
    win.show()
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
