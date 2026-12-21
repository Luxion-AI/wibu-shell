# Wibu-Shell

100% standalone **Rust + Iced (`iced_layershell` / `iced_sessionlock`)** Wayland desktop shell, hardware daemon, PAM lockscreen, and dotfiles manager for **Niri** (`Luxion-AI/wibu-shell`) — styled in an adaptive **SekaiPop Dark-Enamel** wallpaper-driven design system and engineered for minimal RAM usage, native **144 Hz VSync**, and **0% idle GPU overhead** (auto-preferring Intel iGPU on NVIDIA Optimus laptops with zero NVIDIA Vulkan/EGL library maps).

## Highlights

- **Single Persistent Wayland Shell (`wibu-ui`):** Dynamic `wlr-layer-shell` daemon that keeps only **2 persistent idle surfaces** (Top Bar + Floating Dock / 8 Vulkan `dmabuf`s) and spawns/destroys all 14 overlay panels on demand (`NewLayerShell` / `RemoveWindow`), locked to native display VSync.
- **Top Bar & 7 Animated Popups:** Live active-app icon pill, scrollable workspaces with Urgent Coral Glow + right-click Workspace Window Manager popup, Now Playing + Audiophile EQ popup, Weather + Forecast popup, Calendar popup, Battery/Power popup, CPU/RAM/Net Resource Monitor popup, Notification History Center, live pulsing `● REC MM:SS` indicator, Caffeine/Night Light/Cinema/Game Mode badges, and mouse-wheel/middle-click/right-click QoL shortcuts.
- **2.5D ROG Phone 9 Omni-Search Launcher (`Mod+Space`):** Live calculator, unit & currency converter, `#HEX` swatch preview, Smart Jump-to-Window (`w:`), clipboard search (`c:`), quick commands (`>`), kaomoji picker (`:`), web shortcuts (`yt:`, `g:`, `aw:`, `gh:`), and on-demand translator (`tr:`, `tr-en:`, `tr-ja:`).
- **WibuPhone OS 2.5 Virtual Smartphone (`Mod+M`):** Mirrored right-tilted (`yaw -33°`, bottom-left) 2.5D ROG Phone 9 running an interactive simulated OS inside the 3D screen — Lock Screen + Fingerprint wake, Dynamic Island, pull-down Quick Shade + Flashlight halo, Multitasking Recents, detailed Settings (6 wallpapers, Dark/Light mode, carrier, 3D pose/position, Storage, Battery, 5-tap Dev Mode), plus 10 simulated apps (`WibuChat` NPC messenger, `Telepon` Dialer + USSD + Fake Call, `SekaiGram`, `WibuGacha` 1×/10× + pity, playable `Neon Snake`, `Kamera`, `WibuStore`, `Kalkulator`, and persistent `Catatan`).
- **Audiophile Now Playing, Pro-Q 3 RTA FFT & Auto-EQ:** Interactive 10-band Catmull-Rom EQ graph with zero-idle PipeWire 2048-pt FFT spectrum wave + peak hold, event-driven **Auto-EQ per Output Device** (auto-switches EasyEffects 8.3.3 presets on IEM/Bluetooth/Speaker change), preamp slider, 6 quick audiophile curves (`Flat`, `Harman`, `V-Shape`, `Vocal`, `Bass+`, `Anime`), searchable preset library, live bypass toggle, seekable diamond timeline, and multi-player MPRIS switcher — preserving active Convolver/Limiter plugins non-destructively.
- **Compact 4-Tab 2.5D Control Hub (`Mod+A` — `Quick · Audio · Net · Power`):**
  - `Quick`: Power profile (`Saver` / `Balanced` / `Boost`), TUXEDO Fan mode, Volume/Mic/Brightness/KBD sliders, RGB backlight presets, Night Light (`wlsunset`), Caffeine (`systemd-inhibit`), Airplane Mode, DND, Screenshot & Screen Recorder (`wf-recorder`).
  - `Audio`: Default output/input switcher, live per-app PipeWire volume mixer, and EasyEffects bypass/preset quick controls.
  - `Net`: Interactive **Wi-Fi scanner & picker** (saved badges, inline WPA password prompt, disconnect/forget) and **Bluetooth scanner & picker** (12s live discovery, one-tap pair + trust + connect, disconnect/unpair).
  - `Power`: Live TUXEDO / sysfs telemetry (CPU/GPU temps, fan RPM, charge rate), Charge Guard thresholds, and Fn-Lock.
