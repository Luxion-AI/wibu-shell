# Wibu-Shell

100% standalone **Rust + Iced (`iced_layershell` / `iced_sessionlock`)** Wayland desktop shell, hardware daemon, lockscreen, and dotfiles manager for **Niri** (`Luxion-AI/wibu-shell`) — styled with an adaptive **SekaiPop Dark-Enamel** wallpaper-driven design system and engineered for low RAM usage and **0% idle GPU overhead** (auto-preferring Intel iGPU on NVIDIA Optimus laptops).

## Highlights

- **Single Persistent Wayland Shell (`wibu-ui`):** Dynamic `wlr-layer-shell` Wayland daemon (only 2 persistent idle surfaces / 8 Vulkan `dmabuf`s, locked native **144 Hz VSync**, 0 NVIDIA maps) — Top Bar + 7 animated popups, 2.5D ROG Phone 9 Omni-Launcher, **WibuPhone OS 2.5 Virtual Smartphone (`Mod+M`)**, 4-tab 2.5D Armoury Control Hub, 2.5D Power Deck, Floating Dock, Clipboard & Scratchpad Studio (`Mod+V`), Native Wallpaper & Matugen Theme Studio, Wibu Settings Studio, Click-Through Mini Telemetry HUD, Notification Toast & History Center, Polkit Auth Agent, Native Screenshot Picker + OCR + Preview, MC Pterodactyl Tablet, and Animated OSD.
- **WibuPhone OS 2.5 (`Mod+M` / `wibu-ctl ui pocket`):** Playful right-tilted (`yaw -33°`, bottom-left) 2.5D ROG Phone 9 virtual smartphone running a complete simulated OS inside the 3D screen — Lock Screen + Fingerprint wake, Dynamic Island, pull-down Quick Shade (6 toggles + virtual brightness + Flashlight halo), Multitasking Recents Switcher, detailed Phone Settings (6 wallpapers, Dark/Light mode, carrier, 3D pose/position, Storage, Battery, 5-tap Developer Mode Easter Egg), plus 10 interactive simulated apps (`WibuChat` NPC messenger, `Telepon` Dialer + USSD + Fake Call, `SekaiGram`, `WibuGacha` 1×/10× + pity, playable `Neon Snake`, `Kamera`, `WibuStore`, `Kalkulator`, and persistent `Catatan`).
- **2.5D Omni-Search Launcher:** Instant live calculator, unit & currency converter, `#HEX` color swatch preview, Smart Jump-to-Window (`w:`), clipboard search (`c:`), quick commands (`>`), kaomoji picker (`:`), web shortcuts (`yt:`, `g:`, `aw:`, `gh:`), and on-demand translator (`tr:`, `tr-en:`, `tr-ja:`).
- **Clipboard & Scratchpad Studio (`Mod+V`):** `wibud`-supervised Wayland text & image clipboard manager with cached image thumbnails, persistent text & PNG pins, smart type tags (`URL`/`CODE`/`COLOR`/`IMAGE`), instant Copy + Auto-Paste (`wtype`), and a persistent Quick Scratchpad.
- **Audiophile Now Playing, Pro-Q 3 RTA FFT & Auto-EQ:** Built-in interactive 10-band Catmull-Rom EQ graph with zero-idle PipeWire 2048-pt sliding-ring FFT spectrum wave + peak hold, event-driven **Auto-EQ per Output Device** (auto-switches EasyEffects preset on IEM/Bluetooth/Speaker change), preamp slider, 6 quick audiophile curves (`Flat`, `Harman`, `V-Shape`, `Vocal`, `Bass+`, `Anime`), searchable preset library, live bypass toggle, seekable diamond timeline, and multi-player MPRIS switcher — non-destructively preserving active Convolver/Limiter plugins.
- **Smart Cinema/Anime Mode, Game Mode & Click-Through HUD:** Auto-detects fullscreen media/browsers (enables Caffeine + DND and restores cleanly on exit) and games (switches TUXEDO `performance` + `boost` fan + DND + transparent click-through telemetry HUD pill, restoring cleanly on exit), plus a 20s Smart System Alerts watchdog (low battery, Charge Guard target, sustained CPU thermal, newly connected BT battery %).
- **Native Wallpaper & Matugen Theme Studio + Live Settings Studio:** Built-in wallpaper gallery (`skwd-helm` + `~/Pictures/Wallpapers` with cached PNG thumbnails), 7 Matugen schemes, 4 contrast levels, live 6-swatch palette preview, Wallpaper-Synced RGB Keyboard toggle, and a 4-tab visual `config.toml` editor (`wibu-ctl ui settings`) with hot-reload and 1-click `wibu-setup capture`.
- **Compact 4-Tab Control Hub (`Quick · Audio · Net · Power`):**
  - `Quick`: Power profile (`Saver` / `Balanced` / `Boost`), TUXEDO Fan mode, Volume/Mic/Brightness/KBD sliders, RGB backlight presets, Night Light (`wlsunset`), Caffeine (`systemd-inhibit`), Airplane Mode, DND, Screenshot & Screen Recorder (`wf-recorder`).
  - `Audio`: Default output/input switcher, live per-app PipeWire volume mixer, and EasyEffects bypass/preset quick controls.
  - `Net`: Interactive **Wi-Fi network picker** (live scan, saved badges, inline WPA password input, disconnect/forget) and **Bluetooth scanner & picker** (12s live discovery, one-tap pair + trust + connect, disconnect/unpair).
  - `Power`: Live TUXEDO / sysfs telemetry (CPU/GPU temps, fan RPM, charge rate), Charge Guard thresholds, and Fn-Lock.
- **Top Bar QoL:** Live pulsing `● REC MM:SS` indicator (click to stop), Caffeine, Night Light, Cinema & Game Mode badges, Urgent Workspace coral glow, right-click workspace pill → Workspace Window Manager popup (focus/close windows), left-click Wallpaper icon → native Theme Studio, right-click Hub icon → Settings Studio, unread notification counter, scroll-wheel shortcuts (Media/Status → Volume, Workspaces → Prev/Next, Battery → Brightness), middle-click Play/Pause & Mute, right-click Status → Hub `Net` tab.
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
wibu-ctl ui launcher             # 2.5D ROG Phone 9 Omni-Search Launcher
wibu-ctl ui pocket               # WibuPhone OS 2.5 Virtual Smartphone (Mod+M)
wibu-ctl ui panel                # 4-tab 2.5D Armoury Control Hub
wibu-ctl ui clipboard            # Clipboard & Scratchpad Studio (Mod+V)
wibu-ctl ui wallpapers           # Native Wallpaper & Matugen Theme Studio
wibu-ctl ui settings             # Live Dark-Enamel Settings Studio
wibu-ctl ui powermenu            # 2.5D Power Deck
wibu-ctl ui screenshot           # Frozen-screen picker + OCR + Preview
wibu-ctl ui mc                   # Pterodactyl MC Tablet
wibu-ctl mode status             # Smart Cinema/Game Mode & HUD status
wibu-ctl mode game on            # Toggle Game Mode + Click-Through HUD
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
