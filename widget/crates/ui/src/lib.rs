//! olaf design system: theme.toml -> palette -> widget styles + icons.
//! Nothing in the bar or settings app picks a colour or radius on its own.

pub mod appicons;
pub mod assets;
pub mod icons;
pub mod keys;
pub mod layout;
pub mod w;

pub use toml;
use iced::widget::{button, container, overlay, pick_list, scrollable, text_input, toggler};
use iced::{Background, Border, Color, Font, Shadow, Vector, border};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::SystemTime;

// ---------------------------------------------------------------- theme.toml

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// shown on the preset card ("Dark", "Light", "Night shift", ...)
    pub name: String,
    pub colors: Colors,
    pub glass: Glass,
    pub shape: Shape,
    pub font: Fonts,
    pub motion: Motion,
    pub bar: BarStyle,
    pub assets: Assets,
    pub controls: Controls,
    pub edges: Edges,
    pub pixels: Pixels,
}

/// How edges land on the screen at any display scale (theme [pixels]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pixels {
    /// outlines of the bar, drop-downs and cards are exactly one screen pixel at any
    /// scale (false: shape.border_width, which grows with the scale and goes soft at 150 %)
    pub hairline: bool,
    /// "shape": the frost behind the bar and drop-downs is cut to their rounded corners
    /// (smooth edges); "none": no frost behind them (cheapest)
    pub blur_clip: String,
    /// unfocused window outlines are one solid colour (the edge colour mixed over the
    /// background) instead of see-through, so they look the same on any wallpaper
    pub solid_window_edges: bool,
}
impl Default for Pixels {
    fn default() -> Self {
        Self { hairline: true, blur_clip: "shape".into(), solid_window_edges: true }
    }
}

/// The display scale of the screen we draw on (1.0, 1.25, 1.5, ...): set once the
/// output is known, so hairlines can be one screen pixel wide.
static SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000); // 1.0
pub fn set_scale(s: f64) {
    let s = if s.is_finite() && s >= 0.5 { s.min(4.0) as f32 } else { 1.0 };
    SCALE.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed);
}
pub fn scale() -> f32 {
    f32::from_bits(SCALE.load(std::sync::atomic::Ordering::Relaxed))
}

/// The outline around windows, the bar and popups. Each is one setting holding its
/// colour ("#RRGGBB", or "accent") and opacity (0 = invisible, 1 = solid):
/// `focused = { color = "accent", opacity = 1.0 }`. Left out = the built-in
/// see-through hairline (white on dark, black on light; accent when focused).
/// The width is shape.border_width for all of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edges {
    /// unfocused windows
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<Edge>,
    /// the focused window
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<Edge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<Edge>,
    /// drop-downs, OSD, cheat sheet, power confirmation
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popups: Option<Edge>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edge {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

/// How controls sit in their panels.
/// `depth = "layered"`: the macOS layering - sliders, segmented controls and text
/// fields are pressed into the panel (a groove) and what you grab stands up out of
/// it; the Control Center's card, wells and tiles follow the same idea.
/// `depth = "flat"`: everything on one plane (the look before the layering).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    pub depth: String,
    /// how deep the grooves are: 0 = barely, 1 = default, 1.5 = very deep
    pub groove: f32,
}
impl Default for Controls {
    fn default() -> Self {
        Self { depth: "layered".into(), groove: 1.0 }
    }
}

/// Where icons and the wallpaper come from. Empty = built-in. A path that is
/// missing or unusable silently falls back to the built-in one too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Assets {
    /// folder of `<name>.svg` UI icons (bar glyphs, Settings), e.g. wifi.svg
    pub icons: String,
    /// folder of `<name>.svg` app tiles for the launcher, e.g. terminal.svg
    pub app_icons: String,
    /// wallpaper image
    pub wallpaper: String,
}

