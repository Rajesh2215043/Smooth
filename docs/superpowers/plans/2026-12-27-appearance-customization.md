# Appearance Customization Implementation Plan

> **For agentic workers:** Implement task-by-task in order. Keep each step compiling and tested before moving on. Preserve defaults and the existing Rust/Win32/WinRT/DirectComposition architecture.

**Goal:** Add polished, persistent appearance controls for pill shape/density, pill motion, shadows, unified surface styles, a monochrome theme, live Settings preview and Reset, while preserving current output at defaults and keeping the release profile/performance unchanged.

**Architecture:** Extend `Look` with serialized, clamped values whose defaults reproduce 0.6.0. Reconcile the old `glass` field into one `Surface` enum (`Glass`/`Frosted`/`Solid`) with aliases for `live`/`wallpaper`/`solid`. Feed shape through the existing `views::radius` -> `Glass` five-number compositor shape pipeline, including hit masks and offscreen rendering. Feed surface/shadow parameters into `GlassStyle`, palette generation, wallpaper pre-blur and image upload. Compose a pill-specific motion profile inside `smooth_motion::Motion`; all motion remains instant when reduced motion is on. Make Settings rows call the existing live `Act::Set`/`Slide` pipeline and add Reset. No new crates, no new persistent threads, and no per-frame idle work.

**Tech Stack:** Rust 2021, existing `smooth-core`, `smooth-shapes`, `smooth-motion`, `smooth-compose`, `smooth-shell`, `smooth-platform`; Win32/WinRT/DirectComposition; TOML config; existing custom Settings UI.

---

## Constraints and defaults

- Preserve release profile exactly: `lto="fat"`, `codegen-units=1`, `opt-level="s"`, `panic="unwind"`, `strip=true`.
- Preserve existing appearance at defaults:
  - `theme = auto`, `surface = glass` (old `glass = live`).
  - `tint = 0.62`, `surface_opacity = 1.0`, `blur = 1.0`, `edge_highlight = 1.0`.
  - `shadow = true`, `shadow_strength = 1.0`, `shadow_softness = 1.0`; dark shadow factor 1.0, light 0.55; current 34 px reach / 22 px corner formula.
  - `pill_shape = capsule`, `corner_roundness = 1.0`, `pill_density = comfortable`, `pill_motion = fluid`.
- Old `config.toml` values remain accepted: `glass = "live" | "wallpaper" | "solid"`.
- Reduced Windows animation and pill animation `off` return `None`/zero timing; no timers are created for disabled features.

## Files

- `crates/core/src/config.rs`: enums/fields/defaults/aliases/clamps/tests.
- `crates/shapes/src/color.rs`: monochrome palette + color conversion, opacity, tests.
- `crates/motion/src/lib.rs`: pill motion profile composed with style/speed/reduced, tests.
- `crates/compose/src/glass.rs`, `crates/compose/src/painter.rs`: surface/shadow/style params, live blur/desaturation, monochrome bitmap upload, shadow defaults; tests where possible.
- `crates/shell/src/state.rs`, `input.rs`, `views/settings.rs`: sliders, appearance rows, reset, preview.
- `crates/shell/src/app.rs`: map config/palette/motion, wallpaper blur regeneration debounce, restyle triggers.
- `crates/shell/src/overlay.rs`, `surface.rs`, `views/mod.rs`, `views/bar.rs`, `layout.rs`, `render.rs`: centralized shape radius, pill density/motion, shadow/surface spec, masks/rendering.
- `crates/shell/src/jobs.rs`: blurred wallpaper radius from config.
- `docs/DESIGN.md`, `CHANGELOG.md`: document controls and compatibility.

---

## Task 1: Config model and backward compatibility

- Add enums in `smooth-core::config`:
  - `Surface { Glass, Frosted, Solid }`, manually deserialize aliases `live -> Glass`, `wallpaper -> Frosted`; serialize `glass|frosted|solid`.
  - `Theme::Mono` (serialized `mono`, follows system dark preference with neutral palette).
  - `PillShape { Capsule, Rounded, Squircle, Compact }`.
  - `PillDensity { Comfortable, Compact }`.
  - `PillMotion { Fluid, Spring, Quick, Minimal, Off }`.
