//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::agents::Phase;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, Count, Detail, DiskShows, Island};
use smooth_core::date::{countdown, minutes, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{plural, span, tr, weekday_short};
use smooth_core::{rect, Rect};

pub const H: f32 = 40.0;
pub const PILL_H: f32 = 46.0;
pub const SLOT: f32 = 42.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 34.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right (or top to bottom on Left/Right edges). Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
    vertical: bool,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = if self.vertical { rect(0.0, self.x, self.h, w) } else { rect(self.x, 0.0, w, self.h) };
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        if self.vertical {
            self.add(22.0, |ui, r| ui.center(s, r, (size - 1.5).max(10.0), weight, col));
            return;
        }
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

pub fn bar_height(st: &State) -> f32 {
    if st.cfg.look.pill_height >= 32.0 {
        st.cfg.look.pill_height.clamp(32.0, 68.0)
    } else {
        H
    }
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let vertical = st.cfg.bar.edge.vertical();
    let h = if i == Island::Pill { pill_height(st) } else { bar_height(st) };
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h, vertical };
    let pad = if !vertical && st.cfg.look.pill_width >= 80.0 && !matches!(i, Island::Pill | Island::Apps | Island::ShowDesktop | Island::Settings) {
        ((st.cfg.look.pill_width.clamp(80.0, 360.0) - 80.0) * 0.12).round()
    } else {
        0.0
    };
    if pad > 0.0 {
        f.gap(pad);
    }
    island(&mut f, st, ctx, i);
    if pad > 0.0 {
        f.gap(pad);
    }
    if vertical { (h, f.x.ceil()) } else { (f.x.ceil(), h) }
}
/// Height of the pill while it just rests (or shows a toast, which grows from this rest).
pub fn pill_rest_height(st: &State) -> f32 {
    if st.cfg.look.pill_height >= 32.0 {
        return st.cfg.look.pill_height.clamp(32.0, 68.0);
    }
    if st.cfg.look.pill_density == smooth_core::config::PillDensity::Compact {
        40.0
    } else {
        PILL_H
    }
}
pub fn pill_height(st: &State) -> f32 {
    let compact = st.cfg.look.pill_density == smooth_core::config::PillDensity::Compact;
    match st.pill() {
        Pill::Toast => {
            if compact {
                56.0
            } else {
                62.0
            }
        }
        _ => pill_rest_height(st),
    }
}
pub fn clock_with_seconds(base: String, s: i64) -> String {
    if let Some(i) = base.rfind(' ') {
        let (t, suf) = base.split_at(i);
        format!("{t}:{s:02}{suf}")
    } else {
        format!("{base}:{s:02}")
    }
}
pub fn clock_text(st: &State) -> String {
    let base = st.clock(minutes(st.now));
    if st.cfg.general.clock_seconds {
        clock_with_seconds(base, st.now.rem_euclid(60))
    } else {
        base
    }
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let vertical = st.cfg.bar.edge.vertical();
    let thick = if vertical { ui.p.area().w } else { h };
    let sh = ui.p.shared();
    if let Some(whole) = whole(st, i) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, a.h.min(a.w) / 2.0, whole.1);
        s.alt = Act::Open(What::Menu(Menu::Bar(Some(i))));
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = match i {
            Island::Ai if st.cfg.ai.detail == Detail::Rings => Some(s.detail.clone()),
            Island::ShowDesktop | Island::Settings => Some(s.label.clone()),
            _ => None,
        };
    } else if !vertical && ui.p.area().w <= thick + 6.0 {
        let a = ui.p.area();
        let (lbl, act) = match i {
            Island::Status => (tr("Quick settings"), Act::Toggle(What::Quick(Quick::Main))),
            Island::Apps => (tr("Apps"), Act::Toggle(What::Start)),
            Island::Tray => (tr("Tray icons"), Act::Toggle(What::Quick(Quick::Tray))),
            Island::Desktops => ("Desktops", Act::ShowDesktop),
            Island::Folders => (tr("Favorite folders"), Act::Toggle(What::Start)),
            _ => ("", Act::None),
        };
        let s = ui.spot(a, lbl, a.h / 2.0, act);
        s.alt = Act::Open(What::Menu(Menu::Bar(Some(i))));
        s.tip = Some(lbl.to_owned());
    }
    if !vertical && ui.p.area().w <= thick + 1.0 && !matches!(i, Island::ShowDesktop | Island::Settings | Island::Ai) {
        let glyph = match i {
            Island::Status => g::WIFI[4],
            Island::Clock => g::CALENDAR,
            Island::Pill => g::HOME,
            Island::Apps => g::APPS,
            Island::Memory => g::MEMORY,
            Island::Cpu => g::CPU,
            Island::Disk => g::DISK,
            Island::Network => g::NETWORK,
            Island::Github => g::CODE,
            Island::ScreenTime => g::CLOCK,
            Island::Wallpaper => g::PICTURE,
            Island::Tray => g::PIN,
            Island::Desktops => g::SCREEN,
            Island::Folders => g::FOLDER,
            _ => g::APPS,
        };
        ui.p.icon(glyph, ui.p.area(), 16.0, c.text);
        return;
    }
    let pad = if !vertical && st.cfg.look.pill_width >= 80.0 && !matches!(i, Island::Pill | Island::Apps | Island::ShowDesktop | Island::Settings) {
        ((st.cfg.look.pill_width.clamp(80.0, 360.0) - 80.0) * 0.12).round()
    } else {
        0.0
    };
    island(&mut Flow { ui: Some(ui), sh, c, x: pad, h: thick, vertical }, st, ctx, i);
    if i == Island::Pill && st.pill() == Pill::Media {
        if let Some(t) = &st.track {
            if t.duration > 0.0 {
                let a = ui.p.area();
                let col = music_color(st);
                let progress = (t.now() / t.duration).clamp(0.0, 1.0) as f32;
                ui.p.progress_border(a, a.h.min(a.w) * 0.5, 2.2, progress, col, col.alpha(0.18));
            }
        }
    }
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => s.disks.first().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{}: {}", d.letter, tr("{} free").replace("{}", &bytes(d.free))),
            DiskShows::Activity => format!("{}: {}", d.letter, tr("{} active").replace("{}", &percent(d.busy))),
        }),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Clock => format!("{}, {}", smooth_core::i18n::long_date(Date::of(st.now)), clock_text(st)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        _ => String::new(),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                    },
                )
            }
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(What::Home)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Clock => Some(("Date & time".into(), Act::Toggle(What::Clock))),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::ShowDesktop => Some((super::settings::island_name(i).into(), Act::ShowDesktop)),
        Island::Settings => Some((tr("Smooth settings").into(), Act::Toggle(What::Settings(Page::General)))),
        Island::Status | Island::Apps | Island::Tray | Island::Desktops | Island::Folders => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    smooth_core::i18n::percent((v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}{}", bytes(v as u64), tr("/s"))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

/// Draws a modern iOS-style rounded battery capsule with inner level bar, terminal nub, and charging bolt.
pub fn draw_ios_battery(ui: &mut Ui, r: Rect, b: &smooth_platform::power::Battery, c: Palette) {
    let body = rect(r.cx() - 11.5, r.cy() - 6.0, 20.5, 12.0);
    let border_col = if b.plugged {
        c.good.alpha(0.75)
    } else if b.percent <= 10 {
        c.bad.alpha(0.85)
    } else {
        c.text.alpha(0.55)
    };
    ui.p.stroke(body, 3.8, 1.25, border_col);
    ui.p.fill(rect(body.right() + 1.2, body.cy() - 2.2, 2.0, 4.4), 1.0, border_col);
    let inner = body.inset(2.1, 2.1);
    let frac = (b.percent as f32 / 100.0).clamp(0.0, 1.0);
    let fill_w = if b.percent == 0 { 0.0 } else { (inner.w * frac).max(2.2) };
    let fill_col = if b.plugged {
        c.good
    } else if b.saver || b.percent <= 20 {
        if b.percent <= 10 { c.bad } else { c.warn }
    } else {
        c.text
    };
    if fill_w > 0.0 {
        ui.p.fill(rect(inner.x, inner.y, fill_w, inner.h), 2.0, fill_col);
    }
    if b.plugged {
        ui.p.icon(g::BOLT, body, 8.5, if b.percent >= 45 { Color::from_hsl(140.0, 0.2, 0.08) } else { c.text });
    }
}

fn pinned_tray(st: &State) -> impl Iterator<Item = usize> + '_ {
    st.cfg.bar.tray_pins.iter().filter_map(|key| st.tray.iter().position(|t| t.available() && t.pin_key == *key))
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = ((ctx.w * 0.18 / 32.0) as usize).max(2);
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    f.gap(5.0);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    if visible < pins.len() {
        f.add(36.0, |ui, r| {
            let q = r.center(36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), 11.0, Act::Open(What::Quick(Quick::Main)));
        });
    }
    f.gap(5.0);
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill => {
            if f.vertical {
                f.add(52.0, |ui, r| {
                    let col = match st.pill() {
                        Pill::Media => c.accent,
                        Pill::Timer | Pill::Code => c.good,
                        Pill::Toast => c.warn,
                        _ => c.accent,
                    };
                    ui.p.circle(r.cx(), r.cy(), 5.0, col);
                });
                return;
            }
            if st.cfg.look.pill_width >= 80.0 && st.pill() != Pill::Media {
                let target = st.cfg.look.pill_width.clamp(80.0, 360.0);
                let mut probe = Flow { ui: None, sh: f.sh, c: f.c, x: 0.0, h: f.h, vertical: false };
                pill(&mut probe, st);
                let pad = ((target - probe.x).max(0.0)) / 2.0;
                f.gap(pad);
                pill(f, st);
                f.gap(pad);
                return;
            }
            return pill(f, st);
        }
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Desktops => return desktops(f, st),
        Island::Folders => return folders(f, st),
        Island::ShowDesktop => return f.add(bar_height(st), |ui, r| ui.p.icon(g::SCREEN, r, 18.0, c.text)),
        Island::Settings => return f.add(bar_height(st), |ui, r| ui.p.icon(g::SETTINGS, r, 18.0, c.text)),
        Island::Status => {
            if f.vertical {
                f.gap(6.0);
                let chunk_v = |f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                    let from = f.x;
                    f.gap(4.0);
                    draw(f);
                    f.gap(4.0);
                    let r = rect(4.0, from, f.h - 8.0, f.x - from);
                    if let Some(ui) = &mut f.ui {
                        let s = ui.spot(r, label, 14.0, act);
                        s.alt = Act::Open(What::Menu(Menu::Bar(Some(Island::Status))));
                        s.detail = detail;
                    }
                };
                if st.cfg.bar.status_wifi {
                    chunk_v(f, tr("Quick settings"), st.net.name.clone(), Act::Toggle(What::Quick(Quick::Main)), &mut |f| {
                        f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
                        f.gap(4.0);
                        f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
                        if st.cfg.bar.status_battery {
                            if let Some(b) = &st.battery {
                                f.gap(4.0);
                                f.add(25.0, |ui, r| draw_ios_battery(ui, r, b, c));
                            }
                        }
                    });
                }
                f.gap(6.0);
                return;
            }
            f.gap(6.0);
            let chunk = |f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                let from = f.x;
                // The clickable area goes under what is drawn, so reserve it first.
                f.gap(9.0);
                draw(f);
                f.gap(9.0);
                let r = rect(from, 4.0, f.x - from, f.h - 8.0);
                if let Some(ui) = &mut f.ui {
                    let s = ui.spot(r, label, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::Bar(Some(Island::Status))));
                    s.detail = detail;
                }
            };
            if st.cfg.bar.status_weather {
                if let Some(w) = &st.weather {
                    chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), &mut |f| {
                        f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                        f.gap(5.0);
                        f.text(&degrees(st, w.temp), 13.0, 600, c.text);
                    });
                }
            }
            let now = format!("{}, {}", if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, percent(st.sound.volume));
            chunk(f, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), &mut |f| {
                if !st.in_use.microphone.is_empty() {
                    f.icon(g::MIC, 13.0, c.warn);
                    f.gap(7.0);
                }
                if !st.in_use.camera.is_empty() {
                    f.icon(g::CAMERA, 13.0, c.good);
                    f.gap(7.0);
                }
                if st.cfg.bar.status_wifi {
                    f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
                    f.gap(8.0);
                }
                f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
                if st.cfg.bar.status_battery {
                    if let Some(b) = &st.battery {
                        f.gap(8.0);
                        f.add(26.0, |ui, r| draw_ios_battery(ui, r, b, c));
                        f.gap(4.0);
                        f.sized(&smooth_core::i18n::percent(b.percent), "88%", 12.5, 400, c.dim);
                    }
                }
            });
            f.gap(6.0);
            return;
        }
        Island::Clock => {
            let clock_txt = clock_text(st);
            if f.vertical {
                f.gap(8.0);
                if !st.downloads.is_empty() {
                    let (rec, tot) = st.downloads.iter().fold((0u64, 0u64), |(r, t), d| (r + d.received, t + d.total));
                    let frac = if tot > 0 { (rec as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.35 };
                    f.add(24.0, |ui, r| {
                        ui.p.ring(r.cx(), r.cy(), 10.0, 2.5, frac, c.accent, c.track);
                        ui.p.icon(g::DOWNLOAD, r, 10.5, c.accent);
                    });
                    f.gap(4.0);
                } else if let Some(t) = &st.timer {
                    let left = t.left().as_secs_f32();
                    f.add(24.0, |ui, r| {
                        ui.p.ring(r.cx(), r.cy(), 10.0, 2.5, left / t.total.max(1) as f32, c.accent, c.track);
                        ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 10.0, c.dim);
                    });
                    f.gap(4.0);
                }
                f.text(&clock_txt, 11.5, 600, c.text);
                f.gap(8.0);
                return;
            }
            let sample = if st.cfg.general.clock_seconds { clock_with_seconds(st.clock(20 * 60), 88) } else { st.clock(20 * 60) };
            f.gap(12.0);
            if !st.downloads.is_empty() {
                let (rec, tot) = st.downloads.iter().fold((0u64, 0u64), |(r, t), d| (r + d.received, t + d.total));
                let spd: f64 = st.downloads.iter().map(|d| d.speed).sum();
                let frac = if tot > 0 { (rec as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.35 };
                f.add(24.0, |ui, r| {
                    ui.p.ring(r.cx(), r.cy(), 10.5, 2.5, frac, c.accent, c.track);
                    ui.p.icon(g::DOWNLOAD, r, 11.0, c.accent);
                });
                if spd > 0.0 {
                    f.gap(6.0);
                    f.text(&format!("{}/s", bytes(spd as u64)), 12.5, 600, c.accent);
                }
                f.gap(10.0);
            } else if let Some(t) = &st.timer {
                let left = t.left().as_secs_f32();
                f.add(24.0, |ui, r| {
                    ui.p.ring(r.cx(), r.cy(), 10.0, 2.5, left / t.total.max(1) as f32, c.accent, c.track);
                    ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 10.0, c.dim);
                });
                f.gap(6.0);
                f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 13.0, 600, c.accent);
                f.gap(10.0);
            } else if let Some((start, title)) = st.next_event() {
                let mins = ((start - st.now) / 60).max(0);
                f.icon(g::CALENDAR, 13.0, c.accent);
                f.gap(5.0);
                let label = if mins > 0 { format!("{title} · {mins}m") } else { title.to_owned() };
                f.text(&label, 12.5, 500, c.text);
                f.gap(10.0);
            }
            f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.0, 400, c.dim);
            f.gap(7.0);
            f.sized(&clock_txt, &sample, 13.5, 600, c.text);
            f.gap(12.0);
            return;
        }
        _ => {}
    }
    if f.vertical {
        let glyph = match i {
            Island::Memory => g::MEMORY,
            Island::Cpu => g::CPU,
            Island::Disk => g::DISK,
            Island::Network => g::NETWORK,
            Island::Ai => g::CODE,
            Island::Github => g::GLOBE,
            Island::ScreenTime => g::CLOCK,
            Island::Wallpaper => g::PICTURE,
            _ => g::INFO,
        };
        f.add(H, |ui, r| ui.p.icon(glyph, r, 16.0, c.text));
        return;
    }
    f.gap(10.0);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(6.0);
            f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, 15.0, c.dim);
            f.gap(7.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(8.0);
            f.add(52.0, |ui, r| {
                let mut h: Vec<f32> = st.cpu.iter().copied().collect();
                while h.len() < 30 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h[h.len() - 30..], 1.6, load_color(&c, v), true);
            });
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    gauge(f, v, g::DISK);
                    f.gap(8.0);
                    f.text(&bytes(d.free), 13.0, 600, c.text);
                    f.gap(5.0);
                    f.text(tr("free"), 12.5, 400, c.dim);
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), "88%", 13.0, 600, c.text);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x = (f.h - 24.0) / 2.0;
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 24.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            f.x = 5.0;
            f.add(74.0, |ui, r| {
                let r = r.inset(0.0, 5.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(14.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let icon = st.cfg.bar.icon_size;
    let slot = SLOT + st.cfg.bar.icon_spacing.clamp(0.0, 16.0);
    f.gap(5.0);
    f.add(slot, |ui, r| {
        let a = r.center(36.0, 32.0);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), 11.0, Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Power));
        s.pic = Some(START.into());
    });
    enum TrayEntry<'a> {
        Group(&'a smooth_core::config::AppGroup),
        App(&'a smooth_core::tasks::Task),
    }
    let tasks = st.tasks_on(ctx.monitor);
    let mut entries: Vec<(usize, TrayEntry<'_>)> = Vec::new();
    for g in &st.cfg.bar.app_groups {
        let key = format!("group:{}", g.id);
        let pos = st.order.iter().position(|o| o == &key).unwrap_or(0);
        entries.push((pos, TrayEntry::Group(g)));
    }
    for t in &tasks {
        if st.cfg.bar.app_group_for(&t.id).is_none() || !t.windows.is_empty() {
            let pos = st.order.iter().position(|o| o == &t.id).unwrap_or(usize::MAX);
            entries.push((pos, TrayEntry::App(t)));
        }
    }
    entries.sort_by_key(|(pos, _)| *pos);
    let n = entries.len().min(ctx.apps);
    for (_, entry) in &entries[..n] {
        match entry {
            TrayEntry::Group(g) => {
                f.add(slot, |ui, r| {
                    let drag_key = format!("group:{}", g.id);
                    let targeted = st.drag_group_target.as_deref() == Some(drag_key.as_str());
                    let s = ui.spot(r.center(38.0, 34.0), &g.name, 11.0, Act::Toggle(What::AppGroup(g.id.clone())));
                    s.glow = None;
                    s.alt = Act::Open(What::Menu(Menu::AppGroup(g.id.clone())));
                    s.tip = Some(g.name.clone());
                    s.drag = Some(drag_key.clone());
                    s.pic = s.drag.clone();
                    let box_r = r.center(32.0, 30.0);
                    let bg = if targeted { c.accent.alpha(0.32) } else { smooth_core::color::Color::BLACK.alpha(0.45) };
                    let rim = if targeted { c.accent } else { smooth_core::color::Color::WHITE.alpha(0.10) };
                    let mut items = Vec::with_capacity(4);
                    for app_id in g.apps.iter().take(4) {
                        let key = st.cfg.bar.icons.get(app_id).unwrap_or(app_id);
                        let draw = match ui.st.icon(key) {
                            Some(b) => Drawn::Icon(b, 1.0),
                            None => Drawn::Letter(st.app_name(app_id)),
                        };
                        items.push(draw);
                    }
                    ui.out.sprites.push(Sprite { key: drag_key, r: box_r, draw: Drawn::Folder(bg, rim, items), magnify: true });
                    let any_open = st.tasks.iter().any(|t| g.apps.iter().any(|a| a == &t.id) && !t.windows.is_empty());
                    let any_active = st.tasks.iter().any(|t| g.apps.iter().any(|a| a == &t.id) && t.windows.contains(&st.active));
                    if any_open {
                        let col = if any_active { c.accent } else { c.faint };
                        let w = if any_active { 14.0 } else { 5.0 };
                        ui.out.sprites.push(Sprite { key: format!("gdot:{}", g.id), r: rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), draw: Drawn::Dot(col), magnify: false });
                    }
                });
            }
            TrayEntry::App(t) => {
                f.add(slot, |ui, r| {
                    let name = st.app_name(&t.id);
                    let on = t.windows.contains(&st.active);
                    let alert = st.alert(t);
                    let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows")) };
                    let s = ui.spot(r.center(38.0, 34.0), &format!("{name}{open}"), 11.0, Act::App(t.id.clone()));
                    s.glow = None;
                    s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
                    s.tip = Some(name.clone());
                    s.drag = Some(t.id.clone());
                    s.pic = s.drag.clone();
                    let icon = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
                    let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
                    let draw = match ui.st.icon(key) {
                        Some(b) => Drawn::Icon(b, 1.0),
                        None => Drawn::Letter(name),
                    };
                    if st.drag_group_target.as_deref() == Some(t.id.as_str()) {
                        let hr = r.center(36.0, 34.0);
                        ui.p.fill(hr, 10.0, c.accent.alpha(0.24));
                        ui.p.stroke(hr, 10.0, 1.5, c.accent);
                    }
                    if st.drag_hover_app.as_deref() == Some(t.id.as_str()) {
                        let p = st.drag_hover_at.map_or(0.0, |at| (at.elapsed().as_secs_f32() / 0.45).clamp(0.0, 1.0));
                        ui.p.ring(r.cx(), r.cy(), 17.0, 2.5, p, c.accent, c.accent.alpha(0.22));
                    }
                    ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
                    if !t.windows.is_empty() {
                        let col = if alert {
                            c.warn
                        } else if on {
                            c.accent
                        } else {
                            c.faint
                        };
                        match st.cfg.bar.indicator {
                            smooth_core::config::IndicatorStyle::None => {}
                            smooth_core::config::IndicatorStyle::Dot => {
                                let w = if on { 16.0 } else if t.windows.len() > 1 { 9.0 } else { 4.0 };
                                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), draw: Drawn::Dot(col), magnify: false });
                            }
                            smooth_core::config::IndicatorStyle::Pill => {
                                let w = if on { 22.0 } else { 10.0 };
                                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 7.0, w, 4.0), draw: Drawn::Dot(col), magnify: false });
                            }
                            smooth_core::config::IndicatorStyle::Underline => {
                                let w = if on { 26.0 } else { 14.0 };
                                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 4.5, w, 2.2), draw: Drawn::Dot(col), magnify: false });
                            }
                            smooth_core::config::IndicatorStyle::Glow => {
                                if on || alert {
                                    ui.p.fill(r.center(36.0, 34.0), 12.0, col.alpha(0.18));
                                }
                                let w = if on { 16.0 } else { 6.0 };
                                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), draw: Drawn::Dot(col), magnify: false });
                            }
                        }
                    }
                });
            }
        }
    }
    if n < entries.len() {
        f.add(SLOT, |ui, r| {
            let alert = entries[n..].iter().any(|(_, e)| match e {
                TrayEntry::App(t) => st.alert(t),
                TrayEntry::Group(_) => false,
            });
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            ui.spot(r.center(36.0, 32.0), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    f.gap(5.0);
}

fn desktops(f: &mut Flow, st: &State) {
    let c = f.c;
    f.gap(6.0);
    for (i, d) in st.desktops.iter().enumerate() {
        let lbl = format!("{}", i + 1);
        f.add(26.0, |ui, r| {
            let q = r.center(22.0, 22.0);
            if d.current {
                ui.p.fill(q, 11.0, c.accent);
                ui.center(&lbl, q, 11.5, 600, c.on_accent);
            } else {
                ui.p.fill(q, 11.0, c.card);
                ui.center(&lbl, q, 11.5, 500, c.dim);
            }
            let s = ui.spot(q, &d.name, 11.0, Act::SwitchDesktop(i));
            s.tip = Some(d.name.clone());
        });
    }
    f.add(24.0, |ui, r| {
        let q = r.center(22.0, 22.0);
        ui.p.icon(g::ADD, q, 11.0, c.dim);
        ui.spot(q, tr("New desktop"), 11.0, Act::NewDesktop).tip = Some(tr("New desktop").into());
    });
    f.gap(6.0);
}
fn folders(f: &mut Flow, st: &State) {
    let c = f.c;
    let slot = st.cfg.bar.icon_size + 12.0 + st.cfg.bar.icon_spacing;
    let icon = st.cfg.bar.icon_size;
    f.gap(5.0);
    for path in &st.cfg.bar.folders {
        let name = std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| path.clone());
        let low = name.to_ascii_lowercase();
        let open_win = st.wins.iter().find(|w| {
            let t = w.title.to_ascii_lowercase();
            let is_explorer = w.exe.to_ascii_lowercase().ends_with("explorer.exe")
                || w.aumid.eq_ignore_ascii_case("Microsoft.Windows.Explorer");
            is_explorer && (t == low || t.starts_with(&format!("{low} - ")) || t.starts_with(&format!("{low} and ")))
        });
        f.add(slot, |ui, r| {
            let q = r.inset(1.0, 2.0);
            let s = ui.spot(q, &name, 12.0, Act::ToggleFolder(path.clone()));
            s.glow = None;
            s.alt = Act::Open(What::Menu(Menu::Folder(path.clone())));
            s.tip = Some(name.clone());
            s.drag = Some(path.clone());
            s.pic = s.drag.clone();
            let icon_r = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
            let draw = match ui.st.icon(path) {
                Some(b) => Drawn::Icon(b, 1.0),
                None => Drawn::Letter(name.clone()),
            };
            ui.out.sprites.push(Sprite { key: path.clone(), r: icon_r, draw, magnify: true });
            if let Some(w) = open_win {
                let on = w.hwnd == st.active;
                let col = if on { c.accent } else { c.faint };
                let dw = if on { 16.0 } else { 5.0 };
                ui.out.sprites.push(Sprite {
                    key: format!("fdot:{path}"),
                    r: rect(r.cx() - dw / 2.0, r.bottom() - 5.5, dw, 3.2),
                    draw: Drawn::Dot(col),
                    magnify: false,
                });
            }
        });
    }
    f.add(28.0, |ui, r| {
        let q = r.center(24.0, 24.0);
        ui.p.icon(g::ADD, q, 12.0, c.dim);
        ui.spot(q, tr("Add folder"), 12.0, Act::ChooseFolder).tip = Some(tr("Add folder").into());
    });
    f.gap(4.0);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    let c = st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent);
    if st.cfg.look.monochrome() {
        c.grayscale()
    } else {
        c
    }
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    let h = pill_height(st);
    Some(rect(SHOT_GAP, (h - SHOT_H) / 2.0, w, SHOT_H))
}

fn pill(f: &mut Flow, st: &State) {
    let c = f.c;
    match st.pill() {
        Pill::Idle => {
            use smooth_core::config::PillIdle;
            match st.cfg.home.pill_idle {
                PillIdle::Minimal => {
                    f.gap(16.0);
                    f.add(10.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 4.5, c.accent));
                    f.gap(16.0);
                }
                PillIdle::Clock => {
                    f.gap(18.0);
                    f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
                    f.gap(9.0);
                    f.text(&clock_text(st), 13.5, 600, c.text);
                    f.gap(20.0);
                }
                PillIdle::Event => {
                    f.gap(18.0);
                    f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
                    f.gap(9.0);
                    let txt = st.own.first().map_or_else(|| greeting(st), |e| e.title.clone());
                    f.text(&txt, 13.5, 600, c.text);
                    f.gap(20.0);
                }
                PillIdle::Greeting => {
                    f.gap(18.0);
                    f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
                    f.gap(9.0);
                    f.text(&greeting(st), 13.5, 600, c.text);
                    f.gap(20.0);
                }
            }
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you"),
                _ => plural(n, "agent at work", "agents at work"),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                ui.text(&title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(doing(a.phase), rect(r.x, 23.0, r.w, 16.0), 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            use smooth_platform::media::Cmd;
            let slide = st.media_slide();
            let dx = slide.map_or(0.0, |(dir, e)| (1.0 - e) * 18.0 * dir as f32);
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 9.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            let btn_w = 28.0;
            let controls = btn_w * 3.0;
            let w = f.sh.measure(&t.title, 13.0, 600, None).0.max(controls).ceil() + 2.0;
            let shown = w.clamp(controls, 136.0);
            f.add(shown, |ui, r| {
                let split = (r.h * 0.48).round();
                let top = rect(r.x, r.y, r.w, split);
                let bottom = rect(r.x, r.y + split - 1.0, r.w, r.h - split + 1.0);
                ui.p.clip(top);
                let full = ui.p.measure(&t.title, 13.0, 600);
                let shifted = rect(top.x + dx, top.y, top.w, top.h);
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if full > top.w && st.cfg.look.marquee && st.look.animations && slide.is_none() {
                    ui.out.marquee = Some((shifted, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, shifted, style);
                }
                ui.p.unclip();

                // Centered, enlarged transport controls under the title.
                let h = bottom.h.max(22.0);
                let y = bottom.cy() - h / 2.0;
                let start_x = r.x + ((r.w - controls) * 0.5).max(0.0);
                let btn = |ui: &mut Ui, x: f32, glyph: char, size: f32, label: &str, col: Color, act: Act| {
                    let r = rect(x, y, btn_w, h);
                    ui.p.icon(glyph, r, size, col);
                    ui.spot(r, label, 8.0, act);
                };
                if t.can_prev {
                    btn(ui, start_x, g::PREV, 14.5, tr("Previous"), c.dim, Act::Media(Cmd::Prev));
                }
                btn(
                    ui,
                    start_x + btn_w,
                    if t.playing { g::PAUSE } else { g::PLAY },
                    15.5,
                    if t.playing { tr("Pause") } else { tr("Play") },
                    c.text,
                    Act::Media(Cmd::Toggle),
                );
                if t.can_next {
                    btn(ui, start_x + btn_w * 2.0, g::NEXT, 14.5, tr("Next"), c.dim, Act::Media(Cmd::Next));
                }
            });
            f.gap(10.0);
            f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
            f.gap(12.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = &st.toast else { return };
            f.gap(16.0);
            f.add(32.0, |ui, r| match smooth_core::color::Color::parse(&n.body) {
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
                Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
                None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
                None => ui.p.icon(g::BELL, r, 20.0, c.dim),
            });
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            let w = f.sh.measure(&n.title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(r.x, 23.0, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(start, title) => {
            let min = (start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { tr("in {}").replace("{}", &format!("{min} {}", tr("min"))) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&tr("Code from {}").replace("{}", &k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn show_desktop_is_a_button_without_a_panel() {
        use super::*;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let st = State::new(Default::default(), look);
        assert!(matches!(whole(&st, Island::ShowDesktop), Some((_, Act::ShowDesktop))));
    }

    #[test]
    fn settings_island_toggles_settings() {
        use super::*;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let st = State::new(Default::default(), look);
        assert!(matches!(whole(&st, Island::Settings), Some((_, Act::Toggle(What::Settings(Page::General))))));
    }

    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }

    #[test]
    fn pill_rest_and_toast_heights_follow_density() {
        use super::*;
        use smooth_core::config::PillDensity;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        assert_eq!((pill_rest_height(&st), pill_height(&st)), (46.0, 46.0));
        st.toast = Some(crate::state::Toast {
            note: smooth_platform::notify::Note { id: 0, app: String::new(), aumid: String::new(), title: String::new(), body: String::new(), at: 0, face: None, link: None },
            until: std::time::Instant::now() + std::time::Duration::from_secs(10),
            to: crate::state::To::Sender,
        });
        assert_eq!((pill_rest_height(&st), pill_height(&st)), (46.0, 62.0));
        st.cfg.look.pill_density = PillDensity::Compact;
        assert_eq!((pill_rest_height(&st), pill_height(&st)), (40.0, 56.0));
    }
}
