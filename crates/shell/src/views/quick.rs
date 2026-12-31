//! Quick settings: what the status island grows into.
use super::bar::{net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::{Bar, QuickTile};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
const FULL: f32 = W - 2.0 * PAD;
const HALF: f32 = (FULL - GAP) / 2.0;
const INNER: f32 = 13.0;
const TRAY_COLS: usize = 8;

fn tray(st: &State) -> Vec<usize> {
    let q = st.draft(Field::TraySearch).trim().to_lowercase();
    st.tray
        .iter()
        .enumerate()
        .filter(|(_, i)| i.available() && (q.is_empty() || i.tip.to_lowercase().contains(&q)))
        .map(|(i, _)| i)
        .collect()
}

fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

pub(super) fn toggle_pin(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_pin(&key)))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect) {
    let tip = tray_label(ui.st, i);
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
    ui.picture(&IconRef::File(format!("tray:{i}")), q.center(16.0, 16.0));
}
fn brightness(st: &State, ctx: Ctx) -> Option<&smooth_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    st.screens.push(smooth_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(smooth_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
}

fn extra_tiles(st: &State) -> Vec<QuickTile> {
    st.cfg
        .bar
        .quick
        .iter()
        .copied()
        .filter(|t| !matches!(t, QuickTile::Quiet | QuickTile::NightLight | QuickTile::Airplane | QuickTile::Focus))
        .collect()
}

fn tiles_height(st: &State) -> f32 {
    let extra = extra_tiles(st);
    let cols = st.cfg.bar.quick_columns.clamp(2, 4) as usize;
    let row_h = if st.cfg.bar.quick_compact { 46.0 } else { 62.0 };
    let rows = extra.len().div_ceil(cols) as f32;
    let base = if rows > 0.0 { rows * row_h + (rows - 1.0) * 8.0 + 10.0 } else { 0.0 };
    if st.mixer {
        base.max(140.0)
    } else {
        base
    }
}

fn has_battery_card(st: &State) -> bool {
    st.battery.is_some() || st.net.devices.iter().any(|d| d.connected && d.battery.is_some())
}

fn sound_body_height(st: &State) -> f32 {
    28.0 + st.sound.devices.len() as f32 * 44.0
        + 12.0
        + 28.0
        + 52.0
        + st.sound.mic_devices.len() as f32 * 44.0
        + 44.0
        + session_height(st)
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let h = match q {
        Quick::Main => {
            let has_br = brightness(st, ctx).is_some();
            let has_pwr = st.mode.is_some() || has_battery_card(st);
            let n = tray(st).len().div_ceil(TRAY_COLS) as f32;
            PAD * 2.0
                + 158.0
                + GAP
                + if has_br { 74.0 + GAP } else { 0.0 }
                + 74.0
                + GAP
                + if has_pwr { 96.0 + GAP } else { 0.0 }
                + tiles_height(st)
                + if n > 0.0 { 28.0 + n * 42.0 + 8.0 } else { 0.0 }
                + 48.0
        }
        Quick::Wifi | Quick::Bluetooth => 440.0,
        Quick::Tray => (PAD * 2.0 + 96.0 + tray(st).len().max(1) as f32 * 46.0).min(540.0),
        Quick::Edit => (PAD * 2.0 + 132.0 + QuickTile::ALL.len() as f32 * 46.0).min(600.0),
        Quick::NightLight => 210.0,
        Quick::Brightness => (PAD * 2.0 + 48.0 + st.screens.len().max(1) as f32 * 48.0).min(420.0),
        Quick::Sound => (PAD * 2.0 + 48.0 + sound_body_height(st)).min(640.0),
        Quick::Power => PAD * 2.0 + 48.0 + if st.battery.is_some() { 76.0 } else { 0.0 } + if st.mode.is_some() { 28.0 + 40.0 + 12.0 } else { 0.0 } + 28.0 + st.plans.len() as f32 * 42.0 + 44.0,
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let a = ui.p.area().inset(PAD, PAD);
    match q {
        Quick::Main => main(ui, a),
        Quick::Tray => {
            let mut a = a;
            head(ui, &mut a, tr("Show on the bar"), None);
            ui.field(a.cut_top(38.0), Field::TraySearch, tr("Search tray icons"), Some(g::SEARCH), 13.0);
            a.cut_top(8.0);
            let n = tray(ui.st).len();
            if n == 0 {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
        Quick::Edit => {
            let mut a = a;
            let mut h = a.cut_top(36.0);
            a.cut_top(10.0);
            ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(Quick::Main)));
            h.cut_left(8.0);
            let reset = tr("Reset");
            let rw = ui.p.measure(reset, 12.5, 600) + 24.0;
            ui.button(h.cut_right(rw), None, reset, Kind::Quiet, Act::Set(Rc::new(|c| c.bar.quick = Bar::default_quick())));
            ui.text(tr("Edit quick settings"), h, 15.0, 600, ui.c.text);

            let mut opts = a.cut_top(34.0);
            a.cut_top(8.0);
            let cols = ui.st.cfg.bar.quick_columns.clamp(2, 4);
            for (i, r) in opts.cut_left(130.0).columns(3, 6.0).into_iter().enumerate() {
                let n = (i + 2) as u8;
                let lbl = format!("{n}");
                ui.button(r, None, &lbl, if cols == n { Kind::Primary } else { Kind::Normal }, Act::Set(Rc::new(move |c| c.bar.quick_columns = n)));
            }
            let compact = ui.st.cfg.bar.quick_compact;
            let clbl = tr("Compact");
            let cw = ui.p.measure(clbl, 12.5, 600) + 26.0;
            ui.button(opts.cut_right(cw), None, clbl, if compact { Kind::Primary } else { Kind::Normal }, Act::Set(Rc::new(|c| c.bar.quick_compact ^= true)));

            ui.out.body = Some((a, QuickTile::ALL.len() as f32 * 46.0));
        }
        Quick::NightLight => {
            let mut a = a;
            let on = ui.st.night_light.unwrap_or(false);
            head(ui, &mut a, tr("Night light"), Some((on, Act::NightLight)));
            ui.text(tr("Strength"), a.cut_top(26.0).inset(4.0, 0.0), 12.5, 600, ui.c.dim);
            let warmth = ui.st.night_light_warmth.unwrap_or(0.5);
            ui.slider(a.cut_top(38.0), warmth, Some(g::NIGHT), tr("Night light"), Slide::NightLight);
        }
        Quick::Brightness => {
            let mut a = a;
            head(ui, &mut a, tr("Brightness"), None);
            for (i, s) in ui.st.screens.iter().enumerate() {
                ui.text(&format!("{} {}", tr("Display"), i + 1), a.cut_top(24.0).inset(4.0, 0.0), 12.0, 600, ui.c.dim);
                ui.slider(a.cut_top(38.0), s.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(s.monitor));
                a.cut_top(8.0);
            }
        }
        Quick::Wifi => wifi(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Sound => {
            let mut a = a;
            head(ui, &mut a, tr("Sound"), None);
            ui.out.body = Some((a, sound_body_height(ui.st)));
        }
        Quick::Power => power(ui, a),
    }
}

fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(Quick::Main)));
    h.cut_left(8.0);
    if let Some((on, act)) = switch {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, title, act);
    }
    ui.text(title, h, 15.0, 600, ui.c.text);
}

