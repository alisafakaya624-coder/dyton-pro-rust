#!/usr/bin/env bash
# Converts ANY video (.mp4/.webm/.mkv/.gif) or image (.png/.jpg/.webp/.bmp) into
# DYTON PRO+ `.dybg` animated background format and installs it into
# ~/.local/share/horizon/config/dyton_backgrounds/ for live in-game playback.
set -euo pipefail

if [[ $# -lt 1 ]]; then
    echo "Kullanım: $0 <video_veya_resim_yolu> [özel_ad]"
    exit 1
fi

SRC="$1"
if [[ ! -f "$SRC" ]]; then
    echo "Hata: Dosya bulunamadı: $SRC" >&2
    exit 1
fi

BASE_NAME="${2:-$(basename "${SRC%.*}")}"
CLEAN_NAME="$(echo "$BASE_NAME" | tr '[:upper:]' '[:lower:]' | sed 's/[^a-z0-9_-]/_/g')"
OUT_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/horizon/config/dyton_backgrounds"
mkdir -p "$OUT_DIR"
OUT_FILE="$OUT_DIR/${CLEAN_NAME}.dybg"

python3 - "$SRC" "$OUT_FILE" <<'PY'
import os, struct, subprocess, sys

src, out_file = sys.argv[1], sys.argv[2]
ext = os.path.splitext(src)[1].lower().lstrip(".")
is_video = ext in {"mp4", "webm", "mkv", "mov", "avi", "gif"}

w, h = (128, 72)
fps_x10 = 150 if is_video else 10

cmd = ["ffmpeg", "-y", "-v", "error", "-i", src]
if is_video:
    cmd += ["-t", "12", "-vf", f"fps=15,scale={w}:{h}:flags=lanczos"]
else:
    cmd += ["-vframes", "1", "-vf", f"scale={w}:{h}:flags=lanczos"]
cmd += ["-f", "rawvideo", "-pix_fmt", "rgb24", "-"]

raw = subprocess.check_output(cmd)
frame_bytes = w * h * 3
frames = min(240, len(raw) // frame_bytes)
if frames == 0:
    raise SystemExit("Hata: Görüntü karesi çıkarılamadı.")

header = struct.pack("<4sHHHHHH", b"DYBG", 1, w, h, frames, fps_x10, 0)
with open(out_file, "wb") as f:
    f.write(header)
    f.write(raw[: frames * frame_bytes])

print(f"Kuruldu: {out_file} ({w}x{h}, {frames} kare, {fps_x10/10:.1f} FPS, {os.path.getsize(out_file)//1024} KB)")
PY
