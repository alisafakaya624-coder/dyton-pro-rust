#!/usr/bin/env bash
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT_DIR/target/release/dyton-loader"
if [ ! -x "$BIN" ]; then
    cargo build --release --bin dyton-loader --manifest-path "$ROOT_DIR/Cargo.toml"
fi
exec "$BIN" "$@"
