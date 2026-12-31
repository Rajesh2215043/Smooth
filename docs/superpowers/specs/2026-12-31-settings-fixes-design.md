# Settings fixes, Start folders, world-clock toggle, Quick layouts — design

Date: 2026-12-31. Owner decisions: Start groups are **Start-only** (separate from bar
`app_groups`); dead features are **removed**, not wired; world clock gets a toggle in the
Date & time panel; Quick Settings gains 2–4 new layouts.

## Root causes found (where each reported setting breaks)

1. **Unified Dock dead** — `Bar.unified_dock` (`crates/core/src/config.rs`) is toggled in
   Settings (`views/settings.rs`) but read nowhere in layout/overlay/drawing.
2. **Hover style** — Wave and Magnetic share one identical branch (`input.rs`:
   `Wave | Magnetic => magnify(...)`), so they are indistinguishable. Icon magnification
   additionally requires the separate *Magnify icons* toggle (lens attached only then,
   `surface.rs`), so Wave silently equals Lift when that toggle is off. Lift excludes the
   Apps island (`overlay.rs::lift`).
3. **Floating panels partial** — only panels with an owner (Pill panels, Start, Clock,
   Quick) respect it (`overlay.rs::panel_owner`/`grows_from`). Widget panels, window
   previews, app folders and Weather ignore the toggle.
4. **Motion Speed/Character subtle** — they reach `Motion` via `App::look()`, but Calm only
   forces ζ=1 (panel spring 0.78→1.0) and nothing animates in response to the change, so it
   reads as dead. Speed range is 0.72×–1.4×.
5. **Start has no drag/groups** — tiles (`views/start.rs::tile`) carry no `drag` key and
   there is no drop handling for the Start panel. The bar already has both for its Apps
   island (`input.rs::drag_app`, `Bar::app_groups`); Start does not reuse it (owner choice:
   separate Start groups).

## Dead features to remove (field + Settings row + defaults/tests)

- `AutoProfiles.focus_dnd` (+ Settings toggle "Focus mode" under Notifications/Profiles)
- `AutoProfiles.multi_monitor_bar` (field only)
- `Look.glass_gradient` (field + ThemePreset::Mica assignment)
- `Look.island_opacity` (field only)
- `Bar.tray_groups` (field only)
- `Look.glass_grain` (field + `Slide::GlassGrain` handler; no Settings row, never drawn)

`liquid_glass` stays: it is read by `liquid_active()` (surface pick is its UI).
Old config files containing removed keys still load (serde ignores unknown fields;
`#[serde(default)]` on the structs).

## Fixes

### Unified Dock
When `bar.unified_dock` is on: islands are placed with gap 0 at equal height
(`pill_height`) and one shared backing glass spans the union rect; each island's own glass
background is suppressed (content/sprites/pages unchanged). Off = today's separate islands.
Vertical edges: same rule along the column. Implemented in `layout::place_row` (gap/height)
+ `overlay::refresh` (one backing surface behind the row, island glass made transparent
while unified). Panel-grown islands keep their own glass (they are the panel).