- Replace `Look.glass: Glass` with `Look.surface: Surface` carrying `#[serde(alias = "glass")]`.
- Add `Look.surface_opacity`, `blur`, `edge_highlight`, `shadow`, `shadow_strength`, `shadow_softness`, `pill_shape`, `corner_roundness`, `pill_density`, `pill_motion` with defaults above.
- Clamp/recover finite values in `Config::repair`:
  - opacity 0.35..1.0; blur 0.25..2.0; edge highlight 0..1.5; shadow strength 0..2; softness 0.25..2.0; corner roundness 0.25..1.25.
- Tests: defaults round-trip; old `glass = live/wallpaper/solid` migration; theme `mono` and pill enums round-trip; bad/out-of-range values fall back/clamp without dropping other keys.
- Update all Rust references from `look.glass` / old `Glass` to `look.surface` / `Surface`.

## Task 2: Motion profile

- Add `PillMotion` profile enum to `smooth-motion` and a `pill` field on `Motion` (default `Fluid`).
- Add pill-specific timing methods used only for pill/pill-owned transitions:
  - `pill_panel()`, `pill_retreat()`, `pill_popover()`, `pill_pop()`; default Fluid uses existing panel/popover curves exactly.
  - Spring: lower damping (more bounce) unless Character is Calm.
  - Quick: faster frequency/timing.
  - Minimal: faster, critically damped, reduced travel is left to existing fade paths.
  - Off or reduced: `None`/zero duration.
  - Existing `Style`, `Speed`, and `Calm` semantics compose with every preset.
- Map `config::PillMotion` to `motion::PillMotion` in `App::look`.
- Wire pill bar updates (Island::Pill and panels grown from the pill) in `Overlay::refresh` to pill timing; leave other surfaces on existing motion.
- Tests: Off/reduced instant; Fluid equals existing values; Spring overshoots Fluid only in Springy; Quick/Minimal finish sooner; Calm removes Spring overshoot; speed ordering remains.

## Task 3: Surface, shadow, shape and density

- **Palette/surface opacity:** add `Palette::new_full(dark, accent, tint, opacity, mono)`; keep `Palette::new` delegating with opacity 1.0/non-mono. Apply opacity to tint alpha without changing defaults at 1.0. Apply edge highlight by scaling `pal.rim.a` in `App::look` (clamped).
- **Shadow:** add a `LookSpec`/shadow spec passed to `GlassStyle::new` containing effective shadow strength, softness, blur, monochrome. Effective strength = base dark/light factor * `shadow_strength` (0 when off). Softness scales the existing reach while preserving default reach/corner/formula at 1.0. Update `Overlay::inside`/`restyle` and render approximation; skip shadow layer alpha when off.
- **Surface reconciliation:** `Overlay::restyle` and `App::{solid, wallpaper_glass}` use `look.surface`: `Solid`/OS transparency off -> `Backdrop::Solid`; `Glass` -> live on Win11 (wallpaper fallback pre-Win11); `Frosted` -> pre-blurred wallpaper. Remove duplicate UI options.
- **Blur:** pass `look.blur` to wallpaper job (`p.blur(round(9 * blur))`) and regenerate debounced when blur/surface needs wallpaper. For live Glass, keep default at blur 1.0 unchanged; add extra Gaussian blur only above 1.0 and lower the detail saturation below 1.0. Monochrome uses saturation 0.0 for live and wallpaper backdrops.
- **Shape:** change `views::radius(st, w, h)` to accept state/config (or provide `radius_for` helper) and apply pill shape factors + corner roundness before clamping: default Capsule/1.0 yields exactly current radii (`min(h/2, 24)` islands; 18 menu; 15 carried; 11 tip; 24 widgets/weather/windows; 28 panels). Presets set relative roundness factors (Rounded 0.55, Squircle 0.78, Compact 0.32); the slider scales the active preset and affects pill and panels consistently. Update all callers: `Surface::shape`, `Overlay::mask`, `render.rs`.
- **Pill density:** `bar::pill_height` returns Comfortable 46 / Compact 40 (toast stays 62 or proportionally 56? Keep toast 62 for legibility), and pill flow/hit rect automatically follows; add compact horizontal padding reduction if needed. Layout keeps existing strip/center behavior and hit masks use the actual surface rect.
- **Tests:** palette monochrome/opacity; shadow pixel default equality/nonzero and off zero; radius default values exact and preset/slider changes; compact pill height and hit geometry compile/assert; old surface mapping.