/// `island`: the bar floats with the screen-edge gap around it and rounded corners.
/// `attached`: a full-width strip flush with the top of the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarStyle {
    pub style: String,
}
impl Default for BarStyle {
    fn default() -> Self {
        Self { style: "island".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    /// base set the unset colours below come from: dark | light
    pub mode: String,
    pub accent: String,
    // every colour can be set; unset ones come from `mode`
    pub background: Option<String>,
    pub surface: Option<String>,
    pub raised: Option<String>,
    pub control: Option<String>,
    pub line: Option<String>,
    pub text: Option<String>,
    pub text_secondary: Option<String>,
    pub text_tertiary: Option<String>,
    pub on_accent: Option<String>,
    pub success: Option<String>,
    pub warning: Option<String>,
    pub danger: Option<String>,
}

/// (key, label) of every colour, in the order the Appearance page lists them.
pub const COLOR_KEYS: [(&str, &str); 13] = [
    ("accent", "Accent"),
    ("background", "Background"),
    ("surface", "Surface"),
    ("raised", "Raised surface"),
    ("control", "Controls"),
    ("line", "Lines and edges"),
    ("text", "Text"),
    ("text_secondary", "Secondary text"),
    ("text_tertiary", "Tertiary text"),
    ("on_accent", "Text on accent"),
    ("success", "Success"),
    ("warning", "Warning"),
    ("danger", "Danger"),
];

impl Colors {
    pub fn get(&self, key: &str) -> Option<&String> {
        match key {
            "accent" => Some(&self.accent),
            "background" => self.background.as_ref(),
            "surface" => self.surface.as_ref(),
            "raised" => self.raised.as_ref(),
            "control" => self.control.as_ref(),
            "line" => self.line.as_ref(),
            "text" => self.text.as_ref(),
            "text_secondary" => self.text_secondary.as_ref(),
            "text_tertiary" => self.text_tertiary.as_ref(),
            "on_accent" => self.on_accent.as_ref(),
            "success" => self.success.as_ref(),
            "warning" => self.warning.as_ref(),
            "danger" => self.danger.as_ref(),
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, v: String) {
        match key {
            "accent" => self.accent = v,
            "background" => self.background = Some(v),
            "surface" => self.surface = Some(v),
            "raised" => self.raised = Some(v),
            "control" => self.control = Some(v),
            "line" => self.line = Some(v),
            "text" => self.text = Some(v),
            "text_secondary" => self.text_secondary = Some(v),
            "text_tertiary" => self.text_tertiary = Some(v),
            "on_accent" => self.on_accent = Some(v),
            "success" => self.success = Some(v),
            "warning" => self.warning = Some(v),
            "danger" => self.danger = Some(v),
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Glass {
    pub opacity: f32,
    pub blur: u32,
    pub blur_passes: u32,
    pub saturation: f32,
    pub border: f32,
    pub windows: f32,
    pub windows_blur: bool,
    /// clear glass: on a wallpaper dark enough (Dark) or light enough (Light) for the
    /// text, the bar and drop-downs use this opacity and no outline - just the frost.
    /// Left out: always the normal `opacity`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub radius: f32,
    pub gap: f32,
    /// space between the screen edge and windows, bar and drop-downs
    pub edge: f32,
    pub border_width: f32,
    /// per-element corner radii (px); left out = follow `radius` (popups: radius + 4)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popups: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buttons: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sliders: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards: Option<f32>,
    /// space between the bar and the windows below it (px); left out = `edge`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_gap: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fonts {
    pub ui: String,
    pub mono: String,
    pub size: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub duration_ms: u64,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            colors: Colors::default(),
            glass: Glass::default(),
            shape: Shape::default(),
            font: Fonts::default(),
            motion: Motion::default(),
            bar: BarStyle::default(),
            name: String::new(),
            assets: Assets::default(),
            controls: Controls::default(),
            edges: Edges::default(),
            pixels: Pixels::default(),
        }
    }
}
impl Default for Colors {
    fn default() -> Self {
        Self {
            mode: "dark".into(),
            accent: "#409CC4".into(),
            background: None,
            surface: None,
            raised: None,
            control: None,
            line: None,
            text: None,
            text_secondary: None,
            text_tertiary: None,
            on_accent: None,
            success: None,
            warning: None,
            danger: None,
        }
    }
}
impl Default for Glass {
    fn default() -> Self {
        Self { opacity: 0.74, blur: 22, blur_passes: 3, saturation: 1.4, border: 0.08, windows: 0.80, windows_blur: true, clear: None }
    }
}
impl Default for Shape {
    fn default() -> Self {
        Self { radius: 12.0, gap: 10.0, edge: 10.0, border_width: 2.0, bar: None, popups: None, buttons: None, sliders: None, icons: None, cards: None, bar_gap: None }
    }
}
impl Default for Fonts {
    fn default() -> Self {
        Self { ui: "Inter".into(), mono: "JetBrains Mono".into(), size: 13.0 }
    }
}
impl Default for Motion {
    fn default() -> Self {
        Self { duration_ms: 180 }
    }
}

/// ~/.config/olaf (or $XDG_CONFIG_HOME/olaf).
pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config")).join("olaf")
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

impl Theme {
    /// The chosen theme's file (assets::selected_theme_file), else the shipped default,
    /// else built-in defaults. One file per theme: nothing is copied anywhere.
    pub fn load() -> Self {
        for p in [assets::selected_theme_file(), assets::theme_file(assets::DEFAULT_THEME)].into_iter().flatten() {
            if let Ok(s) = std::fs::read_to_string(&p) {
                match toml::from_str(&s) {
                    Ok(t) => return t,
                    Err(e) => eprintln!("olaf: bad {}: {e}", p.display()),
                }
            }
        }
        Self::default()
    }

    /// Save as the chosen theme. A built-in theme is never written: this makes your own
    /// copy of the same name in ~/.config/olaf/themes, which then takes its place.
    pub fn save(&self) -> std::io::Result<()> {
        let name = assets::selected_theme_name();
        self.save_to(&assets::themes_dir().join(format!("{name}.toml")))
    }

    /// Write this appearance (every setting, so the file stands on its own).
    pub fn save_to(&self, p: &std::path::Path) -> std::io::Result<()> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let body = toml::to_string_pretty(&self.resolved()).unwrap_or_default();
        std::fs::write(p, format!("# olaf appearance - made with Settings > Appearance\n\n{body}"))
    }

    /// Read an appearance file (None if missing or not one).
    pub fn load_from(p: &std::path::Path) -> Option<Self> {
        toml::from_str(&std::fs::read_to_string(p).ok()?).ok()
    }

    /// Every colour filled in from the palette, so a saved file is complete.
    pub fn resolved(&self) -> Self {
        let p = Palette::of(self);
        let mut t = self.clone();
        for (k, v) in [
            ("background", p.bg), ("surface", p.surface), ("raised", p.surface2), ("control", p.surface3),
            ("line", p.line), ("text", p.fg), ("text_secondary", p.fg2), ("text_tertiary", p.fg3),
            ("on_accent", p.on_accent), ("success", p.ok), ("warning", p.warn), ("danger", p.danger),
        ] {
            if t.colors.get(k).is_none() {
                t.colors.set(k, to_hex(v));
            }
        }
        t
    }

    /// Bytes of font files the theme points at (load them into iced).
    pub fn font_files(&self) -> Vec<Vec<u8>> {
        [&self.font.ui, &self.font.mono].into_iter().filter_map(|v| assets::font_file(v).map(|(_, b)| b)).collect()
    }

    /// The UI font family (a font file's own name, or the installed family).
    pub fn ui_family(&self) -> String {
        assets::font_family(&self.font.ui, "Inter")
    }

    pub fn mono_family(&self) -> String {
        assets::font_family(&self.font.mono, "JetBrains Mono")
    }

    /// Changes when another theme is chosen or the chosen theme's file is edited;
    /// poll this to hot-reload.
    pub fn stamp() -> Option<SystemTime> {
        let m = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let file = assets::selected_theme_file().or_else(|| assets::theme_file(assets::DEFAULT_THEME));
        [m(&assets::selection_path()), file.as_deref().and_then(m)].into_iter().flatten().max()
    }
}

// ---------------------------------------------------------------- palette

/// Resolved colours + metrics. Copy, so style closures can capture it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub accent: Color,
    pub on_accent: Color,
    pub bg: Color,
    pub surface: Color,
    pub surface2: Color,
    pub surface3: Color,
    pub line: Color,
    pub fg: Color,
    pub fg2: Color,
    pub fg3: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub alpha: f32,
    /// opacity of our own windows (Settings; terminals use it via foot) - theme glass.windows
    pub win_alpha: f32,
    /// opacity of the bar (glass.opacity; glass.clear on a wallpaper the text reads on)
    pub bar_alpha: f32,
    /// theme glass.clear (see for_wallpaper)
    pub clear: Option<f32>,
    pub edge: f32,
    /// outlines (theme [edges]): unfocused windows, the focused window, the bar, popups
    pub edge_window: Color,
    pub edge_focus: Color,
    pub edge_bar: Color,
    pub edge_popup: Color,
    /// window border width (shape.border_width): the bar and popups use the same edge as windows
    pub bw: f32,
    /// outline width of the bar, drop-downs and cards: one screen pixel with [pixels]
    /// hairline (1 / scale in iced's logical pixels), else bw
    pub hair: f32,
    pub r: f32,
    pub r_sm: f32,
    pub r_lg: f32,
    /// bar island
    pub r_bar: f32,
    /// slider rails and level bars
    pub r_slider: f32,
    /// icon tiles (settings sidebar, app tiles, workspace cells)
    pub r_icon: f32,
    /// cards and inner boxes
    pub r_card: f32,
    pub gap: f32,
    /// screen-edge inset (theme shape.edge)
    pub inset: f32,
    /// space between the bar and the windows (theme shape.bar_gap, default the edge)
    pub bar_gap: f32,
    /// bar floats as an island (else attached to the top edge)
    pub island: bool,
    pub size: f32,
    pub font: Font,
    pub mono: Font,
    /// SwayFX blurs behind us: skip soft shadows (it would blur the halo too).
    pub blur: bool,
    /// controls.depth = "layered" (grooves + raised) vs "flat"
    pub layered: bool,
    /// controls.groove: groove depth multiplier
    pub groove: f32,
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

pub fn hex(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// One [edges] entry: colour ("#RRGGBB", "accent", or left out = `default`'s colour)
/// and opacity (left out = `default`'s alpha, or solid when a colour is given).
fn edge_color(e: Option<&Edge>, default: Color, accent: Color) -> Color {
    let (c, a) = (e.and_then(|e| e.color.clone()), e.and_then(|e| e.opacity));
    let base = match c.as_deref().map(str::trim) {
        Some("accent") => Some(accent),
        Some(v) => hex(v),
        None => None,
    };
    let alpha = a.map(|a| a.clamp(0.0, 1.0)).unwrap_or(if base.is_some() && c.as_deref() != Some("accent") { 1.0 } else { default.a });
    Palette::a(base.unwrap_or(default), alpha)
}

/// "#RRGGBBAA" for sway (client.* colours take an alpha byte).
pub fn to_hex_alpha(c: Color) -> String {
    let [r, g, b, a] = c.into_rgba8();
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

/// `top` painted over an opaque `under`: the solid colour you see.
pub fn over(top: Color, under: Color) -> Color {
    let a = top.a;
    Color::from_rgb(top.r * a + under.r * (1.0 - a), top.g * a + under.g * (1.0 - a), top.b * a + under.b * (1.0 - a))
}

pub fn to_hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Font names must be 'static for iced; theme fonts change rarely, so leak them.
fn font(name: &str) -> Font {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static CACHE: LazyLock<Mutex<HashMap<String, &'static str>>> = LazyLock::new(Default::default);
    let mut c = CACHE.lock().unwrap();
    let n: &'static str = c.entry(name.to_string()).or_insert_with(|| Box::leak(name.to_string().into_boxed_str()));
    Font::with_name(n)
}

impl Palette {
    /// The palette of the theme in use: also points the icon lookup at its icon packs.
    pub fn from_theme(t: &Theme) -> Self {
        assets::set_icon_dirs(&t.assets.icons, &t.assets.app_icons);
        Self::of(t)
    }

    /// Any theme's palette without side effects (previews of other appearance files).
    pub fn of(t: &Theme) -> Self {
        let dark = t.colors.mode != "light";
        let accent = hex(&t.colors.accent).unwrap_or(rgb(64, 156, 196));
        let (bg, surface, surface2, surface3, line, fg, fg2, fg3) = if dark {
            (rgb(18, 19, 23), rgb(28, 30, 36), rgb(40, 43, 50), rgb(56, 59, 68), Color::WHITE,
             rgb(236, 238, 242), rgb(168, 173, 184), rgb(116, 121, 132))
        } else {
            (rgb(236, 237, 240), rgb(250, 250, 252), rgb(237, 238, 242), rgb(220, 222, 228), Color::BLACK,
             rgb(24, 25, 30), rgb(88, 92, 102), rgb(138, 142, 150))
        };
        let r = t.shape.radius.clamp(0.0, 24.0);
        // every colour may be set in the file; the rest come from the light/dark base
        let c = &t.colors;
        let pick = |v: &Option<String>, d: Color| v.as_deref().and_then(hex).unwrap_or(d);
        let (bg, surface, surface2, surface3, line) = (pick(&c.background, bg), pick(&c.surface, surface), pick(&c.raised, surface2), pick(&c.control, surface3), pick(&c.line, line));
        let (fg, fg2, fg3) = (pick(&c.text, fg), pick(&c.text_secondary, fg2), pick(&c.text_tertiary, fg3));
        let hairline = if dark { Self::a(Color::WHITE, 31.0 / 255.0) } else { Self::a(Color::BLACK, 31.0 / 255.0) };
        Self {
            dark,
            accent,
            on_accent: pick(&c.on_accent, Color::WHITE),
            bg, surface, surface2, surface3, line, fg, fg2, fg3,
            ok: pick(&c.success, rgb(88, 196, 128)),
            warn: pick(&c.warning, rgb(240, 182, 72)),
            danger: pick(&c.danger, rgb(236, 96, 96)),
            alpha: t.glass.opacity.clamp(0.0, 1.0),
            win_alpha: t.glass.windows.clamp(0.3, 1.0),
            bar_alpha: t.glass.opacity.clamp(0.0, 1.0),
            clear: t.glass.clear.map(|c| c.clamp(0.0, 1.0)),
            edge: t.glass.border.clamp(0.0, 0.5),
            edge_window: edge_color(t.edges.windows.as_ref(), hairline, accent),
            edge_focus: edge_color(t.edges.focused.as_ref(), accent, accent),
            edge_bar: edge_color(t.edges.bar.as_ref(), hairline, accent),
            edge_popup: edge_color(t.edges.popups.as_ref(), hairline, accent),
            bw: t.shape.border_width.round().clamp(0.0, 8.0),
            hair: if t.pixels.hairline { 1.0 / scale() } else { t.shape.border_width.round().clamp(1.0, 8.0) },
            r,
            // each element has its own radius; unset ones follow the windows'
            // (iced caps any radius at half the height)
            r_sm: t.shape.buttons.unwrap_or(r).clamp(0.0, 40.0),
            r_lg: t.shape.popups.unwrap_or(r + 4.0).clamp(0.0, 40.0),
            r_bar: t.shape.bar.unwrap_or(r).clamp(0.0, 40.0),
            r_slider: t.shape.sliders.unwrap_or(r).clamp(0.0, 40.0),
            r_icon: t.shape.icons.unwrap_or(r).clamp(0.0, 40.0),
            r_card: t.shape.cards.unwrap_or(r).clamp(0.0, 40.0),
            gap: t.shape.gap.clamp(0.0, 40.0),
            inset: t.shape.edge.clamp(0.0, 40.0),
            bar_gap: t.shape.bar_gap.unwrap_or(t.shape.edge).clamp(0.0, 80.0),
            island: t.bar.style != "attached",
            size: t.font.size.clamp(9.0, 20.0),
            font: font(&t.ui_family()),
            mono: font(&t.mono_family()),
            blur: false,
            layered: t.controls.depth != "flat",
            groove: t.controls.groove.clamp(0.0, 1.5),
        }
    }

    /// Without compositor blur, see-through glass is unreadable: go near-opaque.
    pub fn for_compositor(mut self, blur: bool) -> Self {
        if !blur {
            self.alpha = self.alpha.max(0.96);
            self.win_alpha = self.win_alpha.max(0.96);
            self.bar_alpha = self.bar_alpha.max(0.96);
        }
        self.blur = blur;
        self
    }

    /// Clear glass (theme glass.clear) only where the text stays readable: light text
    /// needs a dark wallpaper, dark text a light one. Then the bar and the drop-downs
    /// are just the compositor's frost with a faint tint and no outline; elsewhere they
    /// keep the normal glass. Only with compositor blur (else there is no frost).
    /// `top`: brightness of the wallpaper's top band (0..1).
    pub fn for_wallpaper(mut self, top: Option<f32>) -> Self {
        let readable = match top {
            Some(b) => if self.dark { b < 0.42 } else { b > 0.58 },
            None => false,
        };
        if let (true, true, Some(c)) = (readable, self.blur, self.clear) {
            self.bar_alpha = c;
            self.edge_bar.a = 0.0;
            // popups reach far below the sky band the bar sits in: dark text on clear
            // glass over a dark valley vanishes, light text over it still reads
            if self.dark {
                self.alpha = c;
                self.edge_popup.a = 0.0;
            }
        }
        self
    }

    pub fn a(c: Color, a: f32) -> Color {
        Color { a, ..c }
    }
    /// The outline sway draws around unfocused windows (settings writes it into
    /// client.unfocused); theme [edges] windows / windows_opacity.
    pub fn window_edge(&self) -> Color {
        self.edge_window
    }
    pub fn line_a(&self, a: f32) -> Color {
        Self::a(self.line, a)
    }
    // Floors: iced renders text unhinted, and Inter below ~13 px (12 px for
    // captions) reads horizontally cramped at 100 % scale.
    pub fn t_xs(&self) -> f32 { (self.size - 2.0).max(12.0) }
    pub fn t_sm(&self) -> f32 { (self.size - 1.0).max(13.0) }
    pub fn t_md(&self) -> f32 { self.size + 2.0 }
    pub fn t_lg(&self) -> f32 { self.size + 7.0 }
    pub fn t_xl(&self) -> f32 { self.size + 15.0 }
}

// ---------------------------------------------------------------- styles

fn shadow(p: &Palette) -> Shadow {
    // Under SwayFX the whole layer surface is frosted (cut to the card's corners), so
    // there is no room for a soft shadow around a card. The compositor draws window
    // shadows itself.
    if p.blur {
        return Shadow::default();
    }
    Shadow {
        color: Color::from_rgba(0.0, 0.0, 0.0, if p.dark { 0.38 } else { 0.16 }),
        offset: Vector::new(0.0, 8.0),
        blur_radius: 28.0,
    }
}

/// The one translucent surface recipe (bar, drop-downs, OSD).
pub fn glass(p: Palette, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    glass_edged(p, radius, p.edge_popup)
}

fn glass_edged(p: Palette, radius: f32, edge: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Palette::a(p.surface, p.alpha))),
        border: Border { color: edge, width: if edge.a > 0.0 { p.hair } else { 0.0 }, radius: radius.into() },
        shadow: shadow(&p),
        text_color: Some(p.fg),
        ..Default::default()
    }
}

/// The bar strip: a rounded island, or a flat edge-to-edge strip when attached.
pub fn bar_strip(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |t| {
        if p.island {
            glass_edged(Palette { alpha: p.bar_alpha, ..p }, p.r_bar, p.edge_bar)(t)
        } else {
            container::Style {
                background: Some(Background::Color(Palette::a(p.surface, p.bar_alpha))),
                text_color: Some(p.fg),
                ..Default::default()
            }
        }
    }
}

/// Solid-ish window background for the settings app (sway applies window opacity).
pub fn window_bg(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        // frosted on SwayFX (blur behind), near-opaque on plain sway (see for_compositor)
        // same glass as the terminals: the Window opacity setting
        background: Some(Background::Color(Palette::a(p.surface, p.win_alpha))),
        text_color: Some(p.fg),
        ..Default::default()
    }
}

pub fn sidebar(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.line_a(0.03))),
        // the tint follows the window's own rounded corners on the left, square where it meets the page
        border: Border {
            color: p.line_a(p.edge),
            width: 0.0,
            radius: iced::border::Radius { top_left: p.r, bottom_left: p.r, top_right: 0.0, bottom_right: 0.0 },
        },
        ..Default::default()
    }
}

