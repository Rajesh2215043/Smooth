//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top, Left, Right });
impl Edge {
    pub fn vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Surface {
    /// Windows blurs what is behind the window live.
    #[default]
    #[serde(alias = "live")]
    Glass,
    /// The wallpaper is blurred once; cheaper than Glass.
    #[serde(alias = "wallpaper")]
    Frosted,
    /// Apple-style Liquid Glass with specular shine, crisp refraction, and translucent tint.
    LiquidGlass,
    /// An opaque fallback.
    Solid,
}
impl Surface {
    pub const ALL: &'static [Surface] = &[Surface::Glass, Surface::LiquidGlass, Surface::Frosted, Surface::Solid];
}
choice!(Theme { Dark, Light, Auto, Mono });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(PillShape { Capsule, Rounded, Squircle, Compact });
choice!(PillDensity { Comfortable, Compact });
choice!(PillMotion { Fluid, Spring, Quick, Minimal, Off });
choice!(Clock { Auto, H24, H12 });
choice!(IndicatorStyle { Dot, Pill, Underline, Glow, None });
choice!(HoverStyle { Wave, Lift, Magnetic, Flat });
choice!(PillIdle { Greeting, Clock, Event, Minimal });
choice!(ThemePreset { Catppuccin, Nord, RosePine, TokyoNight, Monochrome, Mica });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Clock,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
    Desktops,
    Folders,
    Settings,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Clock,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
        Island::Desktops,
        Island::Folders,
        Island::Settings,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub profiles: AutoProfiles,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub clock_seconds: bool,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    /// `glass` blurs live, `frosted` the wallpaper once, `solid` is opaque. `glass` was the old field name.
    #[serde(alias = "glass")]
    pub surface: Surface,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// 0.35 (very clear) – 1.0 (full surface body).
    pub surface_opacity: f32,
    /// 0.25 – 2.0; 1.0 is the original blur.
    pub blur: f32,
    /// 0 (no rim) – 1.5 (strong edge highlight).
    pub edge_highlight: f32,
    /// Enable Liquid Glass refraction/shine when `surface` is `LiquidGlass`.
    pub liquid_glass: bool,
    /// Liquid Glass intensity multiplier (0.0 – 2.0, 1.0 is default).
    pub liquid_intensity: f32,
    pub shadow: bool,
    /// 0.0 – 2.0, multiplied by the light/dark base shadow.
    pub shadow_strength: f32,
    /// 0.25 – 2.0, scales the shadow's soft reach.
    pub shadow_softness: f32,
    pub pill_shape: PillShape,
    /// 0.25 – 1.25, scales the chosen shape's corner radius everywhere.
    pub corner_roundness: f32,
    pub pill_density: PillDensity,
    pub pill_width: f32,
    pub pill_height: f32,
    pub pill_motion: PillMotion,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub font_file: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
    /// Optional Light/Dark schedule (light_hour, dark_hour).
    pub auto_theme_schedule: Option<(u8, u8)>,
    /// Subtle frosted film-grain overlay (0.0–0.10).
    pub glass_grain: f32,
    pub glass_gradient: bool,
    pub auto_contrast: bool,
    pub island_opacity: BTreeMap<Island, f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub folders: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    /// Tiles shown in Quick settings, in order.
    #[serde(default = "Bar::default_quick")]
    pub quick: Vec<QuickTile>,
    /// Number of tile columns in Quick settings (2, 3, or 4).
    #[serde(default = "Bar::default_quick_columns")]
    pub quick_columns: u8,
    /// Icon-only compact tiles in Quick settings.
    pub quick_compact: bool,
    /// Custom tray icon groups (group name -> pin keys).
    pub tray_groups: BTreeMap<String, Vec<String>>,
    /// Merge all islands into one continuous glass bar.
    pub unified_dock: bool,
    pub island_gap: f32,
    pub edge_margin: f32,
    pub icon_spacing: f32,
    pub indicator: IndicatorStyle,
    pub hover_style: HoverStyle,
    pub status_wifi: bool,
    pub status_battery: bool,
    pub status_weather: bool,
    /// Named folders/groups of apps in the Apps pill.
    pub app_groups: Vec<AppGroup>,
    /// Individual islands pinned to the top edge (when bar is horizontal).
    pub top_islands: Vec<Island>,
    /// Individual islands pinned to the bottom edge (when bar is horizontal).
    pub bottom_islands: Vec<Island>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppGroup {
    pub id: String,
    pub name: String,
    pub apps: Vec<String>,
}

impl Default for AppGroup {
    fn default() -> Self {
        Self { id: String::new(), name: String::from("Folder"), apps: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickTile {
    Quiet,
    Focus,
    Theme,
    Screenshot,
    ColorPicker,
    NightLight,
    Cast,
    Accessibility,
    Airplane,
    EnergySaver,
    Project,
    Hotspot,
    NearbySharing,
    LiveCaptions,
    RotationLock,
}

impl QuickTile {
    pub const ALL: [QuickTile; 15] = [
        QuickTile::Quiet,
        QuickTile::Focus,
        QuickTile::Theme,
        QuickTile::Screenshot,
        QuickTile::Airplane,
        QuickTile::NightLight,
        QuickTile::Cast,
        QuickTile::EnergySaver,
        QuickTile::Project,
        QuickTile::Hotspot,
        QuickTile::NearbySharing,
        QuickTile::Accessibility,
        QuickTile::ColorPicker,
        QuickTile::LiveCaptions,
        QuickTile::RotationLock,
    ];
}

impl Bar {
    pub fn default_quick_columns() -> u8 {
        4
    }
    pub fn default_quick() -> Vec<QuickTile> {
        vec![
            QuickTile::Quiet,
            QuickTile::Focus,
            QuickTile::Theme,
            QuickTile::Screenshot,
            QuickTile::Airplane,
            QuickTile::NightLight,
            QuickTile::Cast,
            QuickTile::EnergySaver,
            QuickTile::Project,
            QuickTile::Hotspot,
            QuickTile::NearbySharing,
            QuickTile::Accessibility,
        ]
    }
    pub fn toggle_quick(&mut self, tile: QuickTile) {
        if let Some(i) = self.quick.iter().position(|t| *t == tile) {
            self.quick.remove(i);
        } else {
            self.quick.push(tile);
        }
    }
    pub fn move_quick(&mut self, tile: QuickTile, delta: isize) {
        let Some(i) = self.quick.iter().position(|t| *t == tile) else { return };
        let j = i as isize + delta;
        if j >= 0 && (j as usize) < self.quick.len() {
            self.quick.swap(i, j as usize);
        }
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;

    /// Effective screen edge for an individual island.
    pub fn island_edge(&self, i: Island) -> Edge {
        if self.edge.vertical() {
            return self.edge;
        }
        if self.top_islands.contains(&i) {
            Edge::Top
        } else if self.bottom_islands.contains(&i) {
            Edge::Bottom
        } else {
            self.edge
        }
    }

    /// Place an individual island on Top or Bottom edge.
    pub fn set_island_edge(&mut self, i: Island, edge: Edge) {
        self.top_islands.retain(|x| *x != i);
        self.bottom_islands.retain(|x| *x != i);
        if edge != self.edge {
            match edge {
                Edge::Top => self.top_islands.push(i),
                Edge::Bottom => self.bottom_islands.push(i),
                _ => {}
            }
        }
    }

    pub fn app_group(&self, id: &str) -> Option<&AppGroup> {
        self.app_groups.iter().find(|g| g.id == id)
    }

    pub fn app_group_for(&self, app_id: &str) -> Option<&AppGroup> {
        self.app_groups.iter().find(|g| g.apps.iter().any(|a| a == app_id))
    }

    pub fn create_app_group(&mut self, name: &str, apps: Vec<String>) -> String {
        let mut n = self.app_groups.len() + 1;
        let id = loop {
            let candidate = format!("grp-{n}");
            if !self.app_groups.iter().any(|g| g.id == candidate) {
                break candidate;
            }
            n += 1;
        };
        let mut unique = Vec::new();
        for a in apps {
            for g in &mut self.app_groups {
                g.apps.retain(|x| x != &a);
            }
            if !unique.contains(&a) {
                unique.push(a);
            }
        }
        self.app_groups.retain(|g| !g.apps.is_empty());
        let label = if name.trim().is_empty() { format!("Folder {}", self.app_groups.len() + 1) } else { name.trim().to_owned() };
        self.app_groups.push(AppGroup { id: id.clone(), name: label, apps: unique });
        id
    }

    pub fn add_to_app_group(&mut self, group_id: &str, app_id: &str) {
        for g in &mut self.app_groups {
            if g.id != group_id {
                g.apps.retain(|a| a != app_id);
            }
        }
        if let Some(g) = self.app_groups.iter_mut().find(|g| g.id == group_id) {
            if !g.apps.iter().any(|a| a == app_id) {
                g.apps.push(app_id.to_owned());
            }
        }
        self.app_groups.retain(|g| !g.apps.is_empty());
    }

    pub fn remove_from_app_group(&mut self, group_id: &str, app_id: &str) {
        if let Some(g) = self.app_groups.iter_mut().find(|g| g.id == group_id) {
            g.apps.retain(|a| a != app_id);
        }
        self.app_groups.retain(|g| g.apps.len() > 1);
    }

    pub fn rename_app_group(&mut self, group_id: &str, name: &str) {
        if let Some(g) = self.app_groups.iter_mut().find(|g| g.id == group_id) {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                g.name = trimmed.to_owned();
            }
        }
    }

    pub fn delete_app_group(&mut self, group_id: &str) {
        self.app_groups.retain(|g| g.id != group_id);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HomeLayout {
    #[default]
    Classic,
    Dashboard,
    Split,
    Compact,
    Focus,
    Cards,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub stats: bool,
    pub layout: HomeLayout,
    pub world_clocks: Vec<(String, i32)>,
    pub focus_minutes: i64,
    pub pill_idle: PillIdle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub dnd_fullscreen: bool,
    pub dnd_schedule: Option<(u8, u8)>,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

impl Alerts {
    pub fn quiet_now(&self, hour: u8, fullscreen: bool) -> bool {
        if self.do_not_disturb || (self.dnd_fullscreen && fullscreen) {
            return true;
        }
        if let Some((start, end)) = self.dnd_schedule {
            return if start <= end {
                hour >= start && hour < end
            } else {
                hour >= start || hour < end
            };
        }
        false
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoProfiles {
    pub gaming_dnd: bool,
    pub battery_saver_theme: bool,
    pub focus_dnd: bool,
    pub multi_monitor_bar: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            clock_seconds: false,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Look {
    pub const OPACITY_MIN: f32 = 0.35;
    pub const BLUR_MIN: f32 = 0.25;
    pub const BLUR_MAX: f32 = 2.0;
    pub const EDGE_MAX: f32 = 1.5;
    pub const SHADOW_MAX: f32 = 2.0;
    pub const ROUNDNESS_MIN: f32 = 0.25;
    pub const ROUNDNESS_MAX: f32 = 1.25;

    pub fn liquid_active(&self) -> Option<f32> {
        (self.surface == Surface::LiquidGlass && self.liquid_glass).then_some(self.liquid_intensity.clamp(0.0, 2.0))
    }

    /// Factor the corner-roundness preset applies before the user's slider.
    pub fn shape_factor(&self) -> f32 {
        match self.pill_shape {
            PillShape::Capsule => 1.0,
            PillShape::Rounded => 0.55,
            PillShape::Squircle => 0.78,
            PillShape::Compact => 0.32,
        }
    }
    /// The multiplier for radii compared with the classic defaults.
    pub fn radius_scale(&self) -> f32 {
        (self.shape_factor() * self.corner_roundness).clamp(0.12, 1.5)
    }
    pub fn monochrome(&self) -> bool {
        matches!(self.theme, Theme::Mono)
    }
    pub fn apply_preset(&mut self, p: ThemePreset) {
        match p {
            ThemePreset::Catppuccin => {
                self.theme = Theme::Dark;
                self.surface = Surface::Glass;
                self.accent = "#cba6f7".into();
                self.tint = 0.68;
                self.blur = 1.15;
            }
            ThemePreset::Nord => {
                self.theme = Theme::Dark;
                self.surface = Surface::Frosted;
                self.accent = "#88c0d0".into();
                self.tint = 0.72;
                self.blur = 1.0;
            }
            ThemePreset::RosePine => {
                self.theme = Theme::Dark;
                self.surface = Surface::Glass;
                self.accent = "#ebbcba".into();
                self.tint = 0.66;
                self.blur = 1.2;
            }
            ThemePreset::TokyoNight => {
                self.theme = Theme::Dark;
                self.surface = Surface::Glass;
                self.accent = "#7aa2f7".into();
                self.tint = 0.70;
                self.blur = 1.1;
            }
            ThemePreset::Monochrome => {
                self.theme = Theme::Mono;
                self.surface = Surface::Glass;
                self.accent = String::new();
                self.tint = 0.75;
            }
            ThemePreset::Mica => {
                self.theme = Theme::Auto;
                self.surface = Surface::Frosted;
                self.accent = String::new();
                self.tint = 0.58;
                self.blur = 1.3;
                self.glass_gradient = true;
            }
        }
    }
    pub fn export_theme(&self) -> Option<String> {
        toml::to_string_pretty(self).ok()
    }
    pub fn import_theme(s: &str) -> Option<Self> {
        toml::from_str(s).ok()
    }
}
impl Config {
    pub fn export_toml(&self) -> Option<String> {
        toml::to_string_pretty(self).ok()
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            surface: Surface::Glass,
            tint: 0.62,
            surface_opacity: 1.0,
            blur: 1.0,
            edge_highlight: 1.0,
            liquid_glass: true,
            liquid_intensity: 1.0,
            shadow: true,
            shadow_strength: 1.0,
            shadow_softness: 1.0,
            pill_shape: PillShape::Capsule,
            corner_roundness: 1.0,
            pill_density: PillDensity::Comfortable,
            pill_width: 0.0,
            pill_height: 0.0,
            pill_motion: PillMotion::Fluid,
            accent: String::new(),
            font: String::new(),
            font_file: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
            auto_theme_schedule: None,
            glass_grain: 0.0,
            glass_gradient: false,
            auto_contrast: true,
            island_opacity: BTreeMap::new(),
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Status, Clock, Pill, Apps, Ai],
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            folders: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            quick: Self::default_quick(),
            quick_columns: Self::default_quick_columns(),
            quick_compact: false,
            tray_groups: BTreeMap::new(),
            unified_dock: false,
            island_gap: 8.0,
            edge_margin: 8.0,
            icon_spacing: 4.0,
            indicator: IndicatorStyle::Dot,
            hover_style: HoverStyle::Wave,
            status_wifi: true,
            status_battery: true,
            status_weather: true,
            app_groups: vec![],
            top_islands: vec![],
            bottom_islands: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self {
            media: true,
            timer: true,
            stash: true,
            todo: true,
            notifications: true,
            calendar: true,
            stats: true,
            layout: HomeLayout::Classic,
            world_clocks: vec![("London".into(), 0), ("Tokyo".into(), 540), ("Los Angeles".into(), -480)],
            focus_minutes: 25,
            pill_idle: PillIdle::Greeting,
        }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, dnd_fullscreen: false, dnd_schedule: None, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            profiles: section(&t, "profiles"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let mut seen = std::collections::HashSet::new();
        let bar_hidden = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network);
        self.bar.order.retain(|i| !bar_hidden(i) && seen.insert(*i));
        self.bar.top_islands.retain(|i| !bar_hidden(i));
        self.bar.bottom_islands.retain(|i| !bar_hidden(i));
        if self.bar.edge.vertical() {
            self.bar.edge = Edge::Bottom;
        }
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        let fixed = |v: f32, lo: f32, hi: f32, def: f32| if v.is_finite() { v.clamp(lo, hi) } else { def };
        self.look.tint = fixed(self.look.tint, 0.3, 0.95, 0.62);
        self.look.surface_opacity = fixed(self.look.surface_opacity, Look::OPACITY_MIN, 1.0, 1.0);
        self.look.blur = fixed(self.look.blur, Look::BLUR_MIN, Look::BLUR_MAX, 1.0);
        self.look.edge_highlight = fixed(self.look.edge_highlight, 0.0, Look::EDGE_MAX, 1.0);
        self.look.liquid_intensity = fixed(self.look.liquid_intensity, 0.0, 2.0, 1.0);
        self.look.shadow_strength = fixed(self.look.shadow_strength, 0.0, Look::SHADOW_MAX, 1.0);
        self.look.shadow_softness = fixed(self.look.shadow_softness, 0.25, 2.0, 1.0);
        self.look.corner_roundness = fixed(self.look.corner_roundness, Look::ROUNDNESS_MIN, Look::ROUNDNESS_MAX, 1.0);
        self.bar.icon_size = fixed(self.bar.icon_size, Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX, 26.0).round();
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.surface, c.look.tint, c.general.name.as_str(), c.general.size), (Surface::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn old_background_values_migrate_to_surface() {
        for (old, new) in [("live", Surface::Glass), ("wallpaper", Surface::Frosted), ("solid", Surface::Solid), ("glass", Surface::Glass), ("frosted", Surface::Frosted)] {
            let c = Config::parse(&format!("[look]\nglass = \"{old}\"\n"));
            assert_eq!(c.look.surface, new, "{old}");
            assert_eq!(c.look.surface_opacity, 1.0);
            let text = toml::to_string_pretty(&c).unwrap();
            assert!(text.contains("surface = "), "{text}");
            assert_eq!(Config::parse(&text), c);
        }
    }
    #[test]
    fn appearance_controls_round_trip_and_clamp() {
        let mut c = Config::default();
        c.look.theme = Theme::Mono;
        c.look.surface = Surface::Frosted;
        c.look.surface_opacity = 0.6;
        c.look.blur = 1.6;
        c.look.edge_highlight = 0.4;
        c.look.shadow = false;
        c.look.shadow_strength = 1.7;
        c.look.shadow_softness = 1.4;
        c.look.pill_shape = PillShape::Squircle;
        c.look.corner_roundness = 0.8;
        c.look.pill_density = PillDensity::Compact;
        c.look.pill_motion = PillMotion::Minimal;
        let saved = toml::to_string_pretty(&c).unwrap();
        assert_eq!(Config::parse(&saved), c);

        let bad = Config::parse("[look]\ntheme = \"mono\"\nsurface = \"frosted\"\nsurface_opacity = 9.0\nblur = 0.0\nedge_highlight = -2.0\nshadow_strength = 99.0\nshadow_softness = 0.0\npill_shape = \"compact\"\npill_density = \"compact\"\npill_motion = \"off\"\ncorner_roundness = 9.0\n");
        assert_eq!(bad.look.theme, Theme::Mono);
        assert_eq!(bad.look.surface, Surface::Frosted);
        assert_eq!(
            (bad.look.surface_opacity, bad.look.blur, bad.look.edge_highlight, bad.look.shadow_strength, bad.look.shadow_softness, bad.look.corner_roundness),
            (1.0, Look::BLUR_MIN, 0.0, Look::SHADOW_MAX, 0.25, Look::ROUNDNESS_MAX)
        );
        assert_eq!((bad.look.pill_shape, bad.look.pill_density, bad.look.pill_motion), (PillShape::Compact, PillDensity::Compact, PillMotion::Off));
        let defaults = Config::parse("[look]\nsurface_opacity = \"lots\"\nblur = \"lots\"\nshadow_softness = \"lots\"\n");
        assert_eq!(defaults, Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
