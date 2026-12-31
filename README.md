<div align="center">

# Wibu-Shell

**Standalone Rust + Iced Wayland desktop shell, hardware daemon, PAM lockscreen, SDDM greeter, and Plymouth boot theme for [Niri](https://github.com/YaLTeR/niri).**

Styled in an adaptive **SekaiPop Dark-Enamel** design system — built for **144 Hz VSync**, low RAM usage, **0% idle GPU overhead**, and seamless **boot → login → desktop → poweroff** visual continuity.

[![Rust](https://img.shields.io/badge/Rust-2024_Edition-f74c00?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Wayland](https://img.shields.io/badge/Wayland-Niri-5c85ff?style=flat-square)](https://github.com/YaLTeR/niri)
[![Iced](https://img.shields.io/badge/UI-Iced_0.14-89b4fa?style=flat-square)](https://github.com/iced-rs/iced)
[![Themes](https://img.shields.io/badge/Themes-18_Presets_%C3%97_4_Modes-a6e3a1?style=flat-square)](#themes--scenes)
[![zap-next](https://img.shields.io/badge/Pkg_Manager-zap--next_(Zig)-f7a41d?style=flat-square&logo=zig&logoColor=white)](https://github.com/Luxion-AI/zap-next)
[![License](https://img.shields.io/badge/License-GPL--3.0--or--later-blue?style=flat-square)](LICENSE)

<br>

<img src="assets/screenshots/sddm-gacha.jpg" alt="Wibu-Shell SDDM Gacha Login Screen" width="92%">

</div>

---

## Visual Showcase

Every desktop screenshot below is captured live on a clean workspace (`eDP-1`, `1920×1080 @ 144 Hz`, Matcha theme) with zero background app clutter.

### Boot & Login Continuity

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/plymouth-boot.png" alt="Plymouth v2 Boot Splash" width="100%">
      <br><sub><b>Plymouth v2 Boot Splash</b> — counter-rotating dual gyro rings, dynamic preset chip &amp; 16-segment gauge</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/sddm-poster.jpg" alt="SDDM Calendar Poster Mode" width="100%">
      <br><sub><b>SDDM Poster Mode</b> — continuous 3-panel panoramic triptych, keycap clock, calendar &amp; integrated profile footer</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/sddm-theme-wheel.jpg" alt="SDDM Theme Quick Wheel" width="100%">
      <br><sub><b>SDDM Radial Theme Wheel</b> — live 2-page 18-preset picker with instant preview (<code>Alt+T</code>, showing Atelier <code>Retro Amber</code>)</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/settings-dark.jpg" alt="Settings Studio Dark Mode" width="100%">
      <br><sub><b>Settings Studio (Dark Enamel)</b> — searchable live <code>config.toml</code> editor with hot-reload &amp; Boot Sync badge</sub>
    </td>
  </tr>
</table>

### 3-Mode Radial Quick-Wheel (`Tools · Themes · Scenes`)

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/wheel-tools.jpg" alt="Radial Tools Wheel" width="100%">
      <br><sub><b>Tools Wheel (<code>Mod+X</code>)</b> — Snip, OCR, Color Picker, Walls, Hub, EQ Pad, Clips &amp; Lock</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/wheel-atelier.jpg" alt="Desktop 2-Page Theme Wheel Atelier" width="100%">
      <br><sub><b>Theme Wheel — Page 2 Atelier (<code>Mod+Shift+X</code>)</b> — <code>Matcha</code>, <code>Nord</code>, <code>Espresso</code>, <code>Gruvbox</code>, <code>Blueprint</code>, <code>Sunset</code></sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/wheel-scenes.jpg" alt="1-Click Scenes Wheel" width="100%">
      <br><sub><b>Scenes Wheel (<code>Mod+Alt+Y</code>)</b> — <code>CODE</code>, <code>CHILL</code>, <code>OVERLORD</code> &amp; <code>COZY</code> presets (no apps auto-launched)</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/wall-stage.jpg" alt="Wallpaper Stage Carousel" width="100%">
      <br><sub><b>Wallpaper Stage (<code>Mod+Shift+W</code>)</b> — per-monitor targeting (<code>ALL · HDMI-A-2 · eDP-1</code>) &amp; 144 Hz GPU shader wipes</sub>
    </td>
  </tr>
</table>

### 2.5D Launcher, Control Hub, WibuPhone & Multi-Display Studio

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/launcher.jpg" alt="2.5D ROG Phone 9 Omni-Search Launcher" width="100%">
      <br><sub><b>2.5D Omni-Search Launcher (<code>Mod+Space</code>)</b> — tilted app drawer, calc, converter &amp; live commands</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/hub-panel.jpg" alt="4-Tab 2.5D Control Hub" width="100%">
      <br><sub><b>2.5D Control Hub (<code>Mod+A</code>)</b> — Quick toggles, PipeWire mixer, Wi-Fi/BT, power profile &amp; window jump</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/pocket-phone.jpg" alt="WibuPhone OS 4.0 Virtual Smartphone" width="100%">
      <br><sub><b>WibuPhone OS 4.0 (<code>Mod+M</code>)</b> — interactive virtual phone with real laptop bridge &amp; built-in mini-apps</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/display-studio.jpg" alt="Multi-Display Studio" width="100%">
      <br><sub><b>Multi-Display Studio (<code>Mod+Shift+D</code>)</b> — magnetic drag-and-drop, CRTC gamma dimming/warmth &amp; hotplug profiles</sub>
    </td>
  </tr>
</table>

### Adaptive Light / Dark Parity

<p align="center">
  <img src="assets/screenshots/settings-light.jpg" alt="Settings Studio Light SekaiPop Mode" width="84%">
  <br><sub><b>Light (SekaiPop) Mode</b> — full token parity across shell surfaces, terminals, keycaps, notifications &amp; SDDM</sub>
</p>

---

## Core Features

### Persistent Wayland Shell (`wibu-ui`)
- **Minimal Idle Footprint:** Keeps only **2 persistent `wlr-layer-shell` surfaces** (Top Bar + Floating Dock) and spawns/destroys all overlay panels on demand.
- **Velocity-Preserving Spring Motion:** Unified `Spring1D` damped harmonic oscillator synced to display VSync (`iced::window::frames()`), plus a global **Reduced Motion** toggle.
- **Event-Driven Updates:** Subscribes to `$XDG_RUNTIME_DIR/wibud-events.sock` instead of tight polling loops.
- **Context-Aware Top Bar:** Active app pill, scrollable workspaces with Urgent Coral Glow, live `REC mm:ss` / `GAME` / `CINEMA` / `DND` status pills, and animated popups (Media + EQ, Weather, Calendar, Battery/Power, CPU/RAM/Net monitor, Notification Center with clickable D-Bus action buttons, Tray, Privacy, Updates).
- **3-Mode Radial Quick-Wheel:** Cycle seamlessly with `Tab` between **Tools** (`Mod+X`), **2-Page Themes** (`Mod+Shift+X`), and **Scenes** (`Mod+Alt+Y`).

### Studios & Productivity
- **Omni-Search Launcher (`Mod+Space`):** Calculator, unit/currency converter, `#HEX` swatch preview, Jump-to-Window (`w:`), clipboard (`c:`), native **[zap-next](https://github.com/Luxion-AI/zap-next)** package search & installer (`zap:<pkg>`, `pkg:<pkg>`), web shortcuts (`yt:`, `g:`, `aw:`, `aur:`, `gh:`), translator (`tr:`, `tr-en:`, `tr-ja:`), and live commands (`> updates`, `> upgrade`, `> theme <id> [mode]`, `> dim <pct>`, `> warm <K|off>`, `> shader <preset>`, `> wall next|prev|random`, `> sync boot`, `> scene <id>`).
- **Native [`zap-next`](https://github.com/Luxion-AI/zap-next) All-in-One Package Manager Integration:** Sub-30 ms `mmap` AUR (`zap -Qua`) & official repo (`zap -Qur`) update telemetry inside `wibud`'s Top Bar Updates badge (`Mod+Alt+U`), 1-click full Arch + AUR + AppImage upgrades via `wibu-setup upgrade-system` (`zap -Syu`) with core-package reboot advisories, `wibu-setup doctor` health checks, and seamless graphical privilege prompts via Wibu-Shell's built-in SekaiPop Polkit agent.
- **Multi-Display Studio (`Mod+Shift+D`):** Drag-and-drop magnetic monitor canvas, resolution/refresh/scale/rotation/VRR controls, native **CRTC Gamma LUT** per-monitor dimming & color warmth (including external HDMI displays!), auto-hotplug profiles, and a 15-second auto-revert safety timer.
- **Wallpaper Stage & Studio (`Mod+Shift+W`):** Per-monitor independent wallpapers (`ALL` or specific output), cached thumbnails, Wallhaven search, Matugen color extraction, and 144 Hz GPU shader transitions.
- **Live Settings Studio (`Mod+I`):** Searchable 5-tab `config.toml` editor (`UI · Display · Modes · Alerts · System`), Boot Sync indicator, and **Look Pack Export/Import** (`skwd-helm`).
- **Clipboard & Scratchpad Studio (`Mod+V`):** `cliphist`-backed text/image history with cached PNG thumbnails, persistent pins, type tags, auto-paste (`wtype`), and scratchpad.
- **Screenshot Picker, OCR & QR:** Frozen-screen region picker with Copy/Save/Annotate (`swappy`), OCR (`tesseract`), local QR scanning, color picker zoom loupe (`Mod+Alt+P`), and `wf-recorder` toggle (`Mod+Alt+R`).

### Control Hub, Audio & Virtual Phone
- **4-Tab 2.5D Control Hub (`Mod+A`):** `Quick` (power/fan/sliders/night light/caffeine/DND/record), `Audio` (PipeWire output/input + per-app mixer + EasyEffects bypass), `Net` (Wi-Fi & Bluetooth scanners + inline WPA prompt), and `Power` (sysfs/TUXEDO telemetry, Charge Guard, Fn-Lock).
- **Audiophile EQ & Auto-EQ:** 10-band Catmull-Rom curve, PipeWire 2048-pt FFT spectrum visualizer, 6 curves (`Flat`, `Harman`, `V-Shape`, `Vocal`, `Bass+`, `Anime`), and automatic per-device EasyEffects preset switching.
- **WibuPhone OS 4.0 (`Mod+M`):** Interactive 2.5D ROG Phone 9 virtual smartphone with real laptop bridge, 9-page settings, Dynamic Island, recents, and built-in mini-apps.
- **Movable Game HUD & Smart Modes:** Auto-hides top bar on fullscreen games with edge hover peek; auto-applies Gaming/Cinema profiles and displays a movable 6-preset HUD pill.
- **Extras:** Native Wayland `ext-session-lock-v1` PAM lockscreen (`wibu-lock`), Polkit AuthenticationAgent, 2.5D Power Deck (`XF86PowerOff`), Window Stash Deck (`Mod+Alt+S`), and Pterodactyl MC Console Tablet (`Mod+G`).

---

## Boot-to-Desktop Continuity

```mermaid
flowchart LR
    A["Desktop Theme Change<br/>(wibud)"] --> B["/var/lib/wibu-shell/<br/>sddm-sync/theme.json"]
    B --> C["wibu-boot-sync.path<br/>(systemd watcher)"]
    C --> D["wibu-sync-boot --fast<br/>(Plymouth + Limine ~1.7s)"]
    D --> E["wibu-sync-boot --initrd-debounced<br/>(rebuild initramfs)"]
    E --> F["Plymouth v2 Splash<br/>(dynamic preset chip)"]
    F --> G["SDDM wibu-sekai<br/>(wibu-sddm-compositor → eDP-1)"]
    G --> H["Niri + Wibu-Shell<br/>(full dual-monitor session)"]
```

- **Dual-Monitor SDDM Fix (`packaging/scripts/wibu-sddm-compositor`):** Pins `WLR_DRM_DEVICES` dynamically to the GPU owning a connected internal laptop panel (`eDP-*` / `LVDS-*` / `DSI-*`) and launches `cage -s -m last --` so dual-monitor setups never split the login screen in half. Gracefully falls back to all DRM cards if no internal panel is connected.
- **Password-Free Automatic Boot Sync:** Systemd path unit (`packaging/systemd/wibu-boot-sync.path`) watches theme updates and refreshes Plymouth v2 colors, Limine branding, and initramfs automatically (with boot-time catch-up if you reboot right after switching themes).

---

## Themes & Scenes

- **18 Theme Presets** (live-synced across desktop, terminals `alacritty`/`fish`, SDDM, and Plymouth boot splash):
  - **Page 1 — Classics (12):** `vs`, `leoneed`, `mmj`, `vbs`, `wxs`, `nightcord`, `titanium`, `catppuccin`, `tokyo`, `sakura`, `rose`, `mono`
  - **Page 2 — Atelier (6):** `matcha`, `nord`, `espresso`, `gruvbox`, `blueprint`, `sunset`
- **4 Contrast Modes:** `dark` (Enamel), `darker` (AMOLED), `light` (SekaiPop), and `mono`
- **4 Scene Presets** (`Mod+Alt+Y` or `wibu-ctl scene <id>`, applies theme/power/shader/layout tweaks without launching apps):
  - `coding` (`CODE`) · `gaming-chill` (`CHILL`) · `gaming-overlord` (`OVERLORD`) · `chill` (`COZY`)

---

## Architecture & Crates

| Crate / Binary | Responsibility |
| :--- | :--- |
| `crates/proto` (`wibu-proto`) | Shared IPC types and Unix-socket JSON-RPC protocol (`wibu-shell.sock`, `wibu-ui.sock`) |
| `crates/daemon` (`wibud`) | Async core daemon: Niri EventStream, D-Bus notifications (with action buttons), Polkit agent, PipeWire/EasyEffects, CRTC gamma LUT, display profiles, scenes, SFX, event broadcast socket, `cliphist`, `nmcli`/`bluetoothctl`, theme sync & boot sync trigger |
| `crates/ctl` (`wibu-ctl`) | Fast synchronous CLI for Niri keybinds, IPC toggles, scenes, display dimming/warmth, themes & screenshots |
| `crates/ui` (`wibu-ui`) | Persistent Wayland UI (`iced 0.14` + `iced_layershell` + `tiny-skia` + `cosmic-text`) with modular `daemon_ui/` and `sticker_ui/` architecture |
| `crates/lock` (`wibu-lock`) | Standalone Wayland `ext-session-lock-v1` PAM + fingerprint lockscreen (`iced_sessionlock`) |
| `crates/setup` (`wibu-setup`) | Diagnostics (`doctor`), dotfile sync (`sync`), reverse capture (`capture`), and GitHub self-updater (`update`) |
| `packaging/` | Arch `PKGBUILD`, user & system systemd units, SDDM `wibu-sekai` theme + `10-wayland.conf`, Plymouth v2 theme, and `wibu-sync-boot` / `wibu-sddm-compositor` scripts |
| `dotfiles/` | Versioned configs (`niri`, `alacritty`, `btop`, `yazi`, `skwd-wall-v2`, `wibu-shell`) with `{{HOME}}` templating |

---

## Prerequisites

**Arch Linux / CachyOS (Build + Core Runtime):**

```sh
sudo pacman -S --needed base-devel git rust pkgconf pam wayland libxkbcommon pipewire \
  niri dbus polkit wl-clipboard grim slurp wireplumber
```

**Optional Feature Packages (Recommended):**

```sh
sudo pacman -S --needed cliphist wtype matugen easyeffects playerctl ffmpeg \
  wf-recorder tesseract swappy networkmanager bluez-utils
```

- **All-in-one package manager (recommended):** **[zap-next](https://github.com/Luxion-AI/zap-next)** (`zap`) — ultra-fast Zig package manager for official repos, AUR & AppImages (powers `wibud` Updates badge, `Mod+Space` `zap:<pkg>`, and `wibu-setup upgrade-system`; gracefully falls back to `paru`/`yay`/`pacman`).
- **Animated wallpapers (optional):** `skwd-wall-v2` (if absent, Wibu-Shell falls back to its built-in Wallpaper Stage & Studio).
- **Fonts (recommended):** `Google Sans Flex` and `Material Symbols Rounded` (`ttf-material-symbols-variable-git` on AUR). Run `wibu-setup doctor` to verify.
- **Fedora / Debian-Ubuntu:**
  ```sh
  # Fedora
  sudo dnf install git cargo gcc pkgconf-pkg-config pam-devel wayland-devel libxkbcommon-devel pipewire-devel niri grim slurp wl-clipboard
  # Debian / Ubuntu
  sudo apt install git cargo build-essential pkg-config libpam0g-dev libwayland-dev libxkbcommon-dev libpipewire-0.3-dev grim slurp wl-clipboard
  ```

---

## Installation

### Option 1: One-Line Installer (Recommended)

```sh
curl -fsSL https://raw.githubusercontent.com/Luxion-AI/wibu-shell/main/install.sh | bash
```

### Option 2: From Local Clone

```sh
git clone https://github.com/Luxion-AI/wibu-shell ~/Projects/wibu-shell
cd ~/Projects/wibu-shell
./install.sh
```

Useful installer flags:

```sh
./install.sh --help                     # show all options
./install.sh --sync                     # also deploy repo dotfiles to ~/.config/* (runs niri validate)
./install.sh --prefix /usr/local/bin    # custom binary directory (or WIBU_BIN_DIR=...)
./install.sh --no-systemd               # skip systemctl --user enable/restart
./install.sh --skip-build               # reuse existing target/release/* binaries
```

> **PATH Tip:** Ensure `~/.local/bin` is on your `$PATH`:
> - **Fish:** `fish_add_path ~/.local/bin`
> - **Bash / Zsh:** `export PATH="$HOME/.local/bin:$PATH"`

### Option 3: Arch / CachyOS Package (`PKGBUILD`)

```sh
cd ~/Projects/wibu-shell/packaging/arch
makepkg -si
systemctl --user enable --now wibud.service wibu-ui.service
```

---

## Dotfiles, Updates & VM Testing

`install.sh` never overwrites your existing `~/.config/niri/*` unless you pass `--sync` or run `wibu-setup sync`. Always preview first:

```sh
wibu-setup doctor            # check binaries, tools, fonts, services & PATH
wibu-setup sync --dry-run    # preview dotfile changes
wibu-setup sync              # deploy dotfiles (backups + `niri validate` rollback guard)
wibu-setup capture           # pull edits from ~/.config/* back into dotfiles/
wibu-setup update --sync     # pull latest Luxion-AI/wibu-shell, rebuild, restart & sync
wibu-setup upgrade-system    # upgrade Arch + AUR + AppImages via zap-next (with core reboot summary)
```

> **Safe Testing in a VM (KVM / QEMU):**
> Install `sudo pacman -S --needed qemu-desktop libvirt virt-manager edk2-ovmf`, enable `libvirtd.service`, add yourself to `libvirt`, enable **UEFI (OVMF)** + **Virtio 3D**, and take a `clean-base` snapshot after installing Arch/CachyOS. Test fresh installs via `install.sh --sync` and auto-updates via `git reset --hard HEAD~1 && wibu-setup update --sync`.

---

## Default Keybinds (Niri)

| Keybind | Action |
| :--- | :--- |
| `Mod+Space` | 2.5D Omni-Search Launcher |
| `Mod+A` / `Mod+Shift+C` | 4-Tab 2.5D Control Hub (`Quick · Audio · Net · Power`) |
| `Mod+M` | WibuPhone OS 4.0 Virtual Smartphone |
| `Mod+X` | Radial Quick-Wheel (`Tools` mode; `Tab` cycles `Themes` / `Scenes`) |
| `Mod+Shift+X` | Radial Theme Wheel (18 presets, 2 pages) |
| `Mod+Alt+Y` | Scenes Wheel (`CODE` / `CHILL` / `OVERLORD` / `COZY`) |
| `Mod+I` | Live Settings Studio |
| `Mod+Shift+D` | Visual Multi-Display Studio |
| `Mod+Shift+W` | Wallpaper Stage Carousel (`Mod+Ctrl+W`: random, `Mod+Alt+Left/Right`: prev/next) |
| `Mod+V` | Clipboard & Scratchpad Studio |
| `Mod+Alt+S` | Window Stash Deck |
| `Mod+Alt+Q` | 2.5D Handheld EQ Pad |
| `Mod+Alt+H` | Toggle Movable Game HUD Pill |
| `Mod+Shift+Escape` | System Monitor & Task Manager |
| `Mod+N` | Notifications & DND Center |
| `Mod+P` | Frozen-Screen Region Screenshot Picker |
| `Mod+Shift+T` / `Mod+Shift+Q` | Screenshot OCR / Local QR Scanner |
| `Mod+Alt+P` / `Mod+Alt+R` | Color Picker (Zoom Loupe) / Screen Recorder (`wf-recorder`) |
| `Mod+Shift+L` | Lock Screen (`wibu-lock`) |
| `Mod+G` | Minecraft Pterodactyl Console Tablet |
| `Mod+Slash` / `Mod+Alt+Slash` | Keybind Cheatsheet / Visual Keybind Map |
| `Mod+Alt+B` / `Mod+Alt+D` | Toggle Top Bar / Floating Dock |
| `XF86PowerOff` / `Mod+Shift+P` | 2.5D Power Deck |

---

## CLI Quick Reference (`wibu-ctl`)

```sh
wibu-ctl ping                                                # daemon health & uptime
wibu-ctl ui launcher | panel [quick|audio|net|power]         # toggle launcher or Control Hub
wibu-ctl ui pocket [sub] | settings [display] | monitor      # virtual phone, settings, sysmon
wibu-ctl ui wheel | theme-wheel | scenes-wheel | wall-strip  # radial wheels & wallpaper stage
wibu-ctl scene <coding|gaming-chill|gaming-overlord|chill>   # apply 1-click scene preset
wibu-ctl theme preset <id> [dark|darker|light] | sync-boot   # switch theme or trigger boot sync
wibu-ctl display status                                      # inspect connected displays
wibu-ctl display brightness external 70                      # adjust external screen gamma dim
wibu-ctl display warmth external 4200                        # adjust external color temperature
wibu-ctl mode status | game on | cinema on | hud on          # smart modes & Game HUD pill
wibu-ctl audio status | bypass off | preset "<name>"         # PipeWire & EasyEffects control
wibu-ctl sys wifi-scan | bt-scan on | caffeine on            # network & power shortcuts
wibu-ctl notify "Title" "Body"                               # send toast notification
wibu-ctl sfx <tick|select|wallpaper|shutter|chime|lock|unlock>
```

---

## Credits & License

- **[zap-next](https://github.com/Luxion-AI/zap-next)** by **Luxion-AI** *(MIT)* — Zig 0.17 `mmap` + SIMD all-in-one Arch, AUR & AppImage package manager integrated across `wibud`, `wibu-ui`, and `wibu-setup`.
- **[SekaiPop](https://github.com/Blapples/SekaiPop)** by **Blapples** *(GPL-3.0)* — original desktop shell inspiration (Dark-Enamel & halftone SekaiPlate design language).
- **[skwd-wall](https://github.com/liixini/skwd-wall)** by **liixini** *(MIT)* — animated Wayland wallpaper daemon & theme bridge.
- **[iced](https://github.com/iced-rs/iced)** & **[iced_layershell](https://github.com/waycrate/exwlshelleventloop)** — Rust GUI, Wayland layer-shell & session-lock stack.
- **[Niri](https://github.com/YaLTeR/niri)** — scrollable-tiling Wayland compositor & JSON IPC.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