/// Frosted inner box (cards, tiles): lit from the top like a pane of glass on the panel.
pub fn frost(p: Palette, strength: f32) -> Background {
    let (top, bottom) = if p.dark { (0.13, 0.05) } else { (0.75, 0.45) };
    let tint = if p.dark { Color::WHITE } else { Color::WHITE };
    Background::Gradient(iced::Gradient::Linear(
        iced::gradient::Linear::new(iced::Degrees(180.0))
            .add_stop(0.0, Palette::a(tint, top * strength))
            .add_stop(1.0, Palette::a(tint, bottom * strength)),
    ))
}

/// Hairline edge for frosted boxes: a little brighter than the panel's.
fn frost_edge(p: &Palette) -> Color {
    if p.dark { Palette::a(Color::WHITE, 0.10) } else { Palette::a(Color::BLACK, 0.08) }
}

pub fn card(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(frost(p, 1.0)),
        border: Border { color: frost_edge(&p), width: p.hair, radius: p.r_card.into() },
        ..Default::default()
    }
}

// ---- depth: raised panel -> inset well -> raised controls (the macOS layering) ----

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

/// The outer card, lifted off the desktop: glass that is a touch brighter at the
/// top edge (light falls on it from above), with the shared see-through rim.
pub fn raised_panel(p: Palette, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| {
        let base = Palette::a(p.surface, p.alpha);
        let top = Palette::a(mix(p.surface, Color::WHITE, if p.dark { 0.07 } else { 0.5 }), p.alpha);
        container::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(
                iced::gradient::Linear::new(iced::Degrees(180.0)).add_stop(0.0, top).add_stop(0.35, base).add_stop(1.0, base),
            ))),
            border: Border { color: p.edge_popup, width: if p.edge_popup.a > 0.0 { p.hair } else { 0.0 }, radius: radius.into() },
            shadow: shadow(&p),
            text_color: Some(p.fg),
            ..Default::default()
        }
    }
}

