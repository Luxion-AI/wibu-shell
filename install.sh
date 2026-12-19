#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

echo "[1/4] Building release binaries..."
cargo build --release --manifest-path "$ROOT/Cargo.toml" --workspace

echo "[2/4] Installing binaries to $BIN_DIR..."
mkdir -p "$BIN_DIR" "$UNIT_DIR"
for bin in wibud wibu-ctl wibu-ui wibu-setup; do
    install -Dm755 "$ROOT/target/release/$bin" "$BIN_DIR/$bin"
done

echo "[3/4] Installing user systemd service..."
sed "s|/usr/bin/wibud|$BIN_DIR/wibud|g" \
    "$ROOT/packaging/systemd/wibud.service" > "$UNIT_DIR/wibud.service"

echo "[4/4] Running diagnostics..."
"$BIN_DIR/wibu-setup" doctor || true

echo ""
echo "Done! Next steps:"
echo "  systemctl --user daemon-reload && systemctl --user enable --now wibud.service"
echo "  $BIN_DIR/wibu-setup install --dry-run"
