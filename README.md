# DYTON PRO+ v5.0 — IMMORTAL EDITION (Horizon 26.3 Native Rust Client)

**DYTON PRO+** is a zero-external-dependency, pure-Rust, cross-platform (Linux / Windows / macOS) native mod & visual suite built for **Horizon 26.3 (Minecraft 1.21+)**.  
Engineered for high-FPS responsiveness even on low-power laptops, featuring **200 fully wired modules (100% active, zero placeholders) across 11 categories**, **118 real GPU WGSL custom skies**, **Autonomous PvP, 3D A\* Pathfinding/Mining & AFK Fishing Bots**, **Ghost Replay Racer**, **Catmull-Rom Cinematic Camera**, **Legal Multi-Format Schematic Builder & Studio**, **Live Colored Block Minimap**, **PipeWire/PulseAudio Music-Reactive VFX**, **Cross-Platform Discord IPC Rich Presence**, and a **Smoked-Obsidian & Prism Liquid Glass ClickGUI**.

---

## Key Highlights

### 1. Autonomous Bots & Pathfinding
- **Otonom PvP Botu (`pvp_bot`)** — Full 5-state combat engine (`ARAMA` → `TAKIP` → `STRAFE` → `KALKAN KIR` → `IYILES`) with dynamic Circle Strafe, 1.9+ cooldown-synced attacks, W-Tap sprint reset, automatic Axe shield-breaking, low-HP Golden Apple / Splash Potion retreat, lava/cliff avoidance, 3D tactical strafe ring, and live HUD status card.
- **3B A\* Yol Bulucu & Otonom Madenci (`path_bot`)** — Baritone-style 3D A\* grid pathfinder with step-up, safe drop-down, obstacle mining, lava/fire avoidance, 3D neon path spline, and automated ore-vein mining loop (`/dy goto X Y Z`, `/dy mine diamond`).
- **Otonom İnşa Botu & Şematik Stüdyosu (`auto_build`)** — Pure-Rust zero-dependency GZIP/ZLIB/DEFLATE + Big-Endian NBT decoder supporting **Sponge `.schem` (v1/v2/v3)**, **Litematica `.litematic`**, **Vanilla/Create `.nbt`**, and **`.json`** blueprints; includes **8 built-in CC0 functional farms**, 3-pass farm placement ordering (structure → fluids → redstone/crops), **full-color 3D shaded block hologram preview**, live **Materials Checklist HUD**, Creative auto-equip, Survival inventory consumption/pause, Copy-Paste (`pos1`/`pos2`), and official GitHub REST API search/download.

### 2. Visuals, 3D VFX & Custom GPU Shaders
- **118 GPU WGSL Custom Skies (`custom_sky`)** — `Aurora`, `Nebula`, `Plasma`, `Black Hole`, `Saturn`, `Blood Eclipse`, `Solar System`, `Milky Way`, `Meteor Shower`, `Supernova`, `Synthwave`, `Binary Stars`, `Pulsar`, `Wormhole`, `Cyber Grid`, `Crimson Moon`, `Sakura Twilight` with brightness-invariant chromaticity auto-sync.
- **2 Custom Horizon Shaderpacks** — [dyton_realistic_pro.hshader](assets/dyton_realistic_pro.hshader) and [dyton_ultra_realism.hshader](assets/dyton_ultra_realism.hshader) (soft shadows, reflective wavy water, PBR micro-specular, hemisphere GI, crevice AO, ACES Filmic tonemapping + all 17 skies).
- **Corz-Inspired Visuals Pro Suite (DYTON Style)**:
  - **3D Overhead Player Cards (`nametags`)**: Smoked-Obsidian card with name + green integer HP, `1px` cyan divider, sleek HP bar, distance + ping subtitle, and **6 live `8×8` pixel-art equipment icons** (Helmet, Chestplate, Leggings, Boots, Main Hand, Off Hand — including emerald-eyed Totem of Undying & Golden Apple).
  - **3D Physics Capes Library (`capes_library`)**: Multi-segment velocity & wind-waving 3D cloth capes in 6 themes (`DYTON Cyber`, `Obsidian Prism`, `Aurora Wave`, `Sakura Gold`, `Crimson Pulse`, `Void Starfield`).
  - **Linux Music-Reactive VFX (`audio_reactive`)**: Real-time PipeWire/PulseAudio 12-band Goertzel DSP bass & spectrum analyzer (`parec`) pulsing 3D capes, orbs, and a live 12-band HUD spectrum visualizer.
  - **Live Colored Block Minimap (`minimap_hud`)**: Time-sliced top-down surface scanner (`<0.1ms/tick`) with elevation shading, live entity dots, cached spawners, and colored waypoints.
  - **Spotify HUD (`spotify_hud`)**: Async Linux MPRIS/Spotify Now-Playing card with animated equalizer bars and progress bar.
  - **Spawner Finder (`spawner_finder`)**, **Heat Color ESP (`heat_color`)**, **Pearl Prediction (`pearl_predict`)**, **Pearl Catch Alert (`pearl_catch`)**, **Totem Counter (`totem_counter`)**, **Freelook (`freelook`)**, **Optical Zoom (`zoom`)**, **Hand Glow (`hand_glow`)**, **Custom Flame (`custom_flame`)**, **Glass Glint Block Highlight (`block_highlight`)**, **China Hat**, **3D Wings**, **Jump Circles**, **Target ESP**, **Hole ESP**, **Loot ESP**, **Trails**.