/// A well pressed into the panel: darker than its surroundings, darkest along the
/// top edge (the lip casts a shade inward), with a faint light catch on its rim.
pub fn well(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| {
        let k = p.groove * if p.dark { 1.0 } else { 0.45 };
        container::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(
                iced::gradient::Linear::new(iced::Degrees(180.0))
                    .add_stop(0.0, Palette::a(Color::BLACK, 0.30 * k))
                    .add_stop(0.10, Palette::a(Color::BLACK, 0.20 * k))
                    .add_stop(1.0, Palette::a(Color::BLACK, 0.13 * k)),
            ))),
            border: Border { color: if p.dark { Palette::a(Color::WHITE, 0.05) } else { Palette::a(Color::WHITE, 0.6) }, width: p.hair, radius: (p.r_card + 2.0).into() },
            ..Default::default()
        }
    }
}

/// A control standing up out of a well: lit gradient, bright top rim, a small
/// contact shadow underneath. Brighter on hover, pressed in while held.
pub fn raised(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let (k, lift) = match s {
            button::Status::Hovered => (1.35, 1.0),
            button::Status::Pressed => (0.8, 0.0),
            _ => (1.0, 1.0),
        };
        let (top, bottom) = if p.dark { (0.17 * k, 0.08 * k) } else { (0.95, 0.70) };
        button::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(
                iced::gradient::Linear::new(iced::Degrees(180.0))
                    .add_stop(0.0, Palette::a(Color::WHITE, top))
                    .add_stop(1.0, Palette::a(Color::WHITE, bottom)),
            ))),
            text_color: p.fg,
            border: Border { color: if p.dark { Palette::a(Color::WHITE, 0.13) } else { Palette::a(Color::BLACK, 0.08) }, width: p.hair, radius: p.r_card.into() },
            shadow: Shadow { color: Palette::a(Color::BLACK, if p.dark { 0.45 } else { 0.14 } * lift), offset: Vector::new(0.0, 1.5 * lift), blur_radius: 4.0 * lift },
            ..Default::default()
        }
    }
}

