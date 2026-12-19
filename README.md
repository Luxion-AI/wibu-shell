# Wibu-Shell

Lightweight **Rust + Iced (`iced_layershell`)** Wayland desktop shell, hardware daemon, and Niri IPC integrator — designed for low RAM usage and **0% idle GPU overhead**.

Built using a pragmatic **Hybrid → Standalone** migration path:
- **Phase 1 (Hybrid Core):** `wibud` + `wibu-ctl` replace repeated Python/Bash subprocesses and heavy Electron tray daemons (`tccd`, `PowerProfiles`, `NIRI_SOCKET` EventStream, `sysfs` backlight/battery, Matugen theme sync) while staying compatible with SekaiPop QML.
- **Phase 2 (Modular Iced UI):** `wibu-ui` renders crisp `tiny-skia` + `cosmic-text` Wayland layer-shell surfaces (`OSD`, `2.5D ROG Control Hub`) on-demand with zero background GPU/FBO drain when closed.
- **Phase 3 (Installer & Packaging):** `wibu-setup`, `install.sh`, `systemd --user` service, and Arch/CachyOS `PKGBUILD`.

## Crates

| Crate / Binary | Role |
| :--- | :--- |
| `wibu-proto` | Shared Unix-socket JSON-RPC protocol (`$XDG_RUNTIME_DIR/wibu-shell.sock`) |
| `wibud` | Async core daemon: persistent `$NIRI_SOCKET` EventStream, System D-Bus (`com.tuxedocomputers.tccd`, `PowerProfiles`, `login1`), `sysfs`, Matugen theme sync |
| `wibu-ctl` | Sub-millisecond synchronous CLI client for keybinds and hybrid QML integration |
| `wibu-ui` | Native Wayland UI via `iced` + `iced_layershell` (`tiny-skia` damage-tracked renderer) |
| `wibu-setup` | Diagnostic & safe Niri `autostart.kdl` installer (`niri validate` guarded rollback) |

## Quick Start

```sh
./install.sh
systemctl --user daemon-reload && systemctl --user enable --now wibud.service
wibu-setup doctor
wibu-setup install --dry-run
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
