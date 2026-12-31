#!/usr/bin/env bash
set -euo pipefail

REPO_URL="${WIBU_REPO_URL:-https://github.com/Luxion-AI/wibu-shell.git}"
DEFAULT_REPO="${WIBU_REPO_DIR:-$HOME/Projects/wibu-shell}"
BIN_DIR="${WIBU_BIN_DIR:-$HOME/.local/bin}"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
UNIT_DIR="${CFG_DIR}/systemd/user"

DO_SYNC=0
NO_SYSTEMD="${WIBU_NO_SYSTEMD:-0}"
SKIP_BUILD=0

# Colors (disabled when NO_COLOR is set or stdout is not a TTY)
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_RESET=$'\033[0m'
    C_BOLD=$'\033[1m'
    C_DIM=$'\033[2m'
    C_MINT=$'\033[1;38;2;179;225;184m'
    C_CYAN=$'\033[1;38;2;137;220;235m'
    C_GREEN=$'\033[1;38;2;152;226;163m'
    C_AMBER=$'\033[1;38;2;255;224;102m'
    C_CORAL=$'\033[1;38;2;244;108;138m'
else
    C_RESET=""; C_BOLD=""; C_DIM=""; C_MINT=""; C_CYAN=""; C_GREEN=""; C_AMBER=""; C_CORAL=""
fi

INSTALL_START="$(date +%s)"

banner() {
    local title="$1" sub="$2"
    local line="──────────────────────────────────────────────────────"
    printf "\n%s╭%s╮%s\n" "$C_MINT" "$line" "$C_RESET"
    printf "%s│%s  %s%-50s%s  %s│%s\n" "$C_MINT" "$C_RESET" "$C_BOLD" "$title" "$C_RESET" "$C_MINT" "$C_RESET"
    printf "%s│%s  %s%-50s%s  %s│%s\n" "$C_MINT" "$C_RESET" "$C_DIM" "$sub" "$C_RESET" "$C_MINT" "$C_RESET"
    printf "%s╰%s╯%s\n\n" "$C_MINT" "$line" "$C_RESET"
}

step() {
    printf "%s▸%s %s[%s]%s %s%s%s\n" "$C_CYAN" "$C_RESET" "$C_BOLD" "$1" "$C_RESET" "$C_BOLD" "$2" "$C_RESET"
}

ok()   { printf "  %s✓%s %s\n" "$C_GREEN" "$C_RESET" "$1"; }
warn() { printf "  %s!%s %s\n" "$C_AMBER" "$C_RESET" "$1"; }
err()  { printf "  %s✗%s %s\n" "$C_CORAL" "$C_RESET" "$1" >&2; }