/// The groove: the deepest pressed-in level, the same shading as the layered slider's
/// track (darkest under the top lip, a light catch on the rim). `k` scales it.
fn groove_style(p: &Palette, k: f32, radius: f32) -> (Background, Border) {
    let k = k * p.groove * if p.dark { 1.0 } else { 0.5 };
    (
        Background::Gradient(iced::Gradient::Linear(
            iced::gradient::Linear::new(iced::Degrees(180.0))
                .add_stop(0.0, Palette::a(Color::BLACK, 0.46 * k))
                .add_stop(0.3, Palette::a(Color::BLACK, 0.30 * k))
                .add_stop(1.0, Palette::a(Color::BLACK, 0.22 * k)),
        )),
        Border { color: Palette::a(Color::WHITE, 0.07), width: p.hair, radius: radius.into() },
    )
}

/// A card pressed into the panel as deep as the slider groove.
pub fn groove(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| {
        let (background, border) = groove_style(&p, 1.0, p.r_card + 2.0);
        container::Style { background: Some(background), border, ..Default::default() }
    }
}

/// Container version of `raised` (a block that is not itself a button).
pub fn raised_box(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |t| {
        let b = raised(p)(t, button::Status::Active);
        container::Style { background: b.background, border: b.border, shadow: b.shadow, text_color: Some(p.fg), ..Default::default() }
    }
}

