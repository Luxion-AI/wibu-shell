#!/usr/bin/env bash
set -euo pipefail

REPO_URL="${WIBU_REPO_URL:-https://github.com/Luxion-AI/wibu-shell.git}"
DEFAULT_REPO="${WIBU_REPO_DIR:-$HOME/Projects/wibu-shell}"
BIN_DIR="${HOME}/.local/bin"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
UNIT_DIR="${CFG_DIR}/systemd/user"

for cmd in git cargo; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Error: '$cmd' is required. Install git and rust/cargo first." >&2
        exit 1
    fi
done

# Detect local repo if run as ./install.sh; otherwise clone/pull when piped via curl | bash
ROOT=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
    CANDIDATE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    if [ -f "$CANDIDATE/Cargo.toml" ] && grep -q 'wibud' "$CANDIDATE/Cargo.toml" 2>/dev/null || [ -d "$CANDIDATE/crates/daemon" ]; then
        ROOT="$CANDIDATE"
    fi
fi

if [ -z "$ROOT" ]; then
    ROOT="$DEFAULT_REPO"
    if [ -d "$ROOT/.git" ]; then
        echo "[0/4] Updating repository in $ROOT..."
        git -C "$ROOT" pull --ff-only
    else
        echo "[0/4] Cloning $REPO_URL to $ROOT..."
        mkdir -p "$(dirname "$ROOT")"
        git clone "$REPO_URL" "$ROOT"
    fi
fi

echo "[1/4] Building release binaries..."
cargo build --release --manifest-path "$ROOT/Cargo.toml" --workspace

echo "[2/4] Installing binaries to $BIN_DIR..."
mkdir -p "$BIN_DIR" "$UNIT_DIR" "${CFG_DIR}/wibu-shell"
for bin in wibud wibu-ctl wibu-ui wibu-lock wibu-setup; do
    install -Dm755 "$ROOT/target/release/$bin" "$BIN_DIR/$bin"
done

echo "[3/4] Installing user systemd services, icons & default wibu-shell config..."
sed "s|/usr/bin/wibud|$BIN_DIR/wibud|g" \
    "$ROOT/packaging/systemd/wibud.service" > "$UNIT_DIR/wibud.service"
sed "s|/usr/bin/wibu-ui|$BIN_DIR/wibu-ui|g" \
    "$ROOT/packaging/systemd/wibu-ui.service" > "$UNIT_DIR/wibu-ui.service"

if [ -d "$ROOT/assets/icons/webapps" ]; then
    mkdir -p "${HOME}/.local/share/wibu-shell/icons/webapps"
    cp -f "$ROOT/assets/icons/webapps/"*.png "${HOME}/.local/share/wibu-shell/icons/webapps/"
fi

if [ ! -f "${CFG_DIR}/wibu-shell/config.toml" ] && [ -f "$ROOT/dotfiles/wibu-shell/config.toml" ]; then
    sed "s|{{HOME}}|$HOME|g" "$ROOT/dotfiles/wibu-shell/config.toml" > "${CFG_DIR}/wibu-shell/config.toml"
fi

if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    systemctl --user enable --now wibud.service >/dev/null 2>&1 || true
    systemctl --user enable --now wibu-ui.service >/dev/null 2>&1 || true
fi

echo "[4/4] Running diagnostics..."
"$BIN_DIR/wibu-setup" doctor || true

echo ""
echo "Done! Useful commands:"
echo "  wibu-setup sync --dry-run    # preview dotfiles from repo"
echo "  wibu-setup sync              # apply dotfiles to ~/.config/*"
echo "  wibu-setup update --sync     # pull from Luxion-AI/wibu-shell & sync"
echo "  wibu-ui                      # launch Iced 2.5D Control Hub"
echo "  wibu-lock                    # lock screen (native Wayland + PAM)"