- **Clipboard & Scratchpad Studio (`Mod+V`):** `wibud`-supervised Wayland text & image clipboard manager (`cliphist` + `wl-paste`) with cached PNG thumbnails, persistent text & image pins, smart type tags (`URL`/`CODE`/`COLOR`/`IMAGE`), instant Copy + Auto-Paste (`wtype`), and persistent Quick Scratchpad.
- **Smart Cinema/Game Modes, Telemetry HUD & System Alerts:** Auto-detects fullscreen media/browsers (enables Caffeine + DND and restores on exit) and games (switches power/fan boost + DND + transparent click-through telemetry HUD pill, restoring on exit), plus a 20s Smart Alerts watchdog (low battery, Charge Guard target, sustained CPU thermal, newly connected BT battery %).
- **Native Wallpaper & Matugen Theme Studio + Live Settings Studio:** Built-in wallpaper gallery (`skwd-helm` + `~/Pictures/Wallpapers` with cached thumbnails), 7 Matugen schemes, 4 contrast presets, live 6-swatch palette preview, Wallpaper-Synced RGB Keyboard toggle, and a 4-tab visual `config.toml` editor (`wibu-ctl ui settings`) with hot-reload and 1-click `wibu-setup capture`.
- **Native Lockscreen (`wibu-lock`), Polkit Agent, Frozen-Screen Screenshot Picker + OCR, Power Deck & MC Tablet:** Complete Wayland `ext-session-lock-v1` PAM lockscreen, D-Bus Polkit AuthenticationAgent, frozen-screen region picker with Copy/Save/Annotate/OCR/Record + slide-in preview card, 2.5D Power Deck (`XF86PowerOff`), and Pterodactyl Minecraft server console tablet (`Mod+G`).

## Architecture & Crates

| Crate / Binary | Role |
| :--- | :--- |
| `crates/proto` (`wibu-proto`) | Shared Unix-socket JSON-RPC protocol (`$XDG_RUNTIME_DIR/wibu-shell.sock`, `wibu-ui.sock`) |
| `crates/daemon` (`wibud`) | Async core daemon: `$NIRI_SOCKET` EventStream (with runtime socket auto-discovery), `org.freedesktop.Notifications`, Polkit AuthenticationAgent, System D-Bus (`tccd`, `PowerProfiles`, `login1`), EasyEffects 8.3.3 & PipeWire mixer, `cliphist` supervisor, `nmcli`/`bluetoothctl`, Smart Cinema/Game Modes, Alerts watchdog, Matugen theme sync |
| `crates/ctl` (`wibu-ctl`) | Sub-millisecond synchronous CLI client for Niri keybinds and IPC (`ui`, `osd`, `audio`, `sys`, `mode`, `clip`, `theme`, `niri`, `laptop`, `notify`, `screenshot`, `pick-color`, `record`, `lock`, `wallpaper`) |
| `crates/ui` (`wibu-ui`) | Standalone persistent Wayland UI (`iced` + `iced_layershell` + `tiny-skia` + `cosmic-text`) |
| `crates/lock` (`wibu-lock`) | Standalone Wayland `ext-session-lock-v1` PAM lockscreen (`iced_sessionlock`) |
| `crates/setup` (`wibu-setup`) | Diagnostics (`doctor`), Niri autostart helper (`install`), dotfile sync (`sync`), reverse capture (`capture`), and self-updater (`update`) |
| `dotfiles/` | Versioned desktop dotfiles (`niri`, `alacritty`, `btop`, `yazi`, `skwd-wall-v2`, `wibu-shell`) using `{{HOME}}` templating |

## Prerequisites

### 1. Build & Core Runtime Dependencies

**Arch Linux / CachyOS:**

```sh
sudo pacman -S --needed base-devel git rust pkgconf pam wayland libxkbcommon pipewire \
  niri dbus polkit wl-clipboard grim slurp wireplumber
```