pub fn fill(c: Color, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        border: Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn divider(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    fill(p.line_a(p.edge), 0.0)
}

fn btn(bg: Option<Color>, fg: Color, radius: f32) -> button::Style {
    button::Style {
        background: bg.map(Background::Color),
        text_color: fg,
        border: Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    }
}

/// Transparent bar / icon button; tinted on hover or when `open`.
pub fn ghost(p: Palette, open: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let hot = open || matches!(s, button::Status::Hovered | button::Status::Pressed);
        btn(hot.then(|| p.line_a(0.10)), p.fg, p.r_sm)
    }
}

/// Accent-tinted pill (layout glyph).
pub fn accent_soft(p: Palette, open: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let hot = open || matches!(s, button::Status::Hovered | button::Status::Pressed);
        btn(Some(Palette::a(p.accent, if hot { 0.30 } else { 0.18 })), p.accent, p.r_sm)
    }
}

/// List rows: hover highlight, or solid accent when selected.
pub fn row_btn(p: Palette, selected: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        if selected {
            return btn(Some(Palette::a(p.accent, 0.9)), p.on_accent, p.r_sm);
        }
        let hot = matches!(s, button::Status::Hovered | button::Status::Pressed);
        btn(hot.then(|| p.line_a(0.07)), p.fg, p.r_sm)
    }
}

pub fn primary(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = if matches!(s, button::Status::Hovered) { 1.0 } else { 0.9 };
        btn(Some(Palette::a(p.accent, a)), p.on_accent, p.r_sm)
    }
}

/// A destructive action (Shut down, Log out): the danger colour.
pub fn danger_btn(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = if matches!(s, button::Status::Hovered) { 1.0 } else { 0.88 };
        btn(Some(Palette::a(p.danger, a)), Color::WHITE, p.r_sm)
    }
}

pub fn secondary(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = if matches!(s, button::Status::Hovered) { 0.16 } else { 0.10 };
        btn(Some(p.line_a(a)), p.fg, p.r_sm)
    }
}

/// Colored icon tile (Settings sidebar, like the app icons): a soft vertical
/// gradient from a lighter tint down to `c`, with a faint top highlight.
pub fn icon_tile(c: Color, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let top = Color::from_rgb(mix(c.r, 1.0, 0.28), mix(c.g, 1.0, 0.28), mix(c.b, 1.0, 0.28));
        let g = iced::gradient::Linear::new(iced::Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, c);
        container::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(g))),
            border: Border { color: Color::from_rgba(1.0, 1.0, 1.0, 0.18), width: 0.5, radius: radius.into() },
            text_color: Some(Color::WHITE),
            ..Default::default()
        }
    }
}

