# Wibu-Shell

100% standalone **Rust + Iced (`iced_layershell` / `iced_sessionlock`)** Wayland desktop shell, hardware daemon, lockscreen, and dotfiles manager for **Niri** (`Luxion-AI/wibu-shell`) — styled with an adaptive **SekaiPop Dark-Enamel** wallpaper-driven design system and engineered for low RAM usage and **0% idle GPU overhead** (auto-preferring Intel iGPU on NVIDIA Optimus laptops).

## Highlights

- **Single Persistent Wayland Shell (`wibu-ui`):** 11 native `wlr-layer-shell` surfaces driven by one lightweight Rust daemon — Top Bar + 6 animated popups, 2.5D ROG Phone 9 App Launcher, 4-tab 2.5D Armoury Control Hub, 2.5D Power Deck, Floating Dock, Notification Toast & History Center, Polkit Auth Agent, Native Screenshot Picker + OCR + Preview, MC Pterodactyl Tablet, and Animated OSD.
- **Smooth Animations & Universal Click-Outside:** Cubic/back-out open/close transitions and instant popup switching with minimal subtle dark backdrop dim (`Layer::Overlay` click-outside auto-close works even over fullscreen apps and videos).
- **Audiophile Now Playing & EasyEffects 8.3.3 Studio:** Built-in interactive 10-band Catmull-Rom EQ graph, preamp slider, 6 quick audiophile curves (`Flat`, `Harman`, `V-Shape`, `Vocal`, `Bass+`, `Anime`), searchable preset library, live bypass toggle, seekable diamond timeline, and multi-player MPRIS switcher — non-destructively preserving active Convolver/Limiter plugins.
- **Compact 4-Tab Control Hub (`Quick · Audio · Net · Power`):**
  - `Quick`: Power profile (`Saver` / `Balanced` / `Boost`), TUXEDO Fan mode, Volume/Mic/Brightness/KBD sliders, RGB backlight presets, Night Light (`wlsunset`), Caffeine (`systemd-inhibit`), Airplane Mode, DND, Screenshot & Screen Recorder (`wf-recorder`).
  - `Audio`: Default output/input switcher, live per-app PipeWire volume mixer, and EasyEffects bypass/preset quick controls.
  - `Net`: Interactive **Wi-Fi network picker** (live scan, saved badges, inline WPA password input, disconnect/forget) and **Bluetooth scanner & picker** (12s live discovery, one-tap pair + trust + connect, disconnect/unpair).
  - `Power`: Live TUXEDO / sysfs telemetry (CPU/GPU temps, fan RPM, charge rate), Charge Guard thresholds, and Fn-Lock.
- **Top Bar QoL:** Live pulsing `● REC MM:SS` indicator (click to stop), Caffeine & Night Light badges, unread notification counter, scroll-wheel shortcuts (Media/Status → Volume, Workspaces → Prev/Next, Battery → Brightness), middle-click Play/Pause & Mute, right-click Status → Hub `Net` tab.
- **Native Lockscreen (`wibu-lock`):** Wayland `ext-session-lock-v1` PAM lockscreen in matching Dark-Enamel SekaiPop style (halftone user plate, StickerText clock, dark password deck, media toggle, two-step power controls).

## Crates & Directories

| Path / Binary | Role |
| :--- | :--- |
| `wibu-proto` | Shared Unix-socket JSON-RPC protocol (`$XDG_RUNTIME_DIR/wibu-shell.sock`) |
| `wibud` | Async core daemon: `$NIRI_SOCKET` EventStream, `org.freedesktop.Notifications`, Polkit AuthenticationAgent, System D-Bus (`tccd`, `PowerProfiles`, `login1`), EasyEffects 8.3.3 & PipeWire mixer, `nmcli`/`bluetoothctl`, Matugen theme sync |
| `wibu-ctl` | Sub-millisecond synchronous CLI client for Niri keybinds and IPC (`sys`, `audio`, `net`, `ui`, `osd`, `theme`, `notify`) |
| `wibu-ui` | Standalone persistent Wayland UI (`iced` + `iced_layershell` + `tiny-skia` + `cosmic-text`) |
| `wibu-lock` | Standalone Wayland `ext-session-lock-v1` PAM lockscreen (`iced_sessionlock`) |
| `wibu-setup` | Installer, diagnostics (`doctor`), dotfile sync (`sync`), reverse capture (`capture`), and self-updater (`update`) |
| `dotfiles/` | Versioned desktop dotfiles (`niri`, `alacritty`, `btop`, `yazi`, `skwd-wall-v2`, `wibu-shell`) using `{{HOME}}` templating |

## Quick Start & Self-Update Workflow

One-line installer (clones `~/Projects/wibu-shell`, builds all release binaries, installs to `~/.local/bin`, enables `wibud.service` & `wibu-ui.service`):

```sh
curl -fsSL https://raw.githubusercontent.com/Luxion-AI/wibu-shell/main/install.sh | bash
```

Or install from a local clone:

```sh
git clone https://github.com/Luxion-AI/wibu-shell ~/Projects/wibu-shell
cd ~/Projects/wibu-shell && ./install.sh
```

Manage configs directly from your repo:

```sh
wibu-setup doctor                # verify binaries, sockets, and repo
wibu-setup sync --dry-run        # preview dotfiles changes before applying
wibu-setup sync                  # deploy dotfiles + niri validate + reload
wibu-setup capture               # pull edits from ~/.config into dotfiles/
wibu-setup update --sync         # git pull, rebuild release binaries, restart services & sync
```

Control surfaces & hardware from keybinds or terminal:

```sh
wibu-ctl ui launcher             # 2.5D ROG Phone 9 App Launcher
wibu-ctl ui panel                # 4-tab 2.5D Armoury Control Hub
wibu-ctl ui powermenu            # 2.5D Power Deck
wibu-ctl ui screenshot           # Frozen-screen picker + OCR + Preview
wibu-ctl ui mc                   # Pterodactyl MC Tablet
wibu-ctl audio status            # PipeWire sinks/sources/streams + EasyEffects EQ
wibu-ctl sys status              # Wi-Fi, Bluetooth, Night Light & Caffeine status
wibu-lock                        # Lock session (ext-session-lock-v1)
```

Or package natively on Arch / CachyOS:

```sh
cd packaging/arch && makepkg -si
```

## Credits & Inspirations

Wibu-Shell owes its visual direction, workflow ideas, and wallpaper/theming integration to these awesome projects:

- **[SekaiPop](https://github.com/Blapples/SekaiPop)** by **Blapples** *(GPL-3.0)* — the original desktop shell UI/UX inspiration (Dark-Enamel & halftone SekaiPlate visual language, ROG Phone launcher/control center aesthetic, Pterodactyl MC Tablet concept, OSD, and Material You / Matugen workflow).
- **[skwd-wall](https://github.com/liixini/skwd-wall)** by **liixini** *(MIT)* — animated Wayland wallpaper selector & daemon driving Matugen `externalMatugenCommand` palette updates.
- **[iced](https://github.com/iced-rs/iced)** & **[iced_layershell](https://github.com/waycrate/exwlshelleventloop)** — Rust GUI, Wayland layer-shell, and session-lock integration.
- **[Niri](https://github.com/YaLTeR/niri)** — scrollable-tiling Wayland compositor & clean JSON IPC.

## License

GPL-3.0-or-later
