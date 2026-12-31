# Settings fixes, Start folders, world-clock toggle, Quick layouts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Unified Dock, Hover styles, Floating panels and Motion Speed/Character actually work; add drag-reorder + Start-only folders to Start; remove dead settings; add a world-clock toggle and 4 Quick Settings layouts without overlap.

**Architecture:** Config-first in `smooth-core` (serializable enums/fields with `#[serde(default)]`), behaviour in `smooth-shell` (input, overlay, layout, views) and spring factors in `smooth-motion`. Each setting keeps its existing live-update path (`Act::Set` → `App::set` → `look()`/dirty flags); fixes wire the missing consumers rather than adding new pipelines.

**Tech Stack:** Rust (workspace, edition 2021), Windows Composition (existing `smooth-compose`), TOML config in `%LOCALAPPDATA%\Smooth\config.toml`.

**Spec:** `docs/superpowers/specs/2026-12-31-settings-fixes-design.md`

## Global Constraints

- Defaults must reproduce today's behaviour: `unified_dock=false`, `hover_style=Wave`, `floating_panels=false`, `quick_layout=Classic`, `show_world_clocks=true`, speed Normal, character Springy.
- Old config files with removed or new keys must still parse (`#[serde(default)]`, unknown keys ignored).
- No new crates, threads, or per-frame idle work. No new persistent files.
- All new user-visible strings go through `tr(...)`; English source strings are the key.
- Every task: run `cargo test -p <crate>` for touched crates before committing.

## Review Focus

- Old `config.toml` containing `focus_dnd`/`glass_grain`/… keys still loads and the app starts (serde tolerance) — pinned in Task 1 test.
- Unified Dock on a vertical bar and with a grown panel: panel keeps its own glass, islands do not double-draw a backdrop behind the panel island.
- Hover Magnetic with *Magnify icons* off still grows icons (decoupled), and Flat never grows even with Magnify on.
- Floating **off** with a Widget panel: island grows and neighbours move (new behaviour); floating **on**: bar layout byte-identical to resting layout.
- Start drag cancelled with Esc restores the exact pre-drag `start_pins` order, including group tokens.
- Quick layouts on a short screen (height capped by `ctx.h - 24`): tiles scroll in body, footer/tray never overlap content spots.
- World clock off: `clock_size` height equals drawn height (no trailing blank card).

---

### Task 1: Remove dead settings fields

**Files:**
- Modify: `crates/core/src/config.rs` (remove `focus_dnd`, `multi_monitor_bar`, `glass_gradient`, `island_opacity`, `tray_groups`, `glass_grain`; update `Default`s, `ThemePreset::Mica`, any tests)
- Modify: `crates/shell/src/views/settings.rs` (remove "Focus mode" toggle row for `focus_dnd`)
- Modify: `crates/shell/src/input.rs` (remove `Slide::GlassGrain` arm), `crates/shell/src/state.rs` (remove `Slide::GlassGrain` variant if defined there)

**Interfaces:**
- Produces: `Config::parse` still accepts TOML containing the removed keys.

- [ ] Step 1: Grep every removed name; write failing test in `config.rs` tests: TOML with `[profiles]\nfocus_dnd=true` + `[look]\nglass_grain=0.05` parses via `Config::parse`.
- [ ] Step 2: Run `cargo test -p smooth-core` → compile fail (fields still present is fine; test passes before — instead assert parse succeeds *and* round-trip export does not contain `glass_grain`).
- [ ] Step 3: Remove fields, defaults, preset assignment, settings row, slide arm/variant.
- [ ] Step 4: `cargo test --workspace` (or touched crates) passes.
- [ ] Step 5: Commit `Remove dead settings fields with no consumer`.

### Task 2: Motion — wider speed, stronger Calm, live preview pulse

**Files:**
- Modify: `crates/motion/src/lib.rs` (`Motion::k()` factors; Calm omega scale in `spring()`/`pill_spring()`)
- Modify: `crates/shell/src/app.rs` (`App::set`: when `look.style`/`look.speed` change, trigger `overlay::touched` bloom on screens, or nearest equivalent visible pulse)
- Test: `crates/motion/src/lib.rs` tests