/// Sidebar navigation entry.
pub fn nav(p: Palette, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        if on {
            return btn(Some(Palette::a(p.accent, 0.9)), p.on_accent, p.r_sm);
        }
        let hot = matches!(s, button::Status::Hovered);
        btn(hot.then(|| p.line_a(0.06)), p.fg, p.r_sm)
    }
}

/// Control-center tile.
pub fn tile(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let k = match s { button::Status::Hovered => 1.5, button::Status::Pressed => 2.0, _ => 1.0 };
        button::Style {
            background: Some(frost(p, k)),
            text_color: p.fg,
            border: Border { color: frost_edge(&p), width: p.hair, radius: p.r_card.into() },
            ..Default::default()
        }
    }
}

/// Layout preview card.
pub fn choice_card(p: Palette, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let hot = matches!(s, button::Status::Hovered);
        button::Style {
            background: Some(if on { Background::Color(Palette::a(p.accent, 0.16)) } else { frost(p, if hot { 1.5 } else { 1.0 }) }),
            text_color: p.fg,
            border: Border { color: if on { p.accent } else { frost_edge(&p) }, width: p.hair, radius: p.r_card.into() },
            ..Default::default()
        }
    }
}

/// Segmented control option.
pub fn seg(p: Palette, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |t, s| {
        if p.layered && on {
            // the chosen option stands up out of the groove
            let mut b = raised(p)(t, button::Status::Active);
            b.border.radius = (p.r_sm - 2.0).max(2.0).into();
            return b;
        }
        if p.layered {
            let hot = matches!(s, button::Status::Hovered);
            return btn(hot.then(|| p.line_a(0.05)), p.fg2, p.r_sm);
        }
        if on {
            button::Style {
                background: Some(Background::Color(p.surface3)),
                text_color: p.fg,
                border: Border { radius: (p.r_sm - 2.0).max(2.0).into(), ..Default::default() },
                shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.2), offset: Vector::new(0.0, 1.0), blur_radius: 2.0 },
                ..Default::default()
            }
        } else {
            btn(None, p.fg2, p.r_sm)
        }
    }
}

pub fn seg_track(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |t| {
        if p.layered {
            let (background, border) = groove_style(&p, 1.0, p.r_sm);
            return container::Style { background: Some(background), border, ..Default::default() };
        }
        fill(p.line_a(0.08), p.r_sm)(t)
    }
}

/// The box around a search / filter field (launcher, shortcut filter): a groove
/// when layered, a soft tint when flat.
pub fn field_box(p: Palette, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |t| {
        if p.layered {
            let (background, border) = groove_style(&p, 0.85, radius);
            return container::Style { background: Some(background), border, ..Default::default() };
        }
        fill(p.line_a(0.08), radius)(t)
    }
}

/// Control Center card: lifted (layered) or plain glass (flat).
pub fn cc_panel(p: Palette, radius: f32) -> Box<dyn Fn(&iced::Theme) -> container::Style> {
    if p.layered { Box::new(raised_panel(p, radius)) } else { Box::new(glass(p, radius)) }
}

/// Control Center blocks (Sound, Display, Power mode): a well (layered) or a frosted card (flat).
pub fn cc_block(p: Palette) -> Box<dyn Fn(&iced::Theme) -> container::Style> {
    if p.layered { Box::new(well(p)) } else { Box::new(card(p)) }
}

/// Control Center tile group: a deep groove (layered); flat has no box around them.
pub fn cc_tiles(p: Palette) -> Box<dyn Fn(&iced::Theme) -> container::Style> {
    if p.layered { Box::new(groove(p)) } else { Box::new(|_: &iced::Theme| container::Style::default()) }
}

/// Control Center tiles: standing up (layered) or frosted (flat).
pub fn cc_tile(p: Palette) -> Box<dyn Fn(&iced::Theme, button::Status) -> button::Style> {
    if p.layered { Box::new(raised(p)) } else { Box::new(tile(p)) }
}

/// Workspace indicator: focused = accent pill, occupied = bright dot, empty = faint dot.
pub fn ws_dot(p: Palette, focused: bool, occupied: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let c = if focused {
            p.accent
        } else if matches!(s, button::Status::Hovered) {
            Palette::a(p.fg, 0.85)
        } else if occupied {
            Palette::a(p.fg, 0.6)
        } else {
            Palette::a(p.fg, 0.22)
        };
        btn(Some(c), p.on_accent, p.r_sm)
    }
}

/// Numbered workspace button in the bar: accent pill when focused, soft tint on hover.
pub fn ws_button(p: Palette, focused: bool, occupied: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let hovered = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let bg = if focused {
            Some(p.accent)
        } else if hovered {
            Some(p.line_a(0.12))
        } else if occupied {
            Some(p.line_a(0.05))
        } else {
            None
        };
        btn(bg, p.fg, p.r_sm)
    }
}

/// Workspace card in the overview: accent when previewed, ring on the current one.
pub fn ws_card(p: Palette, selected: bool, current: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let hovered = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let bg = if selected { p.accent } else if hovered { p.line_a(0.12) } else { p.line_a(0.06) };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.fg,
            border: Border {
                radius: p.r.into(),
                width: if current && !selected { 1.5 } else { 0.0 },
                color: Palette::a(p.accent, 0.8),
            },
            ..Default::default()
        }
    }
}

