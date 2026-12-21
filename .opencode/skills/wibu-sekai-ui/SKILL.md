---
name: wibu-sekai-ui
description: Wibu-Shell's SekaiPop Dark Enamel UI/UX design system for Iced 0.14 and tiny-skia surfaces (bar, popups, toasts, Control Hub, 2.5D phone launcher, settings, wallpaper studio, lockscreen). Use whenever designing, polishing, critiquing, or fixing any visual surface in wibu-shell.
---

# Wibu-Shell SekaiPop UI/UX Skill

Design like a **tactile Japanese arcade sticker deck**, NOT generic web SaaS or blurry neon glass.

## 1. Visual Identity ("SekaiPop Dark Enamel")
- **Card anatomy (always 3 layers):** outer dark ink outline (`c.line`) → crisp white inner ring (`c.ring_white`) → wallpaper-tinted dark enamel fill (`c.surface`), grounded by a **hard-offset drop shadow** (`blur_radius: 0.0`, `c.line_shadow`).
- **Hero plates:** vertical pastel/mint gradient (`sekai_plate` / `draw_sekai_plate`) with hexagonal halftone `DotField` and slanted glossy bands. Dark ink (`c.on_accent` / `c.number_fill`) sits on bright plates — check contrast!
- **Sticker accents:** double-ring tokens, slanted parallelogram gauges (`sekai_slanted_gauge` / `draw_slanted_gauge`), tilted date stamps, diamond dividers (`sekai_diamond`), keycaps (`sekai_keycap`), perforated ticket stubs & corner stamps (toasts).
- **NO AI slop:** zero blurry neon outer glows, zero purple-to-cyan generic SaaS gradients, zero gratuitous uppercase tracking everywhere, zero sharp 0px corners on floating overlays.

## 2. Theme Parity (Mandatory)
Every new color MUST derive from `SekaiPalette` / `SkiaSekai` / `LockPalette`:
- **`dark`** — default wallpaper-tinted dark enamel.
- **`darker`** — deeper AMOLED-leaning enamel.
- **`light`** — bright enamel surface with dark ink; never leave white-on-white text.
- **`mono`** — strict grayscale; guard any decorative accent (`pink`, `yellow`, `coral`, `cyan`) behind `SekaiPalette` (which desaturates them automatically when `theme_preset == "mono"`).

## 3. Anti-Clipping & Typography Checklist
Before finishing any UI edit, verify mentally against real pixel widths:
1. **Single-line labels inside fixed-width pills/buttons:** check `label.chars().count() * font_size * 0.62 + horiz_padding <= width` (e.g., `"MIC 100%"` in `draw_pill` needs ≥ `96px` at `12.4–13px`, NOT `82px` at `14.2px`!).
2. **Hero headers:** keep `sticker_text` width small enough that right-aligned pills (e.g. `2026` year badge) never touch the curved corner radius.
3. **Long dynamic strings** (track titles, Wi-Fi SSIDs, clipboard lines, window titles): truncate by char count, strip ugly raw prefixes (like `chrome-*`/`brave-*`), set `Wrapping::None`, and `.clip(true)`.
4. **Surface viewport edges:** popups anchored near bottom/right edges (like Control Hub) need explicit `Padding` (`right: 16`, `bottom: 14`) so hard-offset shadows never get sliced off by the layer-shell edge.
5. **Copy consistency:** stick to crisp, consistent English labels across tabs/buttons/footers (no awkward truncations like `Tes` for `Test`, `Transp` for `Glass`, or `DND: Open` for `DND Off`).

## 4. tiny-skia Canvas Rules (`hub_screen.rs`, `phone_screen.rs`, `power_screen.rs`)
- **Hitbox Sync Rule (CRITICAL):** whenever you move or resize ANY drawn pill, gauge, or card, update **both** `hit_test(...)` and `drag_target` math in the same edit!
- **Active vs Inactive state:** use `c.on_accent_text` on filled accent pills and `c.ink_text` on dark enamel pills.
- **No hover jitter:** never shift layout dimensions on hover; animate lift via shadow offset, rim width, or `translate` only.

## 5. UX Polish Patterns
- **State clarity:** show explicit `loading`, `empty`, `disabled` (dimmed + `on_press_maybe`), and `saved/active` (`APPLY` instead of re-download).
- **Keyboard discoverability:** compact footer hint with exact shortcuts (`Tab / 1–4 switch tab · Esc / click outside`).
- **Tactile motion:** fast attack / smooth settle; use `Spring1D` for velocity-preserving transitions so rapid toggles/reversals never pop.
- **Self-critique before finishing:** check alignment, visual weight of the primary action, contrast of secondary labels, redundant rows (e.g. drop an all-next-month 6th calendar row), and whether telemetry matches the Top Bar.