**Interfaces:**
- Produces: `Speed::Relaxed.k=0.6`, `Normal=1.0`, `Snappy=1.6` (via `k()`); Calm springs use `omega * 0.85` in addition to ζ=1.

- [ ] Step 1: Update/extend `pill_presets_compose_with_character_and_speed` test: relaxed omega < normal < snappy with panel springs; Calm panel omega < Springy panel omega and overshoot 0.
- [ ] Step 2: Run `cargo test -p smooth-motion` → fails on calm-omega assertion.
- [ ] Step 3: Change factors (0.72→0.6, 1.4→1.6); Calm: `omega * 0.85` in `spring()` and `pill_spring()` (pill already special-cases Calm ζ; keep ζ=1 there).
- [ ] Step 4: In `App::set`, after `self.look()` when style/speed changed, call `s.touched(edge, self.motion, centre)` for each screen (existing bloom API) so users see the new speed immediately. Respect `motion.reduced` (touched already no-ops).
- [ ] Step 5: `cargo test -p smooth-motion -p smooth-shell` passes. Commit `Widen motion speed range, stronger Calm, preview pulse`.

### Task 3: Hover styles distinct + decouple from Magnify toggle

**Files:**
- Modify: `crates/shell/src/input.rs` (hover branch ~line 266: Flat/Lift/Wave/Magnetic)
- Modify: `crates/shell/src/surface.rs` (lens attach ~line 500: parameters by hover style)
- Modify: `crates/shell/src/overlay.rs` (`lift()` includes Apps when called for Lift/Wave/Magnetic)
- Modify: `crates/shell/src/views/settings.rs` (subtitle text for Magnify icons)
- Test: unit-testable pure helper `hover_effects(style, magnify_on) -> (lift, grow)` — put in `crates/core/src/config.rs` next to `HoverStyle` or in `input.rs` tests.

**Interfaces:**
- Produces: `HoverStyle::effects(self, cfg_magnify: bool) -> (bool /*lift*/, bool /*grow*/)`:
  Flat→(false,false), Lift→(true,false), Wave→(true, cfg_magnify || true)=grow always, Magnetic→(true,true) with stronger lens params.
  Lens params: `surface.rs` attach uses reach/max by style: Wave=(92*scale, GROWTH), Magnetic=(120*scale, GROWTH+0.35).

- [ ] Step 1: Write test for `effects()` table incl. Flat with magnify=true → (false,false); Wave with magnify=false → (true,true).
- [ ] Step 2: Run → fails (method missing).
- [ ] Step 3: Implement `effects()`; rewrite hover branch to use it (lift condition, magnify condition incl. same-slot continuation); `lens_to` continuation only when grow. Remove Apps exclusion in `overlay::lift` (keep `What::Island` guard for up-lift). Surface attach condition: `grow_effect.is_some()` via `cx.st.cfg.bar.hover_style.effects(cx.st.cfg.bar.magnify)` and style-based reach/max.
- [ ] Step 4: Tests pass; `cargo test -p smooth-shell`. Commit `Make hover styles distinct and independent of Magnify toggle`.

### Task 4: Floating panels — extend ownership to all bar panels

**Files:**
- Modify: `crates/shell/src/overlay.rs` (`panel_owner`, `grows_from`)
- Modify: `crates/shell/src/app.rs` (`open()` island mapping for Widget/Weather/AppGroup/Windows — align with new owners)
- Modify: `crates/shell/src/acts.rs` (Toggle `from` condition ~line 77 — use extended owner)
- Test: `overlay.rs` tests (`floating_panels_leave_their_islands_in_place` extended)

**Interfaces:**
- Produces: `panel_owner(What::Widget(i)) = Some(i)`, `Weather = Some(Status)`, `Windows(_) | AppGroup(_) = Some(Apps)`. `grows_from` unchanged logic (floating→None else owner) — note this changes Widget panels from always-pop to grow-when-off.

