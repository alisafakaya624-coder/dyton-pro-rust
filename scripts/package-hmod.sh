#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[1/3] Running cargo test --all-targets..."
cargo test --all-targets

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

OUT_HMOD="$STAGE_DIR/dyton_pro.hmod"

echo "[2/3] Packaging clean dyton_pro.hmod..."
zip -q -r "$OUT_HMOD" \
    horizon-mod.toml \
    Cargo.toml \
    README.md \
    src \
    -x "*/.DS_Store" "*~" "*.swp"

TARGETS=(
    "${HORIZON_HOME:-$HOME/.local/share/horizon}"
    "${HORIZON_HOME:-$HOME/.local/share/horizon}/instances/horizon-m"
)

echo "[3/3] Installing dyton_pro.hmod to Horizon instances..."
for INST in "${TARGETS[@]}"; do
    if [ -d "$INST" ]; then
        mkdir -p "$INST/horizon-native-mods"
        cp -f "$OUT_HMOD" "$INST/horizon-native-mods/dyton_pro.hmod"

        MODS_TXT="$INST/horizon-mods.txt"
        if [ -f "$MODS_TXT" ]; then
            if grep -q '^mod\.dyton_pro:' "$MODS_TXT"; then
                sed -i 's/^mod\.dyton_pro:.*/mod.dyton_pro:true/' "$MODS_TXT"
            else
                printf '\nmod.dyton_pro:true\n' >> "$MODS_TXT"
            fi
        else
            printf 'mod.dyton_pro:true\n' > "$MODS_TXT"
        fi
        echo "  -> Installed: $INST/horizon-native-mods/dyton_pro.hmod"
    fi
done

echo "Done! Next step:"
echo "  /home/alisafakaya/İndirilenler/horizon-launcher native-build --instance horizon --trust-native-code"
