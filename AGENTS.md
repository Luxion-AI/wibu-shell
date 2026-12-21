# Wibu-Shell — Agent Engineering Contract

Keep edits minimal, compile-clean under `-D warnings`, and visually faithful to **SekaiPop Dark Enamel**. Load skill `wibu-sekai-ui` whenever creating or editing UI surfaces.

## Repo Layout
- `crates/ui` (`wibu-ui`) — Iced 0.14 + `iced_layershell` + `tiny-skia` Wayland shell (bar, popups, launcher, Control Hub, notifications, settings, clipboard, wallpaper studio, EQ pad, pocket phone, desktop widgets).
- `crates/daemon` (`wibud`) — D-Bus/Niri/PipeWire/EasyEffects/hardware/lyrics/wallhaven daemon.
- `crates/lock` (`wibu-lock`) — PAM + fingerprint lockscreen (`ext-session-lock`).
- `crates/proto` (`wibu-proto`) — shared IPC types (`ThemePalette`, snapshots, messages).
- `crates/ctl` (`wibu-ctl`) — CLI controller (`wibu-ctl ui ...`, `wibu-ctl notify ...`, `wibu-ctl close`).
- `crates/setup` (`wibu-setup`) — installer/configurator.

## Worker Rules (Critical for Speed & Reliability)
1. **Do NOT run `cargo` when launched as a parallel worker** — the lead agent runs `cargo clippy` / `cargo test` / release builds once all edits land. Use `rustfmt --edition 2024 --check <edited-files>` if verifying syntax/style.
2. **Zero `unwrap()`, `expect()`, `panic!()`, or `unreachable!()`** in production paths. Prefer `.ok()`, `.unwrap_or(...)`, `.get(...)`, `let Some(...) else { return ...; }`.
3. **Zero clippy warnings** (`-D warnings`). Watch for `needless_character_iteration` (use `s.is_ascii()`), `unused_assignments`, and `dead_code`.
4. **Never hardcode colors** bypassing `SekaiPalette` / `SkiaSekai` / `LockPalette` — every surface must degrade cleanly in `dark`, `darker`, `light`, and `mono` presets.
5. **Preserve public APIs, message variants, and animation timings** unless the task explicitly asks to change them.
6. **Never commit or print secrets**, passwords, or API keys.

## Iced 0.14 Cheat Sheet (Do NOT waste time grepping `~/.cargo/registry/`)
- **Disable button:** Iced 0.14 has **no `.disabled(bool)`**. Use `.on_press_maybe((!disabled).then_some(msg))` and dim styling manually.
- **Container alignment:** `.align_x(...)` / `.align_y(...)` take `Alignment` / `alignment::Horizontal` / `alignment::Vertical` — **never floats**. For pixel offsets use `.padding(Padding { top, right, bottom, left })` or `float(...).translate(...)`.
- **Shadows on `stack![]`:** `Stack` has **no `.shadow(...)`**. Wrap in `container(stack![...]).style(move |_| container::Style { border: Border { radius: r.into(), ..Default::default() }, shadow, ..Default::default() })`.
- **Canvas `Stroke`:** struct-style in `iced_widget 0.14` — `Stroke { style: canvas::Style::Solid(color), width, ..Default::default() }` or `Stroke::default().with_color(color).with_width(w)`. There is **no `Stroke::new(...)`**.
- **Single-line text:** add `.wrapping(text::Wrapping::None)` + truncate with helper before rendering; clip parent with `.clip(true)` when needed.
- **Hidden scrollbar:** `scrollable(content).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))`.
- **UTF-8 safe string slicing:** never byte-slice `&s[..n]` on arbitrary text; always slice by `.chars().take(n)` or use existing `trim_chars`/`truncate_chars`.
- **Image reading:** `image::ImageReader` (not deprecated `image::io::Reader`), `tiny_skia` color fields are `.red()/.green()/.blue()`, Iced `Color` fields are `.r/.g/.b/.a` in `0.0..=1.0`.
- **Animation primitives (`crates/ui/src/anim.rs`):** `PopupAnim`, `ScrimAnim`, and `Spring1D` (velocity-preserving damped harmonic oscillator).

## Core Shared Primitives (`crates/ui/src/sekai.rs`)
- Palette & color: `SekaiPalette::from_theme(p)`, `mix_col`, `v_grad`, `h_grad`, `ms_icon`.
- Iced widgets: `sekai_card`, `sekai_plate`, `sticker_text`, `sekai_pill_btn`, `sekai_chip_pill`, `sekai_keycap`, `sekai_progress_hairline`, `sekai_ws_token`, `sekai_glossy_tile`, `sekai_segment_switch`, `sekai_slanted_gauge`, `sekai_diamond_slider`, `sekai_diamond`, `sekai_tilted_stamp`, `sekai_compass`, `sekai_uv_dots`, `sekai_month_diamonds`, `sekai_toast_bg`.
- `tiny-skia` (`hub_screen.rs`, `phone_screen.rs`, `power_screen.rs`): `skia::mix`, `skia::to_text`, `fill_vgrad_rounded_rect`, `draw_sekai_bg`, `draw_sekai_plate`, `draw_sekai_card`, `draw_sekai_pill`, `draw_diamond`, `draw_slanted_gauge`, `draw_sticker_text`.

## Build & Visual QA (Lead Agent)
- Validate: `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- Install atomically: `cargo build --release -p wibu-ui -p wibu-lock && install -Dm755 target/release/wibu-ui ~/.local/bin/.wibu-ui.new && mv ~/.local/bin/.wibu-ui.new ~/.local/bin/wibu-ui && systemctl --user restart wibu-ui.service`
- Screenshot live surfaces with `grim` and inspect visually before declaring UI done.