- [ ] Step 1: Extend test: for each of Widget(Memory), Weather, Windows("x"), AppGroup("g"): floating=false → `grows_from == Some(owner)`; floating=true → None. Keep existing assertions.
- [ ] Step 2: Run `cargo test -p smooth-shell floating` → fails.
- [ ] Step 3: Extend `panel_owner`; adjust `open()` island match (Widget already handled; Weather already Status; Windows/AppGroup already Apps — verify Start floating island stays Apps). Adjust acts Toggle `from` to any `panel_owner(...).is_some()`.
- [ ] Step 4: Tests pass. Commit `Floating panels now cover widget, weather and app panels`.

### Task 5: Unified Dock — contiguous islands over one backing glass

**Files:**
- Modify: `crates/shell/src/layout.rs` (`place_row`: gap=0 and equal heights when unified; grown island excluded from backing span logic via overlay)
- Modify: `crates/shell/src/overlay.rs` (`refresh`: when unified, draw one backing glass surface spanning contiguous island rects; suppress per-island glass background for non-grown islands)
- Test: `layout.rs` tests (screen helper exists)

**Interfaces:**
- Consumes: `st.cfg.bar.unified_dock`.
- Produces: `layout::islands(..., grown)` with unified on → adjacent island rects share edges (gap 0), all resting heights equal `pill_height` (horizontal) / equal widths (vertical). Overlay keeps a `unified: Option<Surface>` backing entry (name your field; must be removed/recreated when toggled or layout span changes).

- [ ] Step 1: Test: default state, `unified_dock=true` → sorted placed rects are edge-to-edge contiguous and same height; unified=false → gap ≥ island_gap as today.
- [ ] Step 2: Run → fails.
- [ ] Step 3: In `place_row`, `let gap = if unified && grown-is-none-for-rest {0.0} else {…}` (simpler: gap 0 whenever unified; panel-grown island still gets its panel glass, neighbours abut it — acceptable), and heights: resting height for every island = `bar_height`→ use pill rest height for all when unified (horizontal), width for vertical. In `refresh`, when unified and no grown island covers the whole row, create/update one backing `Surface` (What::Island(Pill) style glass only) behind `self.bars` at union rect, and set each resting island surface's glass background transparent (existing glass API: find the method used for pop/stow, e.g. `glass.set_background`/`style` — use whatever `Surface::restyle` uses to hide). Keep it minimal: if a clean transparent-background API does not exist, instead set island surfaces' glass style radius/shadow off and rely on gap-0 equal heights (document in commit). Prefer the backing-surface approach; fall back only if API absent.
- [ ] Step 4: Tests pass; build. Commit `Implement Unified Dock as one continuous bar`.

### Task 6: Start-only groups — config, tiles, panel, menu, acts

**Files:**
- Modify: `crates/core/src/config.rs` (`StartGroup` struct + `Bar.start_groups` + helpers `start_group`, `start_group_for`, `create_start_group`, `add_to_start_group`, `remove_from_start_group`, `rename_start_group`, `delete_start_group`; token const `group:` reuse)
- Modify: `crates/shell/src/state.rs` (`What::StartGroup(String)`, `Field::StartGroupName`, Acts `StartGroupAdd(String,String)`/`StartGroupRemove(String,String)`/`DeleteStartGroup(String)` — follow existing `GroupApps` naming patterns in `acts.rs`)
- Modify: `crates/shell/src/views/start.rs` (folder tile rendering; `What::StartGroup` size/draw)
- Modify: `crates/shell/src/views/mod.rs` (size/draw dispatch, label, in_the_middle=false, topics)
- Modify: `crates/shell/src/views/menu.rs` (`Menu::StartApp`: New folder + Add to start folder entries)
- Modify: `crates/shell/src/acts.rs` (handle new Acts; draft init on open like AppGroup at acts.rs:52)
- Test: `config.rs` unit tests for group helpers + `start::pinned` resolution semantics in core if resolution helper placed there (`Bar::start_tiles()` returning tokens with grouped apps removed — put resolution in core `Bar` for testability)

