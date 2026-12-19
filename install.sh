#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
UNIT_DIR="${CFG_DIR}/systemd/user"

echo "[1/4] Building release binaries..."
cargo build --release --manifest-path "$ROOT/Cargo.toml" --workspace

echo "[2/4] Installing binaries to $BIN_DIR..."
mkdir -p "$BIN_DIR" "$UNIT_DIR" "${CFG_DIR}/wibu-shell"
for bin in wibud wibu-ctl wibu-ui wibu-setup; do
    install -Dm755 "$ROOT/target/release/$bin" "$BIN_DIR/$bin"
done

echo "[3/4] Installing user systemd service & default wibu-shell config..."
sed "s|/usr/bin/wibud|$BIN_DIR/wibud|g" \
    "$ROOT/packaging/systemd/wibud.service" > "$UNIT_DIR/wibud.service"

if [ ! -f "${CFG_DIR}/wibu-shell/config.toml" ] && [ -f "$ROOT/dotfiles/wibu-shell/config.toml" ]; then
    sed "s|{{HOME}}|$HOME|g" "$ROOT/dotfiles/wibu-shell/config.toml" > "${CFG_DIR}/wibu-shell/config.toml"
fi

echo "[4/4] Running diagnostics..."
"$BIN_DIR/wibu-setup" doctor || true

echo ""
echo "Done! Useful commands:"
echo "  systemctl --user daemon-reload && systemctl --user enable --now wibud.service"
echo "  $BIN_DIR/wibu-setup sync --dry-run    # deploy dotfiles from repo"
echo "  $BIN_DIR/wibu-setup update --sync     # pull from Luxion-AI/wibu-shell & sync"