## Task 4: Monochrome theme

- Add `Color::grayscale()` / desaturation helper and `Palette::new_full` neutral mode:
  - neutral accent derived from luminance/lightness with readable contrast on dark/light glass;
  - neutral tint/solid/rim/good/warn/bad with readable contrast;
  - keep existing non-mono output byte-for-byte by branching only when `mono`.
- `App::look`: `Theme::Mono` follows `sys.dark` and selects mono palette; also set `gfx.shared.set_monochrome(mono)`.
- `Painter`/`Shared`: add atomic-ish `Cell<bool>` monochrome flag and include it in bitmap GPU cache key `(generation, mono)`; when mono, upload grayscale premultiplied BGRA copies so app icons, album art, wallpaper thumbnails, notification icons and other bitmaps desaturate. Do not mutate source bitmap data.
- `music_color`: desaturate album-derived color when mono (or return neutral palette accent).
- `GlassStyle::style`: live/wallpaper backdrops use saturation 0.0 in mono.
- Tests: all palette colors neutralize saturation while text/on-accent contrast thresholds hold for both dark/light; grayscale conversion preserves alpha and brightness for premultiplied pixels; non-mono palette unchanged.

## Task 5: Settings Appearance UI and live preview

- Add slides to `Slide` and `slide_to`: `ShadowStrength`, `ShadowSoftness`, `SurfaceOpacity`, `BlurStrength`, `EdgeHighlight`, `CornerRoundness`. Update `Config` through existing `self.set` so every drag previews immediately and persists debounced.
- Rework `Page::Look`:
  - **Theme:** Dark / Light / Like Windows / Monochrome.
  - **Surface:** Glass / Frosted / Solid (help text explains Glass live blur, Frosted wallpaper once lower cost, Solid opaque), Tint, Surface opacity, Blur strength (hidden or disabled for Solid), Edge highlight.
  - **Pill:** Shape (Capsule/Rounded/Squircle/Compact), Corner roundness slider, Density (Comfortable/Compact), Animation (Fluid/Spring/Quick/Minimal/Off). Explain animation composes with Character/Speed and obeys Windows reduced motion.
  - **Shadow:** toggle, Strength slider, Softness slider (sliders only when on).
  - **Motion:** existing Character/Speed, marquee, album colour; reduced-motion note.
  - **Reset appearance** button resets `c.look = Look::default()`.
  - Add concise help labels/notes, including that changes preview live and defaults preserve the classic look. New English strings are valid i18n keys with fallback.
- Ensure `App::set` restyles on all `look` changes, calls `wallpaper()` when surface or blur changes (debounced for blur slider), and updates `look()/motion/palette` immediately. Appearance pages repaint live. No per-frame timers left behind after preview settles.
- Tests: slider-to-config mappings in ranges; reset restores defaults including surface/shape/motion/shadow/mono; new value changes trigger restyle/wallpaper conditions; config save/load round-trip.

## Task 6: Docs, formatting, verification and performance report

- Update `docs/DESIGN.md` (appearance/shape/surface/monochrome/motion section, old config compatibility) and `CHANGELOG.md` (new user-facing bullets under an unreleased/next section).
- Run `cargo fmt --all -- --check` (or `cargo fmt` only on touched files if needed), `cargo test --workspace`.
- Build `cargo build --release`; verify release profile unchanged and record binary size.
- Measure/report startup, idle CPU and private memory where safely possible against README baseline (~4.2 MB, 120–150 ms, 25–37 MB private, 0.4–0.9% of one core idle). Do not run the desktop shell in a way that replaces the user's taskbar without consent; if a process measurement is unsafe, report binary size and exact verification limitations.
- Review `git diff` for accidental changes and confirm no new dependencies/background threads or release-profile drift.

---

## Execution order

1. Task 1 config + tests.
2. Task 2 motion + tests.
3. Task 3/4 core rendering transformations + tests.
4. Task 5 UI/actions + tests.
5. Task 6 docs + full verification.

Keep commits small and logical. After each task, run the narrowest relevant tests before proceeding.