/// Small selectable pill (layout choices in the overview).
pub fn chip(p: Palette, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, s| {
        let hovered = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let bg = if on { p.accent } else if hovered { p.line_a(0.12) } else { p.line_a(0.06) };
        btn(Some(bg), p.fg, p.r_sm)
    }
}

pub fn circle(p: Palette, on: bool) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if on { p.accent } else { p.line_a(0.10) })),
        text_color: Some(if on { p.on_accent } else { p.fg }),
        border: Border { radius: p.r.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn switch(p: Palette) -> impl Fn(&iced::Theme, toggler::Status) -> toggler::Style {
    move |_, s| {
        let on = matches!(s, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
        toggler::Style {
            background: Background::Color(if on { p.accent } else { p.line_a(0.18) }),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Background::Color(Color::WHITE),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(p.fg),
            border_radius: None,
            padding_ratio: 0.1,
        }
    }
}


/// Height of the thick level sliders (volume, brightness).
pub const LEVEL_H: f32 = 28.0;

pub fn field(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, s| {
        let focused = matches!(s, text_input::Status::Focused { .. });
        if p.layered {
            // pressed in: type here
            let (background, border) = groove_style(&p, 0.85, p.r_sm);
            return text_input::Style {
                background,
                border: if focused { Border { color: p.accent, ..border } } else { border },
                icon: p.fg3,
                placeholder: p.fg3,
                value: p.fg,
                selection: Palette::a(p.accent, 0.35),
            };
        }
        text_input::Style {
            background: Background::Color(Palette::a(p.bg, 0.5)),
            border: Border { color: if focused { p.accent } else { p.line_a(0.14) }, width: p.hair, radius: p.r_sm.into() },
            icon: p.fg3,
            placeholder: p.fg3,
            value: p.fg,
            selection: Palette::a(p.accent, 0.35),
        }
    }
}

/// Drop-down picker (fonts): looks like a field, accent edge when open.
pub fn picker(p: Palette) -> impl Fn(&iced::Theme, pick_list::Status) -> pick_list::Style {
    move |_, s| {
        let hot = !matches!(s, pick_list::Status::Active);
        pick_list::Style {
            text_color: p.fg,
            placeholder_color: p.fg3,
            handle_color: p.fg2,
            background: Background::Color(Palette::a(p.bg, 0.5)),
            border: Border { color: if hot { p.accent } else { p.line_a(0.14) }, width: p.hair, radius: p.r_sm.into() },
        }
    }
}

/// The list a picker opens.
pub fn picker_menu(p: Palette) -> impl Fn(&iced::Theme) -> overlay::menu::Style {
    move |_| overlay::menu::Style {
        background: Background::Color(Palette::a(p.surface, 0.98)),
        border: Border { color: p.line_a(0.14), width: p.hair, radius: p.r_sm.into() },
        text_color: p.fg,
        selected_text_color: p.on_accent,
        selected_background: Background::Color(p.accent),
        shadow: Shadow::default(),
    }
}

/// Borderless search field (launcher).
pub fn search(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border { width: 0.0, ..Default::default() },
        icon: p.fg3,
        placeholder: p.fg3,
        value: p.fg,
        selection: Palette::a(p.accent, 0.35),
    }
}

pub fn scroller(p: Palette) -> impl Fn(&iced::Theme, scrollable::Status) -> scrollable::Style {
    move |t, s| {
        let mut st = scrollable::default(t, s);
        // brighter while the pointer is on it or dragging it
        let hot = matches!(s, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(p.line_a(if hot { 0.34 } else { 0.18 })),
                border: border::rounded(4),
            },
        };
        st.vertical_rail = rail;
        st.horizontal_rail = rail;
        st
    }
}

/// iced::Theme carrying our palette (used for defaults we don't override).
pub fn iced_theme(p: &Palette) -> iced::Theme {
    iced::Theme::custom(
        "olaf".to_string(),
        iced::theme::Palette {
            background: p.surface,
            text: p.fg,
            primary: p.accent,
            success: p.ok,
            warning: p.warn,
            danger: p.danger,
        },
    )
}

#[cfg(test)]
mod clear_glass {
    use super::*;

    #[test]
    fn clear_glass_only_where_the_text_reads() {
        let mut t = Theme::default();
        t.glass.clear = Some(0.1);
        let base = Palette::of(&t).for_compositor(true);
        // Dark on a dark wallpaper: clear frost, no outlines
        let p = base.for_wallpaper(Some(0.2));
        assert_eq!((p.alpha, p.bar_alpha, p.edge_bar.a, p.edge_popup.a), (0.1, 0.1, 0.0, 0.0));
        // on a bright one, or unknown: the normal glass
        for top in [Some(0.8), None] {
            let p = base.for_wallpaper(top);
            assert_eq!((p.alpha, p.bar_alpha), (base.alpha, base.alpha));
        }
        // no compositor blur (plain sway): never clear
        assert!(Palette::of(&t).for_compositor(false).for_wallpaper(Some(0.2)).alpha > 0.9);
        // Light needs a light wallpaper, and only the bar goes clear (popups keep their frost)
        t.colors.mode = "light".into();
        let light = Palette::of(&t).for_compositor(true);
        let p = light.for_wallpaper(Some(0.8));
        assert_eq!((p.bar_alpha, p.alpha), (0.1, light.alpha));
    }
}