usage() {
    cat <<'EOF'
Wibu-Shell Installer (https://github.com/Luxion-AI/wibu-shell)

Usage:
  ./install.sh [options]
  curl -fsSL https://raw.githubusercontent.com/Luxion-AI/wibu-shell/main/install.sh | bash -s -- [options]

Options:
  --prefix <dir>   Install binaries to <dir> (default: $WIBU_BIN_DIR or ~/.local/bin)
  --sync           Also deploy repo dotfiles to ~/.config/* after installing (with niri validate)
  --no-systemd     Install unit files without invoking systemctl --user
  --skip-build     Reuse existing target/release/* binaries instead of running cargo build
  -h, --help       Show this help message
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            if [ $# -lt 2 ]; then
                err "--prefix requires a directory argument."
                exit 2
            fi
            BIN_DIR="$2"
            shift 2
            ;;
        --sync)
            DO_SYNC=1
            shift
            ;;
        --no-systemd)
            NO_SYSTEMD=1
            shift
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            err "Unknown option '$1'. Run with --help for usage."
            exit 2
            ;;
    esac
done

check_build_deps() {
    local missing=()
    for cmd in git cargo rustc pkg-config; do
        if ! command -v "$cmd" >/dev/null 2>&1; then
            missing+=("$cmd")
        fi
    done
    if ! command -v cc >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1 && ! command -v clang >/dev/null 2>&1; then
        missing+=("C compiler (gcc/clang)")
    fi
    if [ "${#missing[@]}" -gt 0 ]; then
        err "Missing required build tools: ${missing[*]}"
        echo "" >&2
        echo "Install build prerequisites first:" >&2
        echo "  Arch / CachyOS: sudo pacman -S --needed base-devel git rust pkgconf pam wayland libxkbcommon pipewire" >&2
        echo "  Fedora:         sudo dnf install git cargo gcc pkgconf-pkg-config pam-devel wayland-devel libxkbcommon-devel pipewire-devel" >&2
        echo "  Debian/Ubuntu:  sudo apt install git cargo build-essential pkg-config libpam0g-dev libwayland-dev libxkbcommon-dev libpipewire-0.3-dev" >&2
        exit 1
    fi

    if [ "$SKIP_BUILD" -eq 0 ]; then
        local has_pam=0
        if [ -f /usr/include/security/pam_appl.h ] || [ -f /usr/local/include/security/pam_appl.h ]; then
            has_pam=1
        elif command -v ldconfig >/dev/null 2>&1 && ldconfig -p 2>/dev/null | grep -q 'libpam\.so'; then
            has_pam=1
        fi
        if [ "$has_pam" -eq 0 ]; then
            err "libpam development library not found (needed to link wibu-lock)."
            echo "  Arch / CachyOS: sudo pacman -S --needed pam" >&2
            echo "  Fedora:         sudo dnf install pam-devel" >&2
            echo "  Debian/Ubuntu:  sudo apt install libpam0g-dev" >&2
            exit 1
        fi
    fi
}

banner "Wibu-Shell Installer" "Target: $BIN_DIR"
check_build_deps

# Detect local repo if run as ./install.sh; otherwise clone/pull when piped via curl | bash
ROOT=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
    CANDIDATE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    if [ -f "$CANDIDATE/Cargo.toml" ] && { grep -q 'crates/daemon' "$CANDIDATE/Cargo.toml" 2>/dev/null || [ -d "$CANDIDATE/crates/daemon" ]; }; then
        ROOT="$CANDIDATE"
    fi
fi

if [ -z "$ROOT" ]; then
    ROOT="$DEFAULT_REPO"
    if [ -d "$ROOT/.git" ]; then
        step "0/4" "Updating repository in $ROOT"
        git -C "$ROOT" pull --ff-only
    else
        step "0/4" "Cloning $REPO_URL to $ROOT"
        mkdir -p "$(dirname "$ROOT")"
        git clone "$REPO_URL" "$ROOT"
    fi
fi

if [ "$SKIP_BUILD" -eq 1 ]; then
    step "1/4" "Skipping cargo build (--skip-build)"
    for bin in wibud wibu-ctl wibu-ui wibu-lock wibu-setup; do
        if [ ! -x "$ROOT/target/release/$bin" ]; then
            err "Missing $ROOT/target/release/$bin (run without --skip-build first)."
            exit 1
        fi
    done
    ok "All 5 prebuilt release binaries verified"
else
    step "1/4" "Building release binaries (5 binaries)"
    BUILD_T0="$(date +%s)"
    cargo build --release --manifest-path "$ROOT/Cargo.toml" --workspace
    ok "Release build complete in $(( $(date +%s) - BUILD_T0 ))s"
fi

step "2/4" "Installing binaries atomically to $BIN_DIR"
mkdir -p "$BIN_DIR" "$UNIT_DIR" "${CFG_DIR}/wibu-shell"
for bin in wibud wibu-ctl wibu-ui wibu-lock wibu-setup; do
    install -Dm755 "$ROOT/target/release/$bin" "$BIN_DIR/.$bin.new"
    mv -f "$BIN_DIR/.$bin.new" "$BIN_DIR/$bin"
done
ok "Installed wibud, wibu-ctl, wibu-ui, wibu-lock, wibu-setup"

step "3/4" "Installing systemd user units, icons & default config"
if [ "$BIN_DIR" = "$HOME/.local/bin" ]; then
    sed "s|/usr/bin/wibud|$BIN_DIR/wibud|g" \
        "$ROOT/packaging/systemd/wibud.service" > "$UNIT_DIR/wibud.service"
    sed "s|/usr/bin/wibu-ui|$BIN_DIR/wibu-ui|g" \
        "$ROOT/packaging/systemd/wibu-ui.service" > "$UNIT_DIR/wibu-ui.service"
else
    sed -e "s|/usr/bin/wibud|$BIN_DIR/wibud|g" \
        -e "s|Environment=PATH=|Environment=PATH=$BIN_DIR:|g" \
        "$ROOT/packaging/systemd/wibud.service" > "$UNIT_DIR/wibud.service"
    sed -e "s|/usr/bin/wibu-ui|$BIN_DIR/wibu-ui|g" \
        -e "s|Environment=PATH=|Environment=PATH=$BIN_DIR:|g" \
        "$ROOT/packaging/systemd/wibu-ui.service" > "$UNIT_DIR/wibu-ui.service"
fi

if [ -d "$ROOT/assets/icons/webapps" ]; then
    mkdir -p "${DATA_DIR}/wibu-shell/icons/webapps"
    cp -f "$ROOT/assets/icons/webapps/"*.png "${DATA_DIR}/wibu-shell/icons/webapps/"
fi

if [ ! -f "${CFG_DIR}/wibu-shell/config.toml" ] && [ -f "$ROOT/dotfiles/wibu-shell/config.toml" ]; then
    sed "s|{{HOME}}|$HOME|g" "$ROOT/dotfiles/wibu-shell/config.toml" > "${CFG_DIR}/wibu-shell/config.toml"
fi

if [ "$NO_SYSTEMD" != "1" ] && command -v systemctl >/dev/null 2>&1; then
    if systemctl --user daemon-reload >/dev/null 2>&1; then
        for svc in wibud.service wibu-ui.service; do
            systemctl --user enable "$svc" >/dev/null 2>&1 || true
            if systemctl --user is-active --quiet "$svc" 2>/dev/null; then
                systemctl --user restart "$svc" >/dev/null 2>&1 || true
            else
                systemctl --user start "$svc" >/dev/null 2>&1 || true
            fi
        done
        ok "Enabled & restarted wibud.service and wibu-ui.service"
    else
        warn "systemd --user bus unavailable; enable later with: systemctl --user enable --now wibud.service wibu-ui.service"
    fi
else
    ok "Unit files installed (systemd reload skipped)"
fi

if [ "$DO_SYNC" -eq 1 ]; then
    step "3.5/4" "Syncing dotfiles from $ROOT"
    PATH="$BIN_DIR:$PATH" "$BIN_DIR/wibu-setup" sync --repo "$ROOT"
fi

step "4/4" "Running diagnostics"
PATH="$BIN_DIR:$PATH" "$BIN_DIR/wibu-setup" doctor || true

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *)
        echo ""
        warn "$BIN_DIR is not in your current PATH!"
        echo "    Fish:      fish_add_path \"$BIN_DIR\""
        echo "    Bash/Zsh:  export PATH=\"$BIN_DIR:\$PATH\""
        ;;
esac

ELAPSED="$(( $(date +%s) - INSTALL_START ))"
line="──────────────────────────────────────────────────────"
printf "\n%s╭%s╮%s\n" "$C_GREEN" "$line" "$C_RESET"
printf "%s│%s  %s%-50s%s  %s│%s\n" "$C_GREEN" "$C_RESET" "$C_GREEN" "Wibu-Shell Ready (${ELAPSED}s)" "$C_RESET" "$C_GREEN" "$C_RESET"
printf "%s│%s  %s%-50s%s  %s│%s\n" "$C_GREEN" "$C_RESET" "$C_RESET" "Prefix: $BIN_DIR" "$C_RESET" "$C_GREEN" "$C_RESET"
printf "%s╰%s╯%s\n\n" "$C_GREEN" "$line" "$C_RESET"

echo "Useful commands:"
echo "  wibu-setup update --check      # check GitHub commits & repo status"
echo "  wibu-setup update --sync       # pull latest, rebuild, restart & sync dotfiles"
echo "  wibu-setup upgrade-system      # upgrade Arch/AUR/AppImage packages via zap-next"
echo "  wibu-setup sync --dry-run      # preview dotfiles before applying"
echo "  wibu-ctl ui launcher           # open 2.5D Omni-Launcher (Mod+Space)"
echo "  wibu-ctl ui settings           # open Live Settings Studio (Mod+I)"