### 3. Combat, Movement & Utility
- **Combat (`16` modules)**: `KillAura`, `Velocity` (remote-server 3-tick hurt window + direct impulse spike detector + `hybrid`/`cancel`/`jump_reset` modes), `Criticals`, `Reach`, `AutoTotem`, `ShieldBreaker`, `AimAssist`, `TriggerBot`, `CrystalAura`, `Surround`, `BowAimbot`, `AnchorAura`, `PvP Bot`, `W-Tap`, `AutoPot`, `CombatLog` (live duel telemetry & `.txt` match report saver).
- **Movement (`14` modules)**: `Fly`, `Speed`, `Step`, `NoFall`, `Scaffold`, `BoatSteer`, `Sprint`, `AutoWalk`, `SafeWalk`, `Freecam`, `Jesus`, `Spider`, `AutoJumpReset`, `KeepSprint`.
- **Player / World / HUD / UI / Config / Diagnostics**: `GearManager` (missing armor warning + auto backup armor swap), `Panic` (instant 1-click kill-switch), `HUD Editor` (live drag-and-drop for every widget), `Adaptive FPS Governor` (auto-scales VFX GPU batch caps below 35 FPS), 12 themes, 6 languages (`TR/EN/RU/DE/FR/UK`), JSON auto-save.

---

## In-Game Commands (`/dy` or `.dy`)

| Command | Description |
| :--- | :--- |
| `/dy` or `Right Shift` / `Insert` | Open / close ClickGUI |
| `/dy pvp start \| stop \| status` | Start / stop Autonomous PvP Bot |
| `/dy pvp mode <legit\|aggressive\|crystal\|tank>` | Switch PvP Bot combat profile |
| `/dy pvp target <name\|auto>` | Lock PvP Bot onto a specific player or reset to auto |
| `/dy legit` | Apply balanced, natural, non-exaggerated legit defaults (JumpReset, W-Tap, KeepSprint, smooth aim) |
| `/dy profile` | Cycle between `default`, `legit`, `pvp`, and `builder` profiles |
| `/dy rec start \| stop \| play \| clear` | Record & race your 3D Ghost Replay clone |
| `/dy cam add \| play \| stop \| clear` | Build & fly a smooth Catmull-Rom cinematic camera path |
| `/dy do <phrase>` | Natural-language command chain (e.g. `/dy do pvp ac elmas kaz`) |
| `/dy goto <X> <Y> <Z>` | Run 3D A\* Pathfinder to coordinates |
| `/dy mine <diamond\|iron\|gold\|emerald\|debris\|coal>` | Start Autonomous 3D Ore Miner |
| `/dy path stop \| status` | Stop or inspect 3D A\* Pathfinder |
| `/dy build gui` | Open Schematic Browser & Building Studio |
| `/dy build farm <name>` | Queue one of 8 built-in CC0 farms |
| `/dy stats [reset \| save]` | View, reset, or export PvP duel report (`~/.local/share/horizon/dyton_reports/`) |
| `/dy macro <cmd1>; <cmd2>` | Run multiple `;`-separated commands in sequence |
| `/dy lang <code>` | Switch client language (`tr_tr`, `en_us`, `ru_ru`, `de_de`, `fr_fr`, `uk_ua`) |
| `/dy panic` | Immediately disable all active combat, movement & visual modules |
| `/dy toggle <module_id>` | Toggle any module by ID |
| `/dy theme <name>` | Switch among 12 ClickGUI & HUD color palettes |

