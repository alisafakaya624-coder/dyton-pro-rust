#!/usr/bin/env bash
# DYTON PRO+ — AMD Radeon R5 M445 (Topaz XT) + Dual-Core AMD A9-9425 Turbo Launcher
set -euo pipefail

# Force discrete AMD Radeon R5 M445 GPU (instead of Stoney R5 iGPU)
export DRI_PRIME=1
export AMD_VULKAN_ICD=RADV
export RADV_PERFTEST=gpl
export MESA_SHADER_CACHE_DISABLE=false
export MESA_SHADER_CACHE_MAX_SIZE=2G
export vblank_mode=0
# Prevent thread oversubscription on dual-core AMD A9-9425
export RAYON_NUM_THREADS=2
export OMP_NUM_THREADS=2

LAUNCHER="/home/alisafakaya/İndirilenler/horizon-launcher"
if [ ! -x "$LAUNCHER" ]; then
    echo "Horizon launcher bulunamadı: $LAUNCHER" >&2
    exit 1
fi

echo "[DYTON TURBO] AMD Radeon R5 M445 (DRI_PRIME=1 + RADV GPL + 2G Shader Cache) başlatılıyor..."
if command -v gamemoderun >/dev/null 2>&1; then
    exec gamemoderun "$LAUNCHER" "$@"
else
    exec "$LAUNCHER" "$@"
fi
