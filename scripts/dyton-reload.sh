#!/usr/bin/env bash
set -euo pipefail

# DYTON PRO+ Live Hot-Reload Helper
# Usage:
#   ./scripts/dyton-reload.sh              # Instant live config/theme/HUD/sky reload (no restart!)
#   ./scripts/dyton-reload.sh --build      # Live reload + background rebuild & package dyton_pro.hmod

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HORIZON_HOME="${HORIZON_HOME:-$HOME/.local/share/horizon}"
INSTANCES=(
    "$HORIZON_HOME"
    "$HORIZON_HOME/instances/horizon-m"
)

echo "[dyton-reload] Signaling running Horizon instances to hot-reload config..."
for INST in "${INSTANCES[@]}"; do
    if [ -d "$INST" ]; then
        mkdir -p "$INST/config"
        date +%s%N > "$INST/config/dyton_reload.trigger"
        echo "  -> Triggered: $INST/config/dyton_reload.trigger"
    fi
done

if [ "${1:-}" = "--build" ]; then
    echo "[dyton-reload] Rebuilding & packaging dyton_pro.hmod..."
    cd "$ROOT_DIR"
    ./scripts/package-hmod.sh
    echo "[dyton-reload] Build staged. Restart or trigger next native-build to apply Rust code changes."
    echo "  Note: Config/theme/HUD/sky changes already reloaded live without restarting."
else
    echo "[dyton-reload] Live reload triggered! (Pass --build to also repackage dyton_pro.hmod)"
fi
