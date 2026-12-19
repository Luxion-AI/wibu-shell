# Wibu-Shell

Personal **Rust + Iced (`iced_layershell`)** Wayland desktop shell, hardware daemon, and dotfiles manager for **Niri** (`Luxion-AI/wibu-shell`) — designed for low RAM usage and **0% idle GPU overhead**.

Built using a pragmatic **Hybrid → Standalone** migration path:
- **Phase 1 (Hybrid Core):** `wibud` + `wibu-ctl` replace repeated Python/Bash subprocesses and heavy Electron tray daemons (`tccd`, `PowerProfiles`, `NIRI_SOCKET` EventStream, `sysfs` backlight/battery, Matugen theme sync) while staying compatible with SekaiPop QML.
- **Phase 2 (Modular Iced UI):** `wibu-ui` renders crisp `tiny-skia` + `cosmic-text` Wayland layer-shell surfaces (`OSD`, `2.5D ROG Control Hub`) on-demand with zero background GPU/FBO drain when closed.
- **Phase 3 (Dotfiles Sync, Installer & Arch Packaging):** `wibu-setup` syncs `dotfiles/` (`niri`, `alacritty`, `btop`, `yazi`, `skwd-wall-v2`, `wibu-shell`), captures local changes back to the repo, and updates directly from `https://github.com/Luxion-AI/wibu-shell`.

## Crates & Directories

| Path / Binary | Role |
| :--- | :--- |
| `wibu-proto` | Shared Unix-socket JSON-RPC protocol (`$XDG_RUNTIME_DIR/wibu-shell.sock`) |
| `wibud` | Async core daemon: persistent `$NIRI_SOCKET` EventStream, System D-Bus (`com.tuxedocomputers.tccd`, `PowerProfiles`, `login1`), `sysfs`, Matugen theme sync |
| `wibu-ctl` | Sub-millisecond synchronous CLI client for keybinds and hybrid QML integration |
| `wibu-ui` | Native Wayland UI via `iced` + `iced_layershell` (`tiny-skia` damage-tracked renderer) |
| `wibu-setup` | Installer, diagnostics (`doctor`), dotfile sync (`sync`), reverse capture (`capture`), and self-updater (`update`) |
| `dotfiles/` | Versioned desktop dotfiles (`niri`, `alacritty`, `btop`, `yazi`, `skwd-wall-v2`, `wibu-shell`) using `{{HOME}}` templating |

## Quick Start & Self-Update Workflow

One-line installer (clones `~/Projects/wibu-shell`, builds release binaries, installs to `~/.local/bin`, enables `wibud.service`):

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
wibu-setup update --sync         # git pull, rebuild release binaries, restart wibud & sync
```

Launch the Iced 2.5D Hub or OSD:

```sh
wibu-ui
wibu-ui osd "Volume" 75
```

Or package natively on Arch / CachyOS:

```sh
cd packaging/arch && makepkg -si
```

## Credits & Inspirations

Wibu-Shell owes its visual direction, workflow ideas, and wallpaper/theming integration to these awesome projects:

- **[SekaiPop](https://github.com/Blapples/SekaiPop)** by **Blapples** *(GPL-3.0)* — the original desktop shell UI/UX inspiration (ROG Phone launcher/control center aesthetic, Pterodactyl MC Tablet concept, OSD, and Material You / Matugen workflow).
- **[skwd-wall](https://github.com/liixini/skwd-wall)** by **liixini** *(MIT)* — animated Wayland wallpaper selector & daemon driving Matugen `externalMatugenCommand` palette updates.
- **[iced](https://github.com/iced-rs/iced)** & **[iced_layershell](https://github.com/waycrate/exwlshelleventloop)** — Rust GUI & Wayland layer-shell integration.
- **[Niri](https://github.com/YaLTeR/niri)** — scrollable-tiling Wayland compositor & clean JSON IPC.

## License

GPL-3.0-or-later