**Interfaces:**
- Produces: `Bar::start_tiles(&self, fallback_pins: &[String]) -> Vec<String>` — if `start_pins` is None caller falls back as today (`views::start::pinned` keeps its signature by using this helper); tokens `"group:<id>"`; member apps of existing groups omitted as separate tiles.
- Produces: `What::StartGroup(id)` panel draws member apps with `Act::Launch`, remove buttons `Act::StartGroupRemove(id, app)`, rename field `Field::StartGroupName` (commit on Enter via acts field handler mirroring `AppGroupName`), ungroup button `Act::DeleteStartGroup(id)`.

- [ ] Step 1: Core tests: create group from [a,b] → `start_tiles` contains token, not a/b; add/remove/rename/delete; group with <2 apps after removal is retained only if still ≥1? (Mirror bar: `remove_from_start_group` deletes group when apps <2 → members become tiles again. Pin this in test.)
- [ ] Step 2: Run `cargo test -p smooth-core` → fails.
- [ ] Step 3: Implement core helpers + `start_tiles`; wire `views::start::pinned` to it (fallback to taskbar pins when `start_pins=None`).
- [ ] Step 4: Shell: What/Field/Acts variants, dispatch in `views/mod.rs`, folder tile in `start.rs::body` (tile fn gets token-aware rendering; click → `Act::Toggle(What::StartGroup(id))` for group tokens, `Act::Launch` for apps; alt menu: group menu for folders), panel draw (copy `widgets::app_group` layout but Launch acts), menu entries in `Menu::StartApp`, act handlers + field commit in `acts.rs`.
- [ ] Step 5: `cargo test -p smooth-core -p smooth-shell` passes. Commit `Start-only app folders: config, tiles, panel, menu`.

### Task 7: Start drag — reorder pinned tiles, drop-on-tile to group, Esc restores

**Files:**
- Modify: `crates/shell/src/input.rs` (Press→drag threshold for Start surface; new `drag_start`/`drop_start`; Esc cancel path)
- Modify: `crates/shell/src/views/start.rs` (pinned tiles get `spot.drag = token`; folder target highlight from `State.start_group_target`)
- Modify: `crates/shell/src/state.rs` (`start_group_target: Option<String>`, drag snapshot field on App or State)
- Test: pure helpers in `input.rs` tests: `start_drop_index(centres_sorted_by_index, xy) -> usize` (nearest tile index by reading order) and grouping decision `group_target(centres, xy, dragged) -> Option<token>` (within 20px of another centre).

**Interfaces:**
- Consumes: Task 6 tokens/groups. Start panel surface is `Slot::Pop` (floating) or `Slot::Bar(Pill)` (grown) — locate surface by `what == What::Start` among screens[n] slots (helper `start_surface(n)`), centres from its page spots' `drag` keys + rects offset by surface rect.
- Produces: live reorder mutates `cfg.bar.start_pins` via `move_item` (existing helper in input.rs) during drag; drop within 20px of another centre creates/joins group (Task 6 helpers) and removes dragged token from pins, inserting group token at target position; Esc (existing cancel path) restores snapshot taken at drag start.

- [ ] Step 1: Helper tests (index + group target, incl. dragged excluded, folder token target).
- [ ] Step 2: Run → fails.
- [ ] Step 3: Implement helpers; tile `drag` keys; Press handling: in the `(slot, drag)` match add Start-surface case (find surface, threshold `APP_DRAG`); `drag_start` computes centres, sets `start_group_target` (dirty VIEW), live-reorders when not hovering target centre; `drop_start` finalises grouping or leaves reorder; cancel/Esc branch restores snapshot (`Grab::StartDrag` must carry snapshot — extend `Grab` enum in input.rs).
- [ ] Step 4: Tests pass, build. Commit `Drag to reorder and group apps in Start`.

### Task 8: World clock toggle in Date & time panel

**Files:**
- Modify: `crates/core/src/config.rs` (`Home.show_world_clocks: bool`, default true in `Home::default`)
- Modify: `crates/shell/src/views/home.rs` (`world_clock_height` returns 0 when off; header toggle spot in `clock_draw`)
- Modify: `crates/shell/src/views/settings.rs` (Home page toggle "World clock")
- Test: `home.rs` tests if present, else config default test in `config.rs`