### Hover styles (distinct, single source of truth in `input.rs` + `surface.rs`)
- **Flat**: page hover highlight only (today's behaviour).
- **Lift**: island lift (now including Apps) only; no icon grow.
- **Wave**: island lift + icon lens grow (today's Wave).
- **Magnetic**: island lift + stronger/wider lens grow, lens centre lagging slightly
  toward the pointer (attach parameters from `surface.rs` by style).
Hover-style icon grow no longer depends on the separate *Magnify icons* toggle for the
Wave/Magnetic styles (lens attach condition becomes `magnify || style is Wave/Magnetic`);
the toggle still controls grow when style is Lift/Flat=false paths as today. Keep
`cfg.bar.magnify` semantics documented in the Settings subtitle.

### Floating panels
Extend ownership: every bar panel floats when on and grows from its island when off.
`panel_owner` gains: `Widget(i) → i`, `Weather → Status`, `Windows/AppGroup/Folders → Apps`.
`grows_from` already returns the owner; with the extended owner, floating-off grows these
panels from their islands (today they always pop). Tests in `overlay.rs` updated/extended.

### Motion
- Speed factors widened: Relaxed 0.6, Normal 1.0, Snappy 1.6 (`crates/motion`).
- Calm: additionally disables bounce spring overshoot sources already gated
  (`hop`/`flight` zero) and scales panel omega ×0.85 so Calm is feelably slower, not just
  less bouncy. Springy unchanged at Normal.
- Preview: changing Character/Speed in Settings triggers one visible pulse animation of
  the bar (step-aside/reveal or pill popover pulse) so the change is immediately visible.
  Implemented via existing `Tick`/touch bloom (`overlay::touched`) on the settings screen.
- Existing motion tests updated for new factors; `pill_presets_compose...` relationships
  (snappy faster than relaxed etc.) preserved.

## Start: drag reorder + Start-only folders

Config (`crates/core/src/config.rs`):
- `Bar.start_groups: Vec<StartGroup { id, name, apps }>` with helpers mirroring
  `app_group*` (create/add/remove/rename/delete, group-for lookup).
- `Bar.start_pins` entries may be app ids or `"group:<id>"` tokens (same convention as
  bar pins). `views::start::pinned()` unchanged (returns tokens; tile renderer resolves).
- Resolution: an app that is in a start group is not also shown as its own tile
  (group token replaces its member tiles), mirroring bar behaviour.

UI (`views/start.rs`):
- Pinned grid renders folder tiles (`group:<id>`) as a folder glyph with up to 4 mini
  icons; click opens `What::StartGroup(id)` panel.
- `What::StartGroup` panel (in `start.rs` or widgets): grid of member apps (Launch),
  rename field (`Field::StartGroupName`), remove-app buttons, ungroup button.
  Acts: `StartGroupAdd`/`StartGroupRemove`/`DeleteStartGroup` handled in `acts.rs`
  (reuse patterns of `GroupApps`/`RemoveFromGroup` for bar groups).
- Right-click app in Start (`Menu::StartApp`): add "New folder" and "Add to folder ▸ …"
  entries for start groups (mirrors bar `Menu::App`).

Drag (`input.rs`): pinned tiles (app or folder token) get `spot.drag`.
- New grab handling for the Start surface (both `Slot::Pop` floating and grown
  `Slot::Bar(Pill)`): after threshold, live-reorder `start_pins` by pointer position over
  tile centres (2D nearest-index), no lifted sprite (Start tiles are painted, not sprites).
- Dropping within 20px of another tile's centre groups: onto an app → new group
  {dragged, target}; onto a folder → add dragged app. Highlight target while dragging
  (`State.start_group_target`, cleared on drop/cancel). Drop elsewhere = reorder only.
- Dragging from "All apps" grid does not reorder (not pinned); only Pinned tiles drag.
- Esc-cancel restores pre-drag `start_pins` (snapshot at drag start), like window drag.

## World clock toggle (Date & time panel)
- New `Home.show_world_clocks: bool` (default true).
- Toggle switch in the Clock panel header area (always visible, next to the time/date
  header) + a Settings → Home toggle for parity.
- Off: `world_clock_height` = 0 in both `clock_size` and `clock_draw` (single helper),
  section not drawn, panel shrinks accordingly. On: exactly today's behaviour.

## Quick Settings layouts
New `Bar.quick_layout: QuickLayout { Classic, Grid, Split, Minimal }` (default Classic),
chosen in Quick Settings → Edit (segmented) — alongside existing columns/compact controls.

Refactor `views/quick.rs::main` into section helpers with shared height constants
(TOP_H 158, DISPLAY_H 74, SOUND_H 74, POWER_H 96, FOOTER_H 48, GAP) and one
`sections_height(st, layout)` used by both `size()` and `draw()`:

- **Classic**: today's order (top pair → display → sound → power → tiles → tray → footer).
- **Grid**: top pair → tiles grid → display+sound stacked → power → tray → footer.
- **Split**: top pair → two columns (left: display+sound; right: power+battery + tiles
  at 2 cols) → tray → footer. Column height = max(left,right).
- **Minimal**: display slider → sound slider → power row → action strip (footer) →
  tray if any. No top pair, no tile grid.

Collision rules (fixing today's latent overflow): footer and tray are never `cut_bottom`
over content; every section consumes exactly its constant height from the top in order;
when total exceeds the available panel height (`ctx.h - 24`), the tiles+mixed section
goes into the scrollable body (`ui.out.body`) instead of overlapping the footer/tray.
`size()` returns the same computed total (capped), so surface height and drawn content
can never disagree. Unit tests: for each layout × (with/without brightness, battery,
many tray icons, mixer open) assert `size()` height ≥ sum of section constants and no
section rect (computed via the same helpers in test) overlaps the footer.

## Verification
- `cargo test` (workspace) — new/updated unit tests in config (dead-field removal parses
  old TOML), motion (speed factors, calm), overlay (floating ownership), layout
  (unified gap/height), quick (layout heights non-overlap), start grouping helpers in core.
- `cargo build` (fast profile) and, if time permits, `smooth --try` smoke run.
- No new crates, no new threads, no per-frame work added.