---

## Architecture

```text
src/
├── lib.rs                      # Horizon 26.3 mod_api::Hooks lifecycle & lock-free dispatch
├── state.rs                    # DytonState, 200 wired module definitions, settings & palettes
├── config.rs                   # Zero-dep JSON persistence & backup/restore
├── gui.rs                      # Smoked-Obsidian & Prism ClickGUI + Schematic Studio + /dy parser
├── gui_primitives.rs           # Rounded rects, gradients, Prism Liquid Glass & borders
├── font.rs                     # Embedded anti-aliased Inter / Mono font rasterizer
├── bg_engine.rs                # ClickGUI live procedural scenes & custom video/image loader
├── math.rs                     # 3D vectors, AABB projection, angle wrap/lerp, ballistics
└── features/
    ├── pvp_bot.rs              # Autonomous 5-state PvP Bot + 3D tactical ring
    ├── path_bot.rs             # 3D A* Pathfinder & Autonomous Ore Miner
    ├── apex_v5.rs              # Ghost Replay, Cinematic Cam, FishBot, AFK Alerts, SysGraph, Compass, /dy do & 45 v5.0 modules
    ├── audio_reactive.rs       # Linux PipeWire/PulseAudio 12-band Goertzel DSP engine
    ├── combat_log.rs           # Live PvP duel telemetry & disk match reporter
    ├── discord_rpc.rs          # Zero-dependency Linux Discord IPC Rich Presence client
    ├── combat.rs               # KillAura, Remote-Safe Velocity, Reach, Crystal, Anchor, Bow
    ├── movement.rs             # Fly, Speed, Scaffold, Freecam, Freelook, W-Tap, JumpReset, GearManager
    ├── builder.rs              # Auto Builder, 3D shaded block hologram & Creative/Survival engine
    ├── schematic.rs            # Pure-Rust GZIP/ZLIB/DEFLATE + NBT + .schem/.litematic/.nbt parser
    ├── schematic_catalog.rs    # 8 CC0 built-in farms, local scanner & official GitHub REST browser
    ├── render.rs               # 3D ESP, 6-slot pixel-art nametags, Minimap, Spotify/Totem/HUD suite
    ├── vfx.rs                  # 3D Physics Capes, Wings, China Hat, Pearl Catch, Hand Glow, FPS Governor
    └── vfx_models.rs           # Pre-baked voxel & 3D cosmetic meshes
scripts/
├── build_shaderpack.py         # Builds dyton_realistic_pro.hshader & dyton_ultra_realism.hshader
├── package-hmod.sh             # Runs cargo test, packages dyton_pro.hmod & installs to Horizon
└── play-horizon-turbo.sh       # Low-overhead Linux launcher wrapper
```

---

## Build & Install (Horizon 26.3)

### Prerequisites
- **Cross-Platform: Linux, Windows, and macOS** (Horizon `.hmod` bundles pure Rust source and compiles natively on your target OS!)
- Rust toolchain (`cargo`) and Python 3
- **Horizon Launcher** (`nightly-2026-12-06-11cd443` or compatible Horizon 26.3 native-mod SDK)
- Optional OS extras:
  - **Discord RPC**: Native Unix socket on Linux/macOS, native `\\.\pipe\discord-ipc-*` named pipe on Windows (zero extra tools needed).
  - **Spotify HUD**: `playerctl` / D-Bus on Linux, built-in PowerShell on Windows, built-in `osascript` on macOS.
  - **Audio-Reactive VFX**: `parec` / `pactl` (PipeWire/PulseAudio) on Linux (safely silent on Windows/macOS).

### 1. Run Unit Tests & Package `.hmod`
```bash
cargo test --all-targets
./scripts/package-hmod.sh
```
*(All **86 unit tests** run with zero external crate dependencies.)*

### 2. Compile Native Horizon Mod
```bash
horizon-launcher native-build --instance horizon --trust-native-code
```

### 3. Build & Install Custom Shaderpacks (Optional)
```bash
python3 scripts/build_shaderpack.py
```

---

## License
MIT License — see [LICENSE](LICENSE).