fn small(ui: &mut Ui, r: Rect, glyph: char, label: &str, on: Option<bool>, act: Act) {
    let c = ui.c;
    let lit = on == Some(true);
    ui.p.fill(r, 15.0, if lit { c.accent } else { c.card });
    ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 24.0), 17.0, if lit { c.on_accent } else { c.text });
    ui.center(label, rect(r.x + 3.0, r.bottom() - 25.0, r.w - 6.0, 16.0), 10.8, 400, if lit { c.on_accent } else { c.dim });
    let s = ui.spot(r, label, 15.0, act);
    if let Some(v) = on {
        s.role = Role::Toggle(v);
    }
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

fn pilune_round(ui: &mut Ui, r: Rect, glyph: char, on: bool, label: &str, act: Act) {
    let c = ui.c;
    let circle = r.center(34.0, 34.0);
    ui.p.circle(circle.cx(), circle.cy(), 17.0, if on { c.accent } else { c.track });
    ui.p.icon(glyph, circle, 16.0, if on { c.on_accent } else { c.text });
    let s = ui.spot(circle, label, 17.0, act);
    s.role = Role::Toggle(on);
}

#[allow(clippy::too_many_arguments)]
fn pilune_radio(ui: &mut Ui, r: Rect, glyph: char, title: &str, sub: &str, on: bool, toggle_act: Act, more_act: Option<Act>) {
    let c = ui.c;
    let mut a = r;
    let btn = a.cut_left(34.0);
    pilune_round(ui, btn, glyph, on, title, toggle_act.clone());
    a.cut_left(10.0);
    if let Some(more) = more_act {
        let spot_r = rect(a.x, r.y - 2.0, a.w + 4.0, r.h + 4.0);
        ui.spot(spot_r, &format!("{title}: {}", tr("more")), 10.0, more).glow = None;
        ui.p.icon(g::RIGHT, a.cut_right(16.0), 11.0, c.dim);
    } else {
        let spot_r = rect(a.x, r.y - 2.0, a.w + 4.0, r.h + 4.0);
        let s = ui.spot(spot_r, title, 10.0, toggle_act);
        s.role = Role::Toggle(on);
        s.glow = None;
    }
    ui.text(title, rect(a.x, a.y + 1.0, a.w, 17.0), 13.5, 600, c.text);
    ui.text(sub, rect(a.x, a.y + 18.0, a.w, 15.0), 11.5, 400, c.dim);
}

fn pilune_head(ui: &mut Ui, r: Rect, title: &str, right: &str, more_act: Option<Act>) {
    let c = ui.c;
    ui.text(title, rect(r.x, r.y, r.w * 0.45, r.h), 12.5, 600, c.dim);
    if !right.is_empty() {
        let rw = (ui.p.measure(right, 12.5, 600) + 18.0).min(r.w * 0.65);
        let right_r = rect(r.right() - rw, r.y - 2.0, rw, r.h + 4.0);
        if let Some(act) = more_act {
            ui.spot(right_r, right, 8.0, act);
        }
        let mut rr = right_r;
        ui.p.icon(g::RIGHT, rr.cut_right(14.0), 10.5, c.dim);
        ui.right(right, rr, 12.5, 600, c.text);
    }
}