**Optional Feature Packages (Recommended for full experience):**

```sh
sudo pacman -S --needed cliphist wtype matugen easyeffects playerctl ffmpeg \
  wf-recorder wlsunset tesseract swappy networkmanager bluez-utils
```

- **Animated wallpapers (optional):** `skwd-wall-v2` (from AUR/GitHub; if absent, `wibu-ctl wallpaper` automatically falls back to Wibu-Shell's built-in Native Wallpaper & Matugen Studio).
- **TUXEDO / Clevo laptop hardware controls (optional):** `tuxedo-control-center-bin` (`tccd`) or `power-profiles-daemon` for generic laptops.
- **UI Fonts (Recommended):** `Google Sans Flex` (UI typography) and `Material Symbols Rounded` (vector icons — e.g. `ttf-material-symbols-variable-git` on AUR). `wibu-setup doctor` verifies both via `fc-list`.

**Fedora:**
```sh
sudo dnf install git cargo gcc pkgconf-pkg-config pam-devel wayland-devel libxkbcommon-devel pipewire-devel niri grim slurp wl-clipboard
```

**Debian / Ubuntu:**
```sh
sudo apt install git cargo build-essential pkg-config libpam0g-dev libwayland-dev libxkbcommon-dev libpipewire-0.3-dev grim slurp wl-clipboard
```

## Installation

### Option 1: One-Line Installer (Recommended)

Clones `~/Projects/wibu-shell`, checks build dependencies, compiles all 5 release binaries (`wibud`, `wibu-ctl`, `wibu-ui`, `wibu-lock`, `wibu-setup`), installs atomically to `~/.local/bin`, installs user systemd services & webapp icons, enables/restarts `wibud.service` & `wibu-ui.service`, and runs `wibu-setup doctor`:

```sh
curl -fsSL https://raw.githubusercontent.com/Luxion-AI/wibu-shell/main/install.sh | bash
```

### Option 2: Install from Local Clone

```sh
git clone https://github.com/Luxion-AI/wibu-shell ~/Projects/wibu-shell
cd ~/Projects/wibu-shell
./install.sh
```

Useful installer flags & environment overrides:

```sh
./install.sh --help              # show all installer options
./install.sh --sync              # install binaries + deploy repo dotfiles to ~/.config/*
./install.sh --prefix /usr/local/bin   # custom binary install directory (or WIBU_BIN_DIR=...)
./install.sh --no-systemd        # install files without touching systemctl --user
./install.sh --skip-build        # reinstall existing target/release/* binaries without rebuilding
```

> **PATH Note:** Make sure `~/.local/bin` is in your `$PATH` so Niri keybinds (`spawn "wibu-ctl" ...`) can locate the binaries:
> - **Fish:** `fish_add_path ~/.local/bin`
> - **Bash / Zsh:** `export PATH="$HOME/.local/bin:$PATH"`

### Option 3: Arch / CachyOS Native Package (`PKGBUILD`)

```sh
git clone https://github.com/Luxion-AI/wibu-shell ~/Projects/wibu-shell
cd ~/Projects/wibu-shell/packaging/arch
makepkg -si
systemctl --user enable --now wibud.service wibu-ui.service
```

## Post-Install, Dotfiles & Self-Update Workflow

`install.sh` intentionally does **not** overwrite your existing `~/.config/niri/*` unless you pass `--sync` or run `wibu-setup sync`. Preview changes first (especially `dotfiles/niri/cfg/display.kdl` if your monitor is not `eDP-1` 1920×1080@144Hz):

```sh
wibu-setup doctor                # verify binaries, Wayland tools, fonts, services & PATH
wibu-setup sync --dry-run        # preview dotfiles changes before applying
wibu-setup sync                  # deploy dotfiles (backs up originals + runs `niri validate` with rollback)
wibu-setup capture               # pull local edits from ~/.config/* back into dotfiles/
wibu-setup update --sync         # git pull, rebuild all binaries, restart services & sync dotfiles
```

## Default Keybinds (Niri)

| Keybind | Action |
| :--- | :--- |
| `Mod+Space` | 2.5D ROG Phone 9 Omni-Search Launcher |
| `Mod+A` / `Mod+Shift+C` | 4-Tab 2.5D Control Hub (`Quick · Audio · Net · Power`) |
| `Mod+M` | WibuPhone OS 2.5 Virtual Smartphone |
| `Mod+V` | Clipboard & Scratchpad Studio (`Mod+Shift+V` toggles floating/tiling) |
| `Mod+G` | Minecraft Pterodactyl Console Tablet |
| `Mod+Shift+W` | Wallpaper Selector (`skwd-wall-v2` or native Wallpaper & Matugen Studio) |
| `Mod+P` / `Print` | Frozen-Screen Region Screenshot Picker (`Shift+Print`: fullscreen) |
| `Mod+Shift+T` | Region Screenshot OCR (copy extracted text) |
| `Mod+Alt+P` | Native Wayland Color Picker (`#HEX` to clipboard) |
| `Mod+Alt+R` | Toggle Region Screen Recorder (`wf-recorder`) |
| `Mod+Shift+L` | Native Wayland PAM Lock Screen (`wibu-lock`) |
| `XF86PowerOff` | 2.5D Power Deck (Lock / Sleep / Reboot / Shutdown / Logout) |
| `Mod+Alt+B` / `Mod+Alt+D` | Toggle Top Bar / Floating Dock |
| `XF86Audio*` / `XF86MonBrightness*` | Hardware Volume / Mic / Brightness with Native Animated OSD |

## CLI Reference (`wibu-ctl`)

```sh
wibu-ctl ping                                # check wibud health & uptime
wibu-ctl config get                          # inspect live ShellConfig JSON
wibu-ctl ui launcher                         # toggle 2.5D Omni-Search Launcher
wibu-ctl ui pocket [home|settings|snake|...] # toggle WibuPhone OS 2.5 (or jump straight to an app)
wibu-ctl ui panel [quick|audio|net|power]    # toggle Control Hub (optionally on a specific tab)
wibu-ctl ui clipboard                        # toggle Clipboard & Scratchpad Studio
wibu-ctl ui wallpapers                       # toggle Native Wallpaper & Matugen Theme Studio
wibu-ctl ui settings                         # toggle Live Settings Studio
wibu-ctl ui powermenu                        # toggle 2.5D Power Deck
wibu-ctl ui screenshot                       # open Frozen-Screen Region Picker
wibu-ctl ui mc                               # toggle MC Pterodactyl Tablet
wibu-ctl ui bar-media [eq|presets]           # toggle Top Bar Media/EQ popup
wibu-ctl ui close [panel]                    # close all overlays or a specific panel
wibu-ctl mode status | game on | cinema on | hud on
wibu-ctl audio status | bypass off | preset "<name>"
wibu-ctl sys status | wifi-scan | wifi-connect <ssid> [pw] | bt-scan on | night-light 4200 | caffeine on
wibu-ctl theme palette | sync | apply <wallpaper-path>
wibu-ctl clip list | clear
wibu-ctl niri status | focus-ws <id> | focus-win <id> | close-win <id>
wibu-ctl notify "Title" "Body"               # send desktop notification toast
wibu-lock                                    # lock session immediately
```

## Credits & Inspirations

Wibu-Shell owes its visual direction, workflow ideas, and wallpaper/theming integration to these awesome open-source projects:

- **[SekaiPop](https://github.com/Blapples/SekaiPop)** by **Blapples** *(GPL-3.0)* — the original desktop shell UI/UX inspiration (Dark-Enamel & halftone SekaiPlate visual language, ROG Phone launcher/control center aesthetic, Pterodactyl MC Tablet concept, OSD, and Material You / Matugen workflow).
- **[skwd-wall](https://github.com/liixini/skwd-wall)** by **liixini** *(MIT)* — animated Wayland wallpaper selector & daemon driving Matugen `externalMatugenCommand` palette updates.
- **[iced](https://github.com/iced-rs/iced)** & **[iced_layershell](https://github.com/waycrate/exwlshelleventloop)** — Rust GUI, Wayland layer-shell, and session-lock integration.
- **[Niri](https://github.com/YaLTeR/niri)** — scrollable-tiling Wayland compositor & clean JSON IPC.

## License

GPL-3.0-or-later
