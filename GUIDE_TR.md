# DYTON PRO+ v5.2.0 — Türkçe Kullanım & Kurulum Kılavuzu

Bu dosya, **DYTON PRO+ v5.2.0 IMMORTAL EDITION**'ı (200/200 tam bağlı modül, 17 GPU gökyüzü, 2 shaderpack, PvP/A\*/İnşa/Balıkçı botları) abonelik veya harici yardım olmadan sonsuza kadar kendin kullanabilmen ve derleyebilmen için hazırlandı.

## 1. Hızlı Kısayollar & Komutlar
- **`Right Shift` / `Insert` / `/dy`**: ClickGUI menüsünü aç/kapat.
- **`/dy legit`**: Tüm abartılı modülleri kapatır; sunucu-uyumlu, doğal `JumpReset`, `W-Tap`, `KeepSprint`, yumuşak `AimAssist` ve `CombatLog`'u açar.
- **`/dy panic`**: Tek komutla tüm aktif savaş/hareket/görsel modülleri kapatır.
- **`/dy pvp start | stop | mode <legit|aggressive|crystal|tank> | target <isim|auto> | status`**: Otonom PvP Botu (aggressive/crystal'da otomatik 1.5× kritik zıplama zamanlamalı).
- **`/dy goto X Y Z`**: 3B A\* Yol Bulucu ile hedef koordinata otomatik gider (lavdan kaçar, merdiven çıkar, gerekirse kazar).
- **`/dy mine <diamond|iron|gold|emerald|debris|coal>`**: Otonom 3B cevher madencisi.
- **`/dy build gui`**: Şematik Stüdyosu (`.schem`, `.litematic`, `.nbt`, `.json`, 8 hazır CC0 farm, 3B renkli blok hologramı).
- **`/dy rec start | stop | play | clear`**: 3B Hayalet Yarışçı kaydı ve oynatma.
- **`/dy cam add | play | stop | clear`**: Sinematik Catmull-Rom 3B kamera.
- **`/dy do <komut>`**: Doğal dil komut zinciri (örn: `/dy do pvp ac elmas kaz`).
- **`/dy stats [reset | save]`**: PvP maç özeti ve `~/.local/share/horizon/dyton_reports/` kaydı.
- **`/dy macro <komut1>; <komut2>`**: Çoklu komut makrosu (Config'ten `Makro Motoru` açık olmalı).
- **`/dy profile`**: `default` → `legit` → `pvp` → `builder` profilleri arasında geçiş.
- **`/dy lang <tr_tr|en_us|ru_ru|de_de|fr_fr|uk_ua>`**: Dil değiştirme.

## 2. Önerilen Sunucu-Uyumlu (Legit) Ayarlar
- `KillAura`: Menzil `3.25`, `Yumuşak Dönüş: AÇIK`, bekleme `590ms`.
- `Velocity`: Kip **`jump_reset`** (GrimAC/Polar/Vulcan uyumlu).
- `Reach`: `3.20–3.30`.
- `NoFall`: Kip **`both`** (sıcak çubukta `Su Kovası` varsa düşerken otomatik **MLG Water Bucket** atar!).
- `PvP Bot`: Profil **`legit`**.

## 3. Linux'ta Kendin Yeniden Derleme
```bash
cd ~/dyton-pro-rust
./scripts/package-hmod.sh
~/İndirilenler/horizon-launcher native-build --instance horizon --version nightly-2026-12-06-11cd443 --trust-native-code
```
*(Not: `Horizon'ım` profilini de yeni tag'e çekmek için: `~/İndirilenler/horizon-launcher instance version horizon-m <yeni-tag>`)*

## 5. Resimden Yapıya (Pixel Art & Map Art)
Herhangi bir PNG / JPG / WEBP / BMP resmi Minecraft şematiğine çevirip doğrudan `/dy build gui` listesine eklemek için (yeniden derleme gerekmez!):
```bash
# Dikey duvar tablosu (48 blok genişlik, Floyd-Steinberg yumuşatmalı):
python3 ~/dyton-pro-rust/scripts/image_to_schematic.py ~/Resimler/foto.png 48 wall --dither

# Yatay yer / harita sanatı (Map Art):
python3 ~/dyton-pro-rust/scripts/image_to_schematic.py ~/Resimler/foto.png 64 floor --dither
```
*(48 renkli gerçek Minecraft bloğu paleti, şeffaf PNG desteği ve otomatik malzeme listesi dahildir.)*

## 4. Windows'ta Kurulum
1. GitHub Releases (`v5.2.0`) sayfasından `dyton_pro.hmod` ve `assets/*.hshader` dosyalarını indir.
2. `powershell -ExecutionPolicy Bypass -File .\scripts\install-dyton.ps1` çalıştır.
3. Horizon Launcher'ı açıp **Mods → Build** tıkla (Horizon Rust kodunu Windows için yerel derler).