**Interfaces:**
- Produces: `cfg.home.show_world_clocks`; when false both size and draw skip the section. Toggle control: small switch at right end of the clock header row, `Act::Set(|c| c.home.show_world_clocks ^= true)`, label/detail "World clock".

- [ ] Step 1: Test: default config `show_world_clocks == true`; `world_clock_height` with flag off == 0 (call via a State fixture as in existing home tests, or extract pure fn taking (count, add_open, enabled)).
- [ ] Step 2: Run → fails.
- [ ] Step 3: Implement field/default, height gate (both call sites use the one helper), header toggle, Settings toggle.
- [ ] Step 4: Tests pass. Commit `Toggle for world clock in the Date and time panel`.

### Task 9: Quick Settings layouts (Classic/Grid/Split/Minimal) + overlap fix

**Files:**
- Modify: `crates/core/src/config.rs` (`QuickLayout` enum via `choice!`, `Bar.quick_layout`, default Classic)
- Modify: `crates/shell/src/views/quick.rs` (section helpers + constants, `size()` per layout, `draw()` per layout, Edit page selector)
- Modify: `crates/shell/src/views/settings.rs` (optional: Quick layout pick on Bar page — only if Edit selector exists, skip to avoid duplication; Edit is the home)
- Test: `quick.rs` tests

**Interfaces:**
- Produces: constants `TOP_H=158.0, CARD_H=74.0, POWER_H=96.0, FOOTER_H=48.0` (GAP existing), helpers `tray_height(st)`, `tiles_height(st)` (existing, reuse), `power_row_height(st)`, `fn layout_height(st, ctx, layout) -> f32` used by `size()`; section draw fns `top_cards(ui,&mut a)`, `display_card`, `sound_card`, `power_row`, `tiles_section`, `tray_section`, `footer` each consuming exactly their height from a top-down cursor. Split layout: left column (display+sound) and right column (power+tiles at 2 cols) drawn into two sub-rects; its height = max(columns).

- [ ] Step 1: Tests: for each layout × fixtures (plain; +brightness screen; +battery; 12 tray icons; mixer open) assert `size().1 >= layout_height(...) - PAD*2` consistency (exact equality where uncapped) and section-rect non-overlap computed from constants (no rect crosses footer top).
- [ ] Step 2: Run `cargo test -p smooth-shell quick` → fails (enum missing).
- [ ] Step 3: Add enum+field; refactor `main()` into section helpers preserving Classic pixel heights/order; implement Grid/Split/Minimal compositions; footer/tray top-down (remove `cut_bottom` for tray/footer); overflow → tiles/mixer into `ui.out.body` scroll area; Edit page segmented selector (Classic/Grid/Split/Minimal) via `Act::Set`.
- [ ] Step 4: Tests pass. Commit `Quick Settings layouts: Grid, Split, Minimal plus overlap-safe sizing`.

### Task 10: Full verification

- [ ] Step 1: `cargo test --workspace` — all green (fix only regressions from these tasks).
- [ ] Step 2: `cargo build --profile fast` (or `cargo build`) — succeeds with no new warnings in touched files.
- [ ] Step 3: Manual smoke if possible: `target\debug\smooth.exe --try`, toggle each fixed setting, open Start and drag a tile, open Quick Edit and switch layouts. Record result in commit/PR notes; if GUI cannot be driven here, say so explicitly in the final summary instead of claiming it.

## Self-review notes

- Spec coverage: Unified Dock→T5, Hover→T3, Floating→T4, Motion→T2, Start groups→T6+T7, dead removal→T1, world clock→T8, Quick layouts→T9, verification→T10. No gaps.
- Type consistency: `What::StartGroup`, `Field::StartGroupName`, `Bar::start_groups/start_tiles`, `QuickLayout`, `Home.show_world_clocks`, `HoverStyle::effects` used consistently across tasks.
- Proportion: plan is task-sized, not a code transcript; bodies left to implementer where existing APIs (`move_item`, `drop_index`, glass) determine them, with the exact decision points named.