fn pilune_slider(ui: &mut Ui, r: Rect, value: f32, glyph: char, label: &str, slide: Slide) {
    let c = ui.c;
    let v = value.clamp(0.0, 1.0);
    let q = r.h * 0.5;
    ui.p.fill(r, q, c.track);
    let fill_w = (r.h + (r.w - r.h) * v).max(r.h);
    let fill_col = if c.dark { Color::from_hsl(0.0, 0.0, 0.96) } else { c.text };
    ui.p.fill(rect(r.x, r.y, fill_w, r.h), q, fill_col);
    let knob_x = r.x + fill_w - r.h;
    ui.p.circle(knob_x + q - 1.5, r.cy(), q, Color::from_hsl(0.0, 0.0, 0.0).alpha(0.10));
    ui.p.circle(knob_x + q, r.cy(), q, fill_col);
    let icon_col = if c.dark { Color::from_hsl(0.0, 0.0, 0.22) } else { c.on_accent };
    ui.p.icon(glyph, rect(r.x, r.y, r.h, r.h), 16.0, icon_col);
    let s = ui.spot(r, label, q, Act::Slide(slide));
    s.role = Role::Slider;
    s.glow = None;
    s.value = v;
}

fn pilune_ring(ui: &mut Ui, r: Rect, glyph: char, pct: u8, charging: bool, low: bool, tip: &str) {
    let c = ui.c;
    let col = if low && !charging { c.warn } else { c.accent };
    let ring = rect(r.cx() - 19.0, r.y, 38.0, 38.0);
    ui.p.ring(ring.cx(), ring.cy(), 16.5, 3.2, pct as f32 / 100.0, col, c.track);
    ui.p.icon(glyph, ring, 15.0, c.text);
    let lbl = smooth_core::i18n::percent(pct);
    let row = rect(r.x, ring.bottom() + 2.0, r.w, 15.0);
    if charging {
        let tw = ui.p.measure(&lbl, 11.5, 600);
        let start = (r.cx() - (tw + 11.0) * 0.5).max(r.x);
        ui.p.icon(g::BOLT, rect(start, row.y, 10.0, row.h), 10.0, c.good);
        ui.text(&lbl, rect(start + 11.0, row.y, (r.right() - start - 11.0).max(0.0), row.h), 11.5, 600, c.text);
    } else {
        ui.center(&lbl, row, 11.5, 600, c.text);
    }
    ui.spot(r, tip, 10.0, Act::Open(What::Quick(Quick::Power))).tip = Some(tip.into());
}

fn main(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let n = &st.net;

    // 1. Top Pilune grid: Left connectivity card + Right Focus & Quiet/Night-light cards.
    let top_row = a.cut_top(158.0);
    let left_card = rect(top_row.x, top_row.y, HALF, 158.0);
    let right_col = rect(top_row.x + HALF + GAP, top_row.y, HALF, 158.0);
    ui.p.fill(left_card, 18.0, c.card);

    let mut nets = left_card.inset(12.0, 12.0);
    let wifi_name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
    match n.wifi {
        Some(on) if n.wireless || n.name.is_empty() => pilune_radio(
            ui,
            nets.cut_top(34.0),
            if on { net_glyph(st) } else { g::WIFI[0] },
            "Wi-Fi",
            if on { wifi_name } else { tr("Off") },
            on,
            Act::Wifi(!on),
            Some(Act::Open(What::Quick(Quick::Wifi))),
        ),
        w => pilune_radio(
            ui,
            nets.cut_top(34.0),
            net_glyph(st),
            tr("Network"),
            wifi_name,
            n.online,
            if w.is_some() { Act::Open(What::Quick(Quick::Wifi)) } else { Act::Url("ms-settings:network".into()) },
            w.map(|_| Act::Open(What::Quick(Quick::Wifi))),
        ),
    }
    nets.cut_top(16.0);

    let bt_on = n.bluetooth.unwrap_or(false);
    let bt_sub = match n.devices.iter().filter(|d| d.connected).collect::<Vec<_>>().as_slice() {
        _ if n.bluetooth.is_none() => tr("Not available").to_string(),
        _ if !bt_on => tr("Off").to_string(),
        [] => tr("On").to_string(),
        [one] => one.name.clone(),
        many => format!("{} {}", many.len(), tr("Devices")),
    };
    pilune_radio(
        ui,
        nets.cut_top(34.0),
        g::BLUETOOTH,
        "Bluetooth",
        &bt_sub,
        bt_on,
        Act::Bluetooth(!bt_on),
        n.bluetooth.map(|_| Act::Open(What::Quick(Quick::Bluetooth))),
    );
    nets.cut_top(16.0);

    pilune_radio(
        ui,
        nets.cut_top(34.0),
        g::AIRPLANE,
        tr("Airplane mode"),
        if n.airplane { tr("On") } else { tr("Off") },
        n.airplane,
        Act::Airplane(!n.airplane),
        None,
    );

    // Right column: Focus wide card + Quiet / Night light pair.
    let mut rc = right_col;
    let focus_card = rc.cut_top(69.0);
    rc.cut_top(GAP);
    let focus_on = st.timer.as_ref().is_some_and(|t| t.focus);
    let focus_sub = match &st.timer {
        Some(t) if t.focus => smooth_core::i18n::span(t.left().as_secs() as i64),
        _ => tr("Off").to_string(),
    };
    let focus_act = if focus_on { Act::TimerStop } else { Act::Focus };
    ui.p.fill(focus_card, 18.0, c.card);
    ui.spot(focus_card, tr("Focus"), 18.0, focus_act.clone()).role = Role::Toggle(focus_on);
    pilune_radio(
        ui,
        focus_card.inset(12.0, 17.5),
        g::FOCUS,
        tr("Focus"),
        &focus_sub,
        focus_on,
        focus_act,
        None,
    );

    let pair = rc.columns(2, GAP);
    let quiet_on = st.cfg.alerts.do_not_disturb;
    ui.p.fill(pair[0], 18.0, c.card);
    pilune_round(ui, rect(pair[0].x, pair[0].y + 12.0, pair[0].w, 34.0), g::BELL, quiet_on, tr("Quiet"), Act::Set(Rc::new(|cfg| cfg.alerts.do_not_disturb ^= true)));
    ui.center(tr("Quiet"), rect(pair[0].x + 4.0, pair[0].bottom() - 25.0, pair[0].w - 8.0, 16.0), 11.5, 600, c.text);
    ui.spot(pair[0], tr("Quiet"), 18.0, Act::Set(Rc::new(|cfg| cfg.alerts.do_not_disturb ^= true))).role = Role::Toggle(quiet_on);

    let night_on = st.night_light == Some(true);
    ui.p.fill(pair[1], 18.0, c.card);
    pilune_round(ui, rect(pair[1].x, pair[1].y + 12.0, pair[1].w, 34.0), g::NIGHT, night_on, tr("Night light"), Act::NightLight);
    ui.center(tr("Night light"), rect(pair[1].x + 4.0, pair[1].bottom() - 25.0, pair[1].w - 8.0, 16.0), 11.5, 600, c.text);
    ui.spot(pair[1], tr("Night light"), 18.0, Act::NightLight).role = Role::Toggle(night_on);
    ui.p.icon(g::RIGHT, rect(pair[1].right() - 18.0, pair[1].y + 6.0, 12.0, 12.0), 9.0, c.dim);
    ui.spot(rect(pair[1].right() - 24.0, pair[1].y, 24.0, 24.0), tr("Strength"), 10.0, Act::Open(What::Quick(Quick::NightLight)));

    a.cut_top(GAP);

    // 2. Display card (thick Pilune pill slider).
    if let Some(s) = brightness(st, ui.ctx) {
        let card = a.cut_top(74.0);
        ui.p.fill(card, 18.0, c.card);
        let mut inner = card.inset(INNER, 11.0);
        pilune_head(ui, inner.cut_top(16.0), tr("Display"), tr("All displays"), Some(Act::Open(What::Quick(Quick::Brightness))));
        inner.cut_top(8.0);
        pilune_slider(ui, inner.cut_top(32.0), s.level, g::SUN, tr("Brightness"), Slide::Brightness(s.monitor));
        a.cut_top(GAP);
    }

    // 3. Sound card (thick Pilune pill slider + Mic toggle + Mixer toggle).
    let sound_card = a.cut_top(74.0);
    ui.p.fill(sound_card, 18.0, c.card);
    let mut inner = sound_card.inset(INNER, 11.0);
    let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
    let out_name = out.map_or(tr("No output"), |d| d.name.as_str());
    pilune_head(ui, inner.cut_top(16.0), tr("Sound"), out_name, Some(Act::Open(What::Quick(Quick::Sound))));
    inner.cut_top(8.0);
    let mut srow = inner.cut_top(32.0);
    let mixer_btn = srow.cut_right(32.0);
    srow.cut_right(8.0);
    let mic_btn = srow.cut_right(32.0);
    srow.cut_right(8.0);
    pilune_slider(ui, srow, if st.sound.muted { 0.0 } else { st.sound.volume }, volume_glyph(st), tr("Volume"), Slide::Volume);
    let mic_on = !st.sound.mic_muted && !st.sound.mic_devices.is_empty();
    pilune_round(ui, mic_btn, if mic_on { g::MIC } else { g::MUTE }, mic_on, tr("Microphone"), Act::MicMute(!st.sound.mic_muted));
    let mixer_toggle = ui.icon_button(mixer_btn, if st.mixer { g::UP } else { g::DOWN }, tr("Volume mixer"), Act::Mixer);
    mixer_toggle.role = Role::Toggle(st.mixer);
    mixer_toggle.tip = Some(tr("Volume mixer").into());
    a.cut_top(GAP);

    // 4. Power & Battery cards.
    let show_pwr = st.mode.is_some();
    let show_bat = has_battery_card(st);
    if show_pwr || show_bat {
        let p_row = a.cut_top(96.0);
        let (pwr_r, bat_r) = match (show_pwr, show_bat) {
            (true, true) => {
                let cols = p_row.columns(2, GAP);
                (Some(cols[0]), Some(cols[1]))
            }
            (true, false) => (Some(p_row), None),
            (false, true) => (None, Some(p_row)),
            (false, false) => (None, None),
        };
        if let (Some(r), Some(m)) = (pwr_r, st.mode) {
            ui.p.fill(r, 18.0, c.card);
            let mut inner = r.inset(INNER, 11.0);
            pilune_head(ui, inner.cut_top(16.0), tr("Power"), mode_name(m), Some(Act::Open(What::Quick(Quick::Power))));
            inner.cut_top(10.0);
            let seg = inner.cut_top(44.0);
            ui.p.fill(seg, 12.0, c.track);
            let modes = [
                (Mode::Efficiency, g::LEAF, tr("Efficiency")),
                (Mode::Balanced, g::SPEED, tr("Balanced")),
                (Mode::Performance, g::BOLT, tr("Performance")),
            ];
            for ((mode, glyph, lbl), cell) in modes.into_iter().zip(seg.inset(3.0, 3.0).columns(3, 3.0)) {
                let active = mode == m;
                if active {
                    ui.p.fill(cell, 9.5, c.raised);
                }
                ui.p.icon(glyph, cell, 16.0, if active { c.text } else { c.dim });
                let sp = ui.spot(cell, lbl, 9.5, Act::Mode(mode));
                sp.role = Role::Radio(active);
                sp.tip = Some(lbl.into());
            }
        }
        if let Some(r) = bat_r {
            ui.p.fill(r, 18.0, c.card);
            let mut inner = r.inset(INNER, 11.0);
            let right_txt = match &st.battery {
                Some(b) if b.charging => tr("Charging").to_string(),
                Some(b) if b.plugged => tr("Plugged in").to_string(),
                Some(b) => b.minutes.map_or_else(String::new, |m| smooth_core::i18n::span(m as i64 * 60)),
                None => String::new(),
            };
            pilune_head(ui, inner.cut_top(16.0), tr("Power"), &right_txt, Some(Act::Open(What::Quick(Quick::Power))));
            inner.cut_top(6.0);
            let mut slots: Vec<(char, u8, bool, bool, String)> = Vec::new();
            if let Some(b) = &st.battery {
                slots.push((g::SCREEN, b.percent, b.charging, b.percent <= 20, format!("{} · {}", tr("Power"), smooth_core::i18n::percent(b.percent))));
            }
            let max_rings: usize = if show_pwr { 3 } else { 6 };
            for d in st.net.devices.iter().filter(|d| d.connected && d.battery.is_some()).take(max_rings.saturating_sub(slots.len())) {
                if let Some(pct) = d.battery {
                    slots.push((g::HEADPHONES, pct, false, pct <= 20, format!("{} · {}", d.name, smooth_core::i18n::percent(pct))));
                }
            }
            let ring_w = 44.0;
            for (i, (glyph, pct, chg, low, tip)) in slots.into_iter().enumerate() {
                let x = inner.x + i as f32 * (ring_w + 8.0);
                if x + ring_w <= inner.right() + 2.0 {
                    pilune_ring(ui, rect(x, inner.y, ring_w, 55.0), glyph, pct, chg, low, &tip);
                }
            }
        }
        a.cut_top(GAP);
    }

    // 5. Pilune bottom action strip (Capture, Edit, Settings, Lock, Power).
    let foot = a.cut_bottom(48.0);
    let actions = [
        (g::PICTURE, tr("Screenshot"), Act::Url("ms-screenclip:".into())),
        (g::EDIT, tr("Edit"), Act::Open(What::Quick(Quick::Edit))),
        (g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
    ];
    for ((glyph, label, act), cell) in actions.into_iter().zip(foot.columns(5, 4.0)) {
        ui.p.icon(glyph, rect(cell.x, cell.y + 4.0, cell.w, 22.0), 17.0, c.text);
        ui.center(label, rect(cell.x + 2.0, cell.bottom() - 18.0, cell.w - 4.0, 15.0), 10.5, 600, c.dim);
        ui.spot(cell, label, 12.0, act);
    }

    // 6. Tray icons above footer.
    let icons = tray(st);
    if !icons.is_empty() {
        let tray_rows = icons.len().div_ceil(TRAY_COLS) as f32;
        let mut tray_a = a.cut_bottom(28.0 + tray_rows * 42.0 + 8.0);
        let mut heading = tray_a.cut_top(28.0).inset(4.0, 0.0);
        let label = tr("Pin icons");
        let width = ui.p.measure(label, 13.0, 600) + 40.0;
        ui.button(heading.cut_right(width), Some(g::PIN), label, Kind::Normal, Act::Open(What::Quick(Quick::Tray)));
        ui.text(tr("In the background"), heading, 12.5, 600, c.dim);
        for row in icons.chunks(TRAY_COLS) {
            for (i, r) in row.iter().zip(tray_a.cut_top(42.0).columns(TRAY_COLS, 0.0)) {
                tray_icon(ui, *i, r.center(38.0, 38.0));
            }
        }
    }

    // 7. Volume mixer or extra customized tiles in the flexible middle area.
    let mut tiles = a;
    if st.mixer {
        ui.text(tr("Volume mixer"), tiles.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        tiles.cut_bottom(8.0);
        ui.out.body = Some((tiles, session_height(st)));
    } else if !extra_tiles(st).is_empty() {
        let need = tiles_height(st);
        if need <= tiles.h + 0.5 {
            shortcuts(ui, tiles);
        } else {
            tiles.cut_bottom(8.0);
            ui.out.body = Some((tiles, need));
        }
    }
}

fn tile_spec(st: &State, dark: bool, tile: QuickTile) -> (char, &'static str, Option<bool>, Act) {
    let focus = st.timer.as_ref().is_some_and(|t| t.focus);
    let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
    match tile {
        QuickTile::Quiet => (g::BELL, tr("Quiet"), Some(st.cfg.alerts.do_not_disturb), Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true))),
        QuickTile::Focus => (g::FOCUS, tr("Focus"), Some(focus), if focus { Act::TimerStop } else { Act::Focus }),
        QuickTile::Theme => (
            g::BRUSH,
            if dark { tr("Dark") } else { tr("Light") },
            Some(dark),
            Act::Set(Rc::new(move |c| c.look.theme = if dark { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark })),
        ),
        QuickTile::Screenshot => (g::PICTURE, tr("Screenshot"), None, Act::Url("ms-screenclip:".into())),
        QuickTile::ColorPicker => (g::PICKER, tr("Colour picker"), None, Act::ColorPicker),
        QuickTile::NightLight => (g::NIGHT, tr("Night light"), st.night_light, Act::NightLight),
        QuickTile::Cast => (g::CAST, tr("Cast"), None, Act::Cast),
        QuickTile::Accessibility => (g::ACCESS, tr("Accessibility"), None, Act::Url("ms-settings:easeofaccess".into())),
        QuickTile::Airplane => (g::AIRPLANE, tr("Airplane mode"), Some(st.net.airplane), Act::Airplane(!st.net.airplane)),
        QuickTile::EnergySaver => (
            g::LEAF,
            tr("Energy saver"),
            Some(saver),
            if let Some(m) = st.mode {
                Act::Mode(if m == Mode::Efficiency { Mode::Balanced } else { Mode::Efficiency })
            } else {
                Act::Open(What::Quick(Quick::Power))
            },
        ),
        QuickTile::Project => (g::SCREEN, tr("Project"), None, Act::Url("displayswitch.exe".into())),
        QuickTile::Hotspot => (g::HOTSPOT, tr("Mobile hotspot"), st.net.hotspot, Act::Hotspot(!st.net.hotspot.unwrap_or(false))),
        QuickTile::NearbySharing => (g::SHARE, tr("Nearby sharing"), st.nearby_sharing, Act::NearbySharing),
        QuickTile::LiveCaptions => (g::CAPTIONS, tr("Live captions"), None, Act::LiveCaptions),
        QuickTile::RotationLock => (g::ROTATION, tr("Rotation lock"), st.rotation_lock, Act::RotationLock),
    }
}

fn shortcuts(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let cols = st.cfg.bar.quick_columns.clamp(2, 4) as usize;
    let compact = st.cfg.bar.quick_compact;
    let row_h = if compact { 46.0 } else { 62.0 };
    for row in extra_tiles(st).chunks(cols) {
        for (tile, r) in row.iter().zip(a.cut_top(row_h).columns(cols, 8.0)) {
            let (gl, l, on, act) = tile_spec(st, c.dark, *tile);
            if compact {
                let lit = on == Some(true);
                ui.p.fill(r, 14.0, if lit { c.accent } else { c.card });
                ui.p.icon(gl, r, 18.0, if lit { c.on_accent } else { c.text });
                let s = ui.spot(r, l, 14.0, act);
                s.tip = Some(l.into());
                if let Some(v) = on {
                    s.role = Role::Toggle(v);
                }
            } else {
                small(ui, r, gl, l, on, act);
            }
        }
        a.cut_top(8.0);
    }
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let on = st.net.wifi.unwrap_or(false);
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(Quick::Main)));
    h.cut_left(8.0);
    if let Some(w_on) = st.net.wifi {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, w_on, "Wi-Fi", Act::Wifi(!w_on));
        h.cut_right(6.0);
    }
    ui.icon_button(h.cut_right(32.0).center(30.0, 30.0), g::SETTINGS, tr("Network settings"), Act::Url("ms-settings:network-wifi".into()));
    ui.text("Wi-Fi", h, 15.0, 600, c.text);

    let mut foot = a.cut_bottom(36.0);
    if on {
        let refresh = foot.cut_left(132.0);
        foot.cut_left(8.0);
        if st.net.scanning {
            ui.button(refresh, None, tr("Refreshing…"), Kind::Quiet, Act::None).glow = None;
        } else {
            ui.button(refresh, Some(g::REFRESH), tr("Refresh"), Kind::Normal, Act::RefreshWifi);
        }
    }
    ui.button(foot, None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network-wifi".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::WIFI[0], tr("Wi-Fi is off"), "");
    } else if st.net.blocked {
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
        ui.button(rect(a.cx() - 90.0, a.bottom() - 110.0, 180.0, 34.0), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-location".into()));
    } else if st.net.networks.is_empty() {
        ui.empty(a, g::WIFI[4], tr("Looking for networks…"), "");
    } else {
        if let Some(w) = st.net.networks.iter().find(|n| n.connected) {
            let card = a.cut_top(124.0);
            ui.p.fill(card, 18.0, c.card);
            let mut inner = card.inset(14.0, 12.0);
            let mut top = inner.cut_top(40.0);
            let icon_r = top.cut_left(36.0).center(36.0, 36.0);
            ui.p.circle(icon_r.cx(), icon_r.cy(), 18.0, c.accent);
            ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], icon_r, 16.0, c.on_accent);
            top.cut_left(10.0);
            let d_lbl = tr("Disconnect");
            let dw = ui.p.measure(d_lbl, 13.0, 600).ceil() + 24.0;
            ui.button(top.cut_right(dw).center(dw, 30.0), None, d_lbl, Kind::Quiet, Act::Disconnect);
            top.cut_right(8.0);
            ui.text(&w.ssid, rect(top.x, top.y + 1.0, top.w, 19.0), 14.0, 600, c.text);
            let sub = if w.secure { format!("{}, {}", tr("Connected"), tr("Password")) } else { tr("Connected").to_string() };
            ui.text(&sub, rect(top.x, top.y + 20.0, top.w, 16.0), 11.5, 400, c.dim);
            inner.cut_top(10.0);
            let mut row1 = inner.cut_top(26.0);
            ui.text(tr("Network"), rect(row1.x, row1.y, 90.0, row1.h), 12.5, 400, c.dim);
            ui.icon_button(row1.cut_right(26.0).center(24.0, 24.0), g::COPY, tr("Copy"), Act::Copy(w.ssid.clone()));
            ui.right(&w.ssid, row1, 12.5, 600, c.text);
            let row2 = inner.cut_top(24.0);
            ui.text(tr("Strength"), rect(row2.x, row2.y, 90.0, row2.h), 12.5, 400, c.dim);
            ui.right(&smooth_core::i18n::percent(w.signal), row2, 12.5, 600, c.text);
            a.cut_top(10.0);
            ui.text(tr("Network"), a.cut_top(24.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        }
        let others = st.net.networks.iter().filter(|n| !n.connected).count();
        if others == 0 {
            ui.text(tr("Looking for networks…"), a.cut_top(32.0).inset(4.0, 0.0), 12.5, 400, c.dim);
        } else {
            let ask = st.wifi_ask.is_some() as u8 as f32 * 46.0;
            ui.out.body = Some((a, others as f32 * 48.0 + ask));
        }
    }
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    head(ui, &mut a, "Bluetooth", st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, Some(g::ADD), tr("Devices"), Kind::Normal, Act::Url("ms-settings:bluetooth".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::BLUETOOTH, tr("Bluetooth is off"), "");
    } else if st.net.devices.is_empty() {
        ui.empty(a, g::BLUETOOTH, tr("No paired devices"), "");
    } else {
        ui.out.body = Some((a, st.net.devices.len() as f32 * 48.0));
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let mut r = a.cut_top(64.0);
        a.cut_top(12.0);
        ui.card(r);
        r = r.inset(16.0, 0.0);
        let ring = r.cut_left(44.0);
        let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
        ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
        r.cut_left(12.0);
        ui.text(&smooth_core::i18n::percent(b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
        let sub = if b.charging {
            tr("Charging").to_string()
        } else if b.plugged {
            tr("Plugged in").to_string()
        } else {
            b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &smooth_core::i18n::span(m as i64 * 60)))
        };
        ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
    }
    if let Some(m) = st.mode {
        ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
        a.cut_top(12.0);
    }
    ui.text(tr("Plan"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    for p in &st.plans {
        let r = a.cut_top(42.0).inset(0.0, 2.0);
        choice(ui, r, &p.name, p.active, Act::Plan(p.id));
    }
    a.cut_top(8.0);
    ui.button(a.cut_top(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
}

fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.22) } else { c.card });
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Tray => {
            for i in tray(st) {
                let r = a.cut_top(46.0).inset(0.0, 2.0);
                let key = st.tray[i].pin_key.clone();
                let label = tray_label(st, i);
                let on = st.cfg.bar.tray_pins.contains(&key);
                ui.p.fill(r, 13.0, c.card);
                ui.toggle(r, 12.0, 13.0, on, &label, toggle_pin(key));
                let mut row = r.inset(12.0, 0.0);
                ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
                row.cut_left(10.0);
                row.cut_right(54.0);
                ui.text(&label, row, 13.0, 500, c.text);
            }
        }
        Quick::Edit => {
            let enabled = &st.cfg.bar.quick;
            let ordered: Vec<(QuickTile, bool)> = enabled
                .iter()
                .copied()
                .map(|t| (t, true))
                .chain(QuickTile::ALL.iter().copied().filter(|t| !enabled.contains(t)).map(|t| (t, false)))
                .collect();
            let count = enabled.len();
            for (idx, (tile, on)) in ordered.into_iter().enumerate() {
                let mut r = a.cut_top(46.0).inset(0.0, 2.0);
                let (glyph, label, _, _) = tile_spec(st, c.dark, tile);
                ui.p.fill(r, 13.0, c.card);
                let toggle_r = r.cut_right(62.0);
                ui.toggle(toggle_r, 12.0, 13.0, on, label, Act::Set(Rc::new(move |cfg| cfg.bar.toggle_quick(tile))));
                if on && count > 1 {
                    if idx + 1 < count {
                        ui.icon_button(r.cut_right(28.0).center(26.0, 26.0), g::DOWN, tr("Move down"), Act::Set(Rc::new(move |cfg| cfg.bar.move_quick(tile, 1))));
                    }
                    if idx > 0 {
                        ui.icon_button(r.cut_right(28.0).center(26.0, 26.0), g::UP, tr("Move up"), Act::Set(Rc::new(move |cfg| cfg.bar.move_quick(tile, -1))));
                    }
                }
                let mut row = r.inset(12.0, 0.0);
                ui.p.icon(glyph, row.cut_left(22.0), 15.0, if on { c.accent } else { c.dim });
                row.cut_left(10.0);
                ui.text(label, row, 13.0, 500, c.text);
            }
        }
        Quick::Wifi => {
            for w in st.net.networks.iter().filter(|n| !n.connected) {
                let mut r = a.cut_top(48.0).inset(0.0, 2.0);
                let ask = w.secure && !w.known;
                let act = Act::Connect(w.ssid.clone(), ask);
                let lbl = tr("Connect");
                let bw = ui.p.measure(lbl, 13.0, 600).ceil() + 24.0;
                ui.button(r.cut_right(bw).center(bw, 28.0), None, lbl, Kind::Normal, act.clone());
                r.cut_right(6.0);
                ui.spot(r, &w.ssid, 12.0, act).role = Role::Radio(false);
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, c.text);
                r.cut_left(12.0);
                if w.secure {
                    ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
                }
                if st.net.failed.as_deref() == Some(&w.ssid) {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(tr("Could not connect"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.warn);
                } else {
                    ui.text(&w.ssid, r, 13.0, 400, c.text);
                }
                if st.wifi_ask.as_deref() == Some(&w.ssid) {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                    f.cut_right(8.0);
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                }
            }
        }
        Quick::Bluetooth => {
            for d in &st.net.devices {
                let mut r = a.cut_top(48.0).inset(0.0, 2.0);
                let act = Act::BluetoothToggle(d.id.clone());
                let lbl = if d.connected { tr("Disconnect") } else { tr("Connect") };
                let bw = ui.p.measure(lbl, 13.0, 600).ceil() + 24.0;
                ui.button(r.cut_right(bw).center(bw, 28.0), None, lbl, if d.connected { Kind::Quiet } else { Kind::Normal }, act.clone());
                r.cut_right(6.0);
                if let Some(b) = d.battery {
                    ui.right(&smooth_core::i18n::percent(b), r.cut_right(44.0), 12.5, 600, c.dim);
                }
                ui.spot(r, &d.name, 12.0, act).role = Role::Toggle(d.connected);
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::BLUETOOTH, r.cut_left(20.0), 15.0, if d.connected { c.accent } else { c.dim });
                r.cut_left(12.0);
                ui.text(&d.name, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                ui.text(if d.connected { tr("Connected") } else { tr("Paired") }, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
            }
        }
        Quick::Sound => {
            ui.text(tr("Play through"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            for d in &st.sound.devices {
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                choice(ui, r, &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
            }
            a.cut_top(12.0);
            let mut mh = a.cut_top(28.0).inset(4.0, 0.0);
            let mic_on = !st.sound.mic_muted && !st.sound.mic_devices.is_empty();
            ui.icon_button(mh.cut_right(28.0), if mic_on { g::MIC } else { g::MUTE }, tr("Microphone"), Act::MicMute(!st.sound.mic_muted)).role = Role::Toggle(!st.sound.mic_muted);
            ui.text(tr("Microphone"), mh, 12.5, 600, c.dim);
            let mut mr = a.cut_top(52.0);
            ui.slider(mr.cut_top(34.0), if st.sound.mic_muted { 0.0 } else { st.sound.mic_volume }, Some(if mic_on { g::MIC } else { g::MUTE }), tr("Microphone"), Slide::MicVolume);
            let meter = mr.cut_top(6.0).inset(6.0, 0.0);
            ui.p.fill(meter, 3.0, c.track);
            if st.sound.mic_level > 0.01 {
                ui.p.fill(rect(meter.x, meter.y, meter.w * st.sound.mic_level.clamp(0.0, 1.0), meter.h), 3.0, c.good);
            }
            for d in &st.sound.mic_devices {
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                choice(ui, r, &d.name, d.id == st.sound.mic_device, Act::MicDevice(d.id.clone()));
            }
            a.cut_top(12.0);
            ui.text(tr("Apps"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            a.cut_top(4.0);
            sessions(ui, a);
        }
        Quick::Main if st.mixer => sessions(ui, a),
        Quick::Main => shortcuts(ui, a),
        _ => {}
    }
}

fn session_height(st: &State) -> f32 {
    st.sound.sessions.len().max(1) as f32 * 56.0
}

fn sessions(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    for s in &st.sound.sessions {
        let mut r = a.cut_top(56.0).inset(4.0, 2.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let mut top = r.cut_top(24.0);
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, c.dim);
        if st.sound.devices.len() > 1 {
            let cur_i = st.sound.devices.iter().position(|d| d.id == st.sound.device).unwrap_or(0);
            let next_d = &st.sound.devices[(cur_i + 1) % st.sound.devices.len()];
            let btn = top.cut_right(24.0);
            let sp = ui.icon_button(btn, if next_d.headphones { g::HEADPHONES } else { g::SPEAKER }, &next_d.name, Act::SessionDevice(s.exe.clone(), next_d.id.clone()));
            sp.tip = Some(next_d.name.clone());
        }
        ui.text(&name, top, 12.5, 600, c.text);
        let line = r.cut_top(18.0);
        let v = if s.muted { 0.0 } else { s.volume };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
        ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.accent.mix(c.text, 0.35));
        let s = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_keeps_volume_and_tray_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let closed = size(&st, ctx, Quick::Main);
        st.mixer = true;
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 56.0);
        st.sound.sessions = vec![smooth_platform::audio::Session { exe: String::new(), volume: 0.5, muted: false, playing: true }; 10];
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 560.0);
    }

    #[test]
    fn quick_tiles_can_be_toggled_and_reordered() {
        let mut bar = Bar::default();
        assert_eq!(bar.quick.len(), 12);
        assert!(bar.quick.contains(&QuickTile::Airplane));
        bar.toggle_quick(QuickTile::Airplane);
        assert!(!bar.quick.contains(&QuickTile::Airplane));
        bar.toggle_quick(QuickTile::Airplane);
        assert_eq!(bar.quick.last(), Some(&QuickTile::Airplane));
        bar.move_quick(QuickTile::Airplane, -1);
        assert_eq!(bar.quick[bar.quick.len() - 2], QuickTile::Airplane);
    }
}
