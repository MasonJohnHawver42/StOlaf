//! olafbar: the top bar, everything that drops down from it, the floating
//! keyboard cheat sheet and the volume/brightness OSD.
//!
//! Surfaces (all layer-shell, namespace "olafbar" so SwayFX frosts them):
//! - the bar: a thin strip that never changes size;
//! - one pop-up surface at a time, exactly the size of the open panel, the cheat
//!   sheet or the OSD. Only that rectangle is ever repainted and blurred, so
//!   hovering a panel does not redraw (and re-blur) the whole screen.
//!
//! A panel grabs the keyboard when it opens (Esc and typing work at once), then
//! drops to on-demand focus: clicking into any window takes the focus away and
//! closes the panel, like a menu.
//!
//! Poke it from sway: `swaymsg -t send_tick olafbar:keys` (also :launcher,
//! :layout, :workspaces, :overview, :themes, :shot, :clipboard, :control, :osd-volume, :osd-brightness).

use chrono::Local;
use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, stack, text, text_input};
use iced::{Alignment, Color, Element, Font, Length, Padding, Subscription, Task, keyboard};
use iced::window::Id;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use sys::session::{self, Kind};
use sys::{apps, audio, bt, calc, clip, net, power, sway};
use ui::{Palette, Theme, icons, layout, w};

const BAR_H: f32 = 34.0;
/// columns in the layout picker grid
const LAYOUT_COLS: usize = 2;
/// largest theme card in the strip (the scene; name below); smaller on narrow screens
const THEME_W: f32 = 240.0;
/// space under a popup's header card: the same as the popup's padding around it
const HEAD_GAP: f32 = 12.0;
const SEARCH: &str = "olafsearch";
const PASSWORD: &str = "olafpassword";
const CLIPSEARCH: &str = "olafclipsearch";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Launcher,
    Layout,
    Workspaces,
    Wifi,
    Bluetooth,
    Sound,
    Battery,
    Control,
    Keys,
    /// every workspace at once, centred (Super+O)
    Overview,
    /// the appearance strip across the middle of the screen (Super+Shift+T)
    Themes,
    /// the screenshot tool over the whole screen (Print)
    Shot,
    /// "Shut down?" - every power action asks first (centred, 10 s countdown)
    Confirm,
    /// clipboard history, centred (Super+V)
    Clipboard,
}

/// Power actions that end the session: never run on one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PowerAct {
    Logout,
    Reboot,
    Poweroff,
}

impl PowerAct {
    /// Title-case verb for buttons ("Shut Down Gracefully").
    fn button(self) -> &'static str {
        match self {
            PowerAct::Logout => "Log Out",
            PowerAct::Reboot => "Restart",
            PowerAct::Poweroff => "Shut Down",
        }
    }
    fn going(self) -> &'static str {
        match self {
            PowerAct::Logout => "Logging out…",
            PowerAct::Reboot => "Restarting…",
            PowerAct::Poweroff => "Shutting down…",
        }
    }
    fn verb(self) -> &'static str {
        match self {
            PowerAct::Logout => "Log out",
            PowerAct::Reboot => "Restart",
            PowerAct::Poweroff => "Shut down",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            PowerAct::Logout => "logout",
            PowerAct::Reboot => "restart",
            PowerAct::Poweroff => "power",
        }
    }
}

/// Seconds the confirmation waits before it goes ahead by itself, only when nothing is open.
const CONFIRM_SECS: u64 = 10;
/// An app asked to close that neither closed nor showed anything for this long: offer Force quit.
const STUCK_SECS: u64 = 30;

/// The power card (plan/proposals/power-confirm.md): what's open, then the polite nudge.
#[derive(Debug, Clone)]
struct Confirm {
    act: PowerAct,
    at: Instant,
    /// what's open (None until the first scan is back)
    items: Option<Vec<session::Item>>,
    /// Some once "Gracefully" was chosen: when, the windows asked to close (and when), what closed
    waiting: Option<Waiting>,
    last_scan: Instant,
    /// hidden (Show) while waiting: the nudge goes on, ⏻ brings the card back
    hidden: bool,
}

#[derive(Debug, Clone)]
struct Waiting {
    asked: HashMap<i64, Instant>,
    closed: Vec<session::Item>,
}

impl Confirm {
    fn new(act: PowerAct) -> Self {
        Self { act, at: Instant::now(), items: None, waiting: None, last_scan: Instant::now(), hidden: false }
    }
    /// Nothing open at all: the only case with a countdown.
    fn empty(&self) -> bool {
        self.items.as_ref().is_some_and(|v| v.is_empty())
    }
}

/// "Settings, Files, 2 terminals": the windows that close without asking, folded into one line.
fn fold_names(items: &[&session::Item]) -> String {
    let mut counts: Vec<(String, usize)> = vec![];
    for i in items {
        match counts.iter_mut().find(|(n, _)| *n == i.app) {
            Some((_, k)) => *k += 1,
            None => counts.push((i.app.clone(), 1)),
        }
    }
    counts
        .into_iter()
        .map(|(n, k)| if k == 1 { n } else if n == "Terminal" { format!("{k} terminals") } else { format!("{k} × {n}") })
        .collect::<Vec<_>>()
        .join(",  ")
}

/// A steady colour per app name for its letter tile.
fn tile_color(name: &str) -> Color {
    const C: [(u8, u8, u8); 8] = [(56, 120, 200), (120, 90, 200), (70, 150, 110), (200, 110, 40), (200, 70, 70), (40, 140, 160), (150, 100, 60), (90, 100, 120)];
    let h = name.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    let (r, g, b) = C[h as usize % C.len()];
    Color::from_rgb8(r, g, b)
}

/// What a finished screenshot selection is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Capture {
    Copy,
    Save,
    Edit,
}

/// What the pop-up surface shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pop {
    Panel(Panel),
    Osd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Osd {
    Volume,
    Brightness,
}

struct Bar {
    theme: Theme,
    p: Palette,
    fx: bool,
    /// the wallpaper on screen and how bright its top band is (glass.bar stays clear
    /// only where the bar's text is readable on it)
    wall: Option<PathBuf>,
    wall_top: Option<f32>,
    stamp: Option<SystemTime>,
    sway: sway::State,
    audio: audio::State,
    net: net::State,
    bt: bt::State,
    power: power::State,
    open: Option<Panel>,
    screen_h: u32,
    screen_w: u32,
    // workspace overview: every workspace's windows, and the one being previewed
    views: Vec<sway::WsView>,
    wsel: i32,
    bar_id: Option<Id>,
    /// Every surface lives for the whole session; opening a panel only resizes and
    /// shows one (a new surface costs a round trip and a fresh swapchain).
    /// panels + keyboard guide
    pop_id: Option<Id>,
    /// the height the open list panel (sound, Wi-Fi, Bluetooth) was last sized to
    fit_h: u32,
    /// volume / brightness pill
    osd_id: Option<Id>,
    /// transparent full-screen catcher under an open panel: a click outside closes it
    scrim_id: Option<Id>,
    /// the screenshot tool: its own namespace, so SwayFX does not frost the screen behind it
    shot_id: Option<Id>,
    /// what is on screen now (None = all hidden)
    shown: Option<Pop>,
    // launcher
    query: String,
    apps: Vec<apps::App>,
    hist: HashMap<String, apps::Use>,
    sel: usize,
    // wifi
    pw_for: Option<String>,
    pw: String,
    net_msg: Option<String>,
    // osd
    osd: Option<(Osd, Instant)>,
    /// the power card, while it's up (or nudging in the background)
    confirm: Option<Confirm>,
    // value while a slider is being dragged
    vol_drag: Option<u8>,
    bright_drag: Option<u8>,
    // theme strip: the files in the theme folder, the one in use, the one being applied
    themes: Vec<(PathBuf, Theme)>,
    theme_file: Option<PathBuf>,
    theme_busy: Option<(usize, Instant)>,
    /// Wi-Fi panel: the cached list is showing and this open's fresh scan isn't back yet
    wifi_scan: Option<Instant>,
    // screenshot tool
    shot_mode: shot::Mode,
    shot_sel: Option<iced::Rectangle>,
    /// layout position of the output the tool covers (grim wants global coordinates)
    shot_out: (i32, i32),
    has_swappy: bool,
    // clipboard history: the entries (pinned first, newest first) and the search
    clips: Vec<clip::Entry>,
    clip_q: String,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
#[allow(dead_code)] // Done(bool): results we only wait for
enum Message {
    Sway(Option<String>),
    SwayState(Option<sway::State>),
    Outputs(Vec<sway::Output>),
    WallTop(Option<f32>),
    WallCheck,
    Tick,
    Poll,
    Audio(audio::State),
    Net(net::State),
    /// the fresh scan started when the Wi-Fi panel opened
    NetFresh(net::State),
    Bt(bt::State),
    Power(power::State),
    Toggle(Panel),
    Close,
    Noop,
    Key(keyboard::Key),
    /// a key pressed with Ctrl held (Ctrl+P pins in the clipboard history)
    CtrlKey(keyboard::Key),
    Goto(i32),
    /// go to a workspace and close the overview
    Jump(i32),
    Preview(i32),
    Overview(Vec<sway::WsView>),
    SetLayout(&'static str),
    Query(String),
    Activate(usize),
    LaunchApp(usize),
    Copy(String),
    Volume(u8),
    VolumeDone,
    Mute,
    Sink(u32),
    Brightness(u8),
    BrightnessDone,
    Profile(String),
    WifiPower(bool),
    PickNetwork(String, bool, bool),
    Password(String),
    Join,
    Joined(Result<(), String>),
    BtPower(bool),
    BtDevice(String, bool, bool),
    Settings(&'static str),
    Lock,
    Logout,
    Reboot,
    Poweroff,
    /// the confirmation's button (or Enter, or its countdown running out)
    DoPower(PowerAct),
    /// what's open, for the power card
    Scanned(Vec<session::Item>),
    /// "Shut Down Gracefully": ask every app to close, then go ahead
    Gracefully,
    /// bring a window forward from the power card (the nudge keeps going)
    PowerShow(i64),
    PowerForce(i32),
    Done(bool),
    ApplyTheme(usize),
    ThemeApplied(bool),
    Spin,
    ShotMode(shot::Mode),
    ShotSelect(iced::Rectangle),
    Capture(Capture),
    ClipQuery(String),
    /// a click on a clipboard row: select it (a click on the selected one copies it)
    ClipSelect(usize),
    ClipCopy,
    ClipCopied(bool),
    ClipRemove,
    ClipPin,
}

/// One launcher result.
struct Item {
    group: &'static str,
    icon: &'static str,
    /// index into the app list when the row is an app
    tile: Option<usize>,
    title: String,
    sub: String,
    msg: Message,
}

mod overview;
mod shot;

fn main() -> Result<(), iced_layershell::Error> {
    match std::env::args().nth(1).as_deref() {
        Some("-h" | "--help") => {
            println!("olafbar - the olaf top bar, its panels, the clipboard history and the OSD\n\nUsage: olafbar            run the bar (sway starts it through olafbarlaunch)\n       olafbar --clip-store save the clipboard's current content (for wl-paste --watch)\n       olafbar --version\n\nPanels open with olafpoke or olafctl open <panel>. See man olafbar.");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("olafbar {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    // `wl-paste --watch olafbar --clip-store` (olafclipwatch): save one copy, no window
    if std::env::args().nth(1).as_deref() == Some("--clip-store") {
        clip::store();
        return Ok(());
    }
    // GPU renderer (wgpu) on purpose: the CPU one (tiny-skia/softbuffer) has no alpha on
    // Wayland, so the transparent full-screen area behind an open panel would turn black.
    // All surfaces are created from boot() (StartMode::Background), so we know their ids.
    let theme = Theme::load();
    let p = Palette::from_theme(&theme);
    iced_layershell::daemon(Bar::boot, "olafbar", Bar::update, Bar::view)
        .style(|_: &Bar, _: &iced::Theme| iced::theme::Style { background_color: Color::TRANSPARENT, text_color: Color::WHITE })
        .theme(|b: &Bar, _id: Id| Some(ui::iced_theme(&b.p)))
        .subscription(Bar::subscription)
        .settings(Settings {
            layer_settings: LayerShellSettings { start_mode: StartMode::Background, ..Default::default() },
            default_font: p.font,
            default_text_size: p.size.into(),
            antialiasing: true,
            ..Default::default()
        })
        .run()
}

fn strip_height(_p: &Palette) -> u32 {
    BAR_H.round() as u32
}

/// An island bar's surface is the island itself, held off the screen edges by
/// layer-shell margins (top, right, bottom, left): so the compositor's rounded frost
/// (layer_effects corner_radius) matches its corners exactly.
fn strip_margin(p: &Palette) -> (i32, i32, i32, i32) {
    let m = if p.island { p.inset.round() as i32 } else { 0 };
    (m, m, 0, m)
}

/// The bar's exclusive zone: sway puts windows `edge` (its outer + inner gap) below it,
/// so reserve just enough that they start `bar_gap` under the bar's bottom edge. The
/// drop-downs sit `edge` below the zone too, so they keep lining up with the windows.
fn bar_zone(p: &Palette) -> i32 {
    // the compositor adds the top margin (the island's inset) to the zone itself
    (BAR_H + p.bar_gap - p.inset).round().max(0.0) as i32
}

/// The appearance file in use (Settings and the strip remember it here).
fn chosen_theme_file() -> Option<PathBuf> {
    ui::assets::selected_theme_file()
}

fn on_path(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

impl Bar {
    fn boot() -> (Self, Task<Message>) {
        let theme = Theme::load();
        let fx = sway::is_swayfx();
        let wall = ui::assets::current_wallpaper();
        let wall_top = wall.as_deref().and_then(|w| ui::assets::top_brightness(w, 0.08));
        let p = Palette::from_theme(&theme).for_compositor(fx).for_wallpaper(wall_top);
        let bar = Bar {
            fx,
            wall,
            wall_top,
            stamp: Theme::stamp(),
            theme,
            p,
            sway: Default::default(),
            audio: Default::default(),
            net: Default::default(),
            bt: Default::default(),
            power: power::State { battery: power::battery(), ..Default::default() },
            open: None,
            screen_h: 1080,
            screen_w: 1920,
            views: vec![],
            wsel: 1,
            bar_id: None,
            pop_id: None,
            fit_h: 0,
            osd_id: None,
            scrim_id: None,
            shot_id: None,
            shown: None,
            query: String::new(),
            apps: vec![],
            hist: HashMap::new(),
            sel: 0,
            pw_for: None,
            pw: String::new(),
            net_msg: None,
            osd: None,
            confirm: None,
            vol_drag: None,
            bright_drag: None,
            themes: vec![],
            theme_file: None,
            theme_busy: None,
            wifi_scan: None,
            shot_mode: shot::Mode::Region,
            shot_sel: None,
            shot_out: (0, 0),
            has_swappy: on_path("swappy"),
            clips: vec![],
            clip_q: String::new(),
        };
        let h = strip_height(&bar.p);
        let (id, open) = Message::layershell_open(NewLayerShellSettings {
            size: Some((0, h)),
            exclusive_zone: Some(bar_zone(&bar.p)),
            margin: Some(strip_margin(&bar.p)),
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            namespace: Some("olafbar".into()),
            ..Default::default()
        });
        // the rest start hidden (1x1, no input) and are only shown and resized later;
        // the scrim is created first so panels always stack above it
        let (scrim, open_scrim) = Message::layershell_open(hidden(Layer::Top, "olafscrim"));
        let (pop, open_pop) = Message::layershell_open(hidden(Layer::Overlay, "olafpop"));
        let (osd, open_osd) = Message::layershell_open(hidden(Layer::Overlay, "olafpop"));
        let (shot, open_shot) = Message::layershell_open(hidden(Layer::Overlay, "olafshot"));
        let bar = Bar { bar_id: Some(id), pop_id: Some(pop), osd_id: Some(osd), scrim_id: Some(scrim), shot_id: Some(shot), ..bar };
        let fonts = load_fonts(&bar.theme);
        (bar, Task::batch([open, open_scrim, open_pop, open_osd, open_shot, fonts, Task::done(Message::Poll), Task::perform(sway::outputs(), Message::Outputs),
            // the Wi-Fi list NetworkManager already has, so the panel never opens empty
            Task::perform(net::read_cached(), Message::Net)]))
    }

    /// Size, place and keyboard mode of the pop-up surface for `pop`.
    fn pop_settings(&self, pop: Pop) -> NewLayerShellSettings {
        let p = &self.p;
        // room for the soft shadow when the compositor does not draw one
        let m = if p.blur { 0 } else { 18 };
        let (anchor, size, margin) = match pop {
            Pop::Osd => (Anchor::Bottom, (260 + 2 * m, 40 + 2 * m), (0, 0, 64 - m as i32, 0)),
            Pop::Panel(Panel::Keys) => (Anchor::empty(), (820 + 2 * m, self.keys_height() + 2 * m), (0, 0, 0, 0)),
            // the whole output, over the bar too (exclusive zone -1, set in place())
            Pop::Panel(Panel::Shot) => (Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right, (0, 0), (0, 0, 0, 0)),
            // centred on the screen
            Pop::Panel(Panel::Confirm) => (Anchor::empty(), (self.panel_width(Panel::Confirm) as u32 + 2 * m, self.panel_height(Panel::Confirm) + 2 * m), (0, 0, 0, 0)),
            Pop::Panel(Panel::Overview) => (Anchor::empty(), (self.panel_width(Panel::Overview) as u32 + 2 * m, self.panel_height(Panel::Overview) + 2 * m), (0, 0, 0, 0)),
            Pop::Panel(Panel::Clipboard) => (Anchor::empty(), (self.panel_width(Panel::Clipboard) as u32 + 2 * m, self.panel_height(Panel::Clipboard) + 2 * m), (0, 0, 0, 0)),
            // as wide as its cards (up to the screen, then it scrolls), centred at the bottom
            Pop::Panel(Panel::Themes) => {
                let bottom = p.inset as i32 - m as i32;
                (Anchor::Bottom, (self.panel_width(Panel::Themes) as u32 + 2 * m, self.panel_height(Panel::Themes) + 2 * m), (0, 0, bottom, 0))
            }
            Pop::Panel(panel) => {
                let w = self.panel_width(panel) as u32 + 2 * m;
                let h = self.panel_height(panel) + 2 * m;
                let left = matches!(panel, Panel::Launcher | Panel::Layout | Panel::Workspaces);
                // same inset from the screen edge as the bar and the windows
                let side = p.inset as i32 - m as i32;
                // windows sit one screen-edge gap below the bar: so do the panels
                let top = p.inset.round() as i32 - m as i32;
                // layer-shell margins are (top, right, bottom, left)
                if left {
                    (Anchor::Top | Anchor::Left, (w, h), (top, 0, 0, side))
                } else {
                    (Anchor::Top | Anchor::Right, (w, h), (top, side, 0, 0))
                }
            }
        };
        NewLayerShellSettings {
            size: Some(size),
            exclusive_zone: None,
            anchor,
            layer: Layer::Overlay,
            margin: Some(margin),
            keyboard_interactivity: if pop == Pop::Osd { KeyboardInteractivity::None } else { KeyboardInteractivity::Exclusive },
            namespace: Some(if pop == Pop::Panel(Panel::Shot) { "olafshot" } else { "olafpop" }.into()),
            ..Default::default()
        }
    }

    /// Bring the long-lived surfaces in line with what should show: nothing, a panel or the OSD.
    fn show(&mut self) -> Task<Message> {
        let want = match (self.open, self.osd) {
            (Some(p), _) => Some(Pop::Panel(p)),
            (None, Some(_)) => Some(Pop::Osd),
            _ => None,
        };
        if self.shown == want {
            return Task::none();
        }
        let was = self.shown;
        self.shown = want;
        self.place(was, want)
    }

    /// Resize / show / hide the surfaces for the change `was` -> `want`.
    fn place(&self, was: Option<Pop>, want: Option<Pop>) -> Task<Message> {
        let mut t = vec![];
        let panel = |x: Option<Pop>| matches!(x, Some(Pop::Panel(_)));
        // the click-outside catcher: every panel but the screenshot tool (it is the whole screen)
        let scrimmed = |x: Option<Pop>| matches!(x, Some(Pop::Panel(p)) if p != Panel::Shot);
        let shot = |x: Option<Pop>| x == Some(Pop::Panel(Panel::Shot));
        if let (Some(id), Some(kind @ Pop::Panel(_)), false) = (self.pop_id, want, shot(want)) {
            t.extend(reveal(id, self.pop_settings(kind)));
        } else if let (Some(id), true) = (self.pop_id, panel(was) && !shot(was)) {
            t.extend(conceal(id));
        }
        if let (Some(id), true) = (self.shot_id, shot(want)) {
            // over the bar too
            t.push(Task::done(Message::ExclusiveZoneChange { id, zone_size: -1 }));
            t.extend(reveal(id, self.pop_settings(Pop::Panel(Panel::Shot))));
        } else if let (Some(id), true) = (self.shot_id, shot(was)) {
            t.extend(conceal(id));
        }
        if let (Some(id), Some(Pop::Osd)) = (self.osd_id, want) {
            t.extend(reveal(id, self.pop_settings(Pop::Osd)));
        } else if let (Some(id), Some(Pop::Osd)) = (self.osd_id, was) {
            t.extend(conceal(id));
        }
        if let Some(id) = self.scrim_id {
            if scrimmed(want) && !scrimmed(was) {
                // exclusive zone 0 keeps it off the bar, so another bar button still
                // switches panels in one click
                t.push(Task::done(Message::AnchorSizeChange { id, anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right, size: (0, 0) }));
                t.push(Task::done(Message::SetInputRegion { id, callback: region(true) }));
            } else if !scrimmed(want) && scrimmed(was) {
                t.extend(conceal(id));
            }
        }
        if want == Some(Pop::Panel(Panel::Launcher)) {
            t.push(iced::widget::operation::focus(iced::widget::Id::new(SEARCH)));
        }
        if want == Some(Pop::Panel(Panel::Clipboard)) {
            t.push(iced::widget::operation::focus(iced::widget::Id::new(CLIPSEARCH)));
        }
        Task::batch(t)
    }

    // ------------------------------------------------------------------ update

    fn update(&mut self, msg: Message) -> Task<Message> {
        let t = self.update_inner(msg);
        // a list panel is as tall as its rows: when they change while it shows (a Wi-Fi
        // scan, a device plugged in), the surface follows
        match (self.shown, self.pop_id) {
            (Some(Pop::Panel(panel @ (Panel::Sound | Panel::Wifi | Panel::Bluetooth))), Some(id)) => {
                let m = if self.p.blur { 0 } else { 18 };
                let h = self.panel_height(panel) + 2 * m;
                if h != self.fit_h {
                    self.fit_h = h;
                    let w = self.panel_width(panel) as u32 + 2 * m;
                    return Task::batch([t, Task::done(Message::SizeChange { id, size: (w, h) })]);
                }
                t
            }
            _ => {
                self.fit_h = 0;
                t
            }
        }
    }

    fn update_inner(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Sway(tick) => {
                let mut t = vec![Task::perform(sway::read(), Message::SwayState)];
                if let Some(cmd) = tick.as_deref().and_then(|s| s.strip_prefix("olafbar:")) {
                    t.push(self.remote(cmd));
                }
                return Task::batch(t);
            }
            Message::SwayState(s) => {
                if let Some(s) = s {
                    self.sway = s;
                }
            }
            Message::Outputs(o) => {
                if let Some(o) = o.iter().filter(|o| o.active && o.height > 0).min_by_key(|o| o.height) {
                    self.screen_h = (o.height as f64 / o.scale) as u32;
                    self.screen_w = (o.width as f64 / o.scale) as u32;
                    // hairlines are one screen pixel: restyle when the scale changes
                    if (ui::scale() as f64 - o.scale).abs() > 0.001 {
                        ui::set_scale(o.scale);
                        self.p = Palette::from_theme(&self.theme).for_compositor(self.fx).for_wallpaper(self.wall_top);
                    }
                }
                if let Some(f) = o.iter().find(|o| o.focused) {
                    self.shot_out = (f.x, f.y);
                }
            }
            Message::Tick => {
                if let Some(c) = &mut self.confirm {
                    if c.waiting.is_none() && c.empty() && c.at.elapsed() >= Duration::from_secs(CONFIRM_SECS) {
                        return Task::done(Message::DoPower(c.act));
                    }
                    if c.last_scan.elapsed() >= Duration::from_millis(900) {
                        c.last_scan = Instant::now();
                        return Task::perform(session::scan(), Message::Scanned);
                    }
                }
                // theme hot-reload
                if Theme::stamp() != self.stamp {
                    return self.reload_theme();
                }
                if let Some((_, at)) = self.osd {
                    if at.elapsed() > Duration::from_millis(1400) {
                        self.osd = None;
                        return self.show();
                    }
                }
            }
            Message::WallCheck => {
                // the wallpaper changed (Settings, olafctl, the theme strip): measure it again
                let now = ui::assets::current_wallpaper();
                if now != self.wall {
                    self.wall = now.clone();
                    return Task::perform(async move { now.as_deref().and_then(|w| ui::assets::top_brightness(w, 0.08)) }, Message::WallTop);
                }
            }
            Message::WallTop(b) => {
                self.wall_top = b;
                self.p = Palette::from_theme(&self.theme).for_compositor(self.fx).for_wallpaper(b);
            }
            Message::Poll => {
                let full = matches!(self.open, Some(Panel::Wifi));
                let nearby = matches!(self.open, Some(Panel::Bluetooth));
                let overview = if self.open == Some(Panel::Workspaces) { Task::perform(sway::overview(), Message::Overview) } else { Task::none() };
                return Task::batch([
                    overview,
                    Task::perform(audio::read(), Message::Audio),
                    Task::perform(async move { if full { net::read_full(false).await } else { net::read().await } }, Message::Net),
                    Task::perform(bt::read(nearby), Message::Bt),
                    Task::perform(power::read(), Message::Power),
                ]);
            }
            Message::Audio(a) => self.audio = a,
            Message::NetFresh(n) => {
                self.wifi_scan = None;
                self.net = n;
            }
            Message::Net(n) => {
                // keep the list when a cheap poll comes back without one
                let keep = !n.listed;
                let nets = std::mem::take(&mut self.net.networks);
                self.net = n;
                if keep {
                    self.net.networks = nets;
                }
            }
            Message::Bt(b) => self.bt = b,
            Message::Power(p) => self.power = p,

            Message::Toggle(panel) => {
                return if self.open == Some(panel) { self.close() } else { self.open(panel) };
            }
            Message::Close => return self.close(),
            Message::Noop => {}
            Message::Key(k) => return self.key(k),
            Message::CtrlKey(k) => {
                if self.open == Some(Panel::Clipboard) && matches!(&k, keyboard::Key::Character(c) if c.eq_ignore_ascii_case("p")) {
                    return Task::done(Message::ClipPin);
                }
                return self.key(k);
            }
            Message::ClipQuery(q) => {
                self.clip_q = q;
                self.sel = 0;
            }
            Message::ClipSelect(i) => {
                if i == self.sel {
                    return Task::done(Message::ClipCopy);
                }
                self.sel = i;
            }
            Message::ClipCopy => {
                if let Some(e) = self.clip_shown().get(self.sel) {
                    let id = e.id.clone();
                    return Task::batch([Task::perform(clip::copy(id), Message::ClipCopied), self.close()]);
                }
            }
            Message::ClipCopied(_) => {}
            Message::ClipRemove => {
                if let Some(e) = self.clip_shown().get(self.sel) {
                    clip::remove(&e.id);
                    self.clips = clip::list();
                    self.sel = self.sel.min(self.clip_shown().len().saturating_sub(1));
                }
            }
            Message::ClipPin => {
                if let Some(e) = self.clip_shown().get(self.sel) {
                    let (id, on) = (e.id.clone(), !e.pinned);
                    clip::set_pinned(&id, on);
                    self.clips = clip::list();
                    // keep the same entry selected where it moved to
                    self.sel = self.clip_shown().iter().position(|e| e.id == id).unwrap_or(0);
                }
            }

            Message::Goto(n) => return Task::perform(sway::goto(n), Message::Done),
            Message::Jump(n) => return Task::batch([Task::perform(sway::goto(n), Message::Done), self.close()]),
            Message::Preview(n) => self.wsel = n,
            Message::Overview(v) => self.views = v,
            Message::SetLayout(id) => {
                self.sway.layout = id.to_string();
                return Task::batch([Task::perform(sway::set_layout(id.into()), Message::Done), self.close()]);
            }

            Message::Query(q) => {
                self.query = q;
                self.sel = 0;
            }
            Message::Activate(i) => {
                if let Some(it) = self.results().into_iter().nth(i) {
                    return Task::done(it.msg);
                }
            }
            Message::LaunchApp(i) => {
                if let Some(a) = self.apps.get(i) {
                    apps::record(&a.id);
                    // started directly (argv), not through sway's command parser
                    apps::launch(a);
                    return self.close();
                }
            }
            Message::Copy(s) => {
                sys::spawn("wl-copy", &[&s]);
                return self.close();
            }

            Message::Volume(v) => {
                self.vol_drag = Some(v);
                self.audio.volume = v;
                return Task::perform(audio::set_volume(v), Message::Done);
            }
            Message::VolumeDone => {
                self.vol_drag = None;
                return Task::perform(audio::read(), Message::Audio);
            }
            Message::Mute => {
                self.audio.muted = !self.audio.muted;
                return Task::perform(audio::toggle_mute(), |_| Message::VolumeDone);
            }
            Message::Sink(id) => return Task::perform(audio::set_default(id), |_| Message::VolumeDone),
            Message::Brightness(v) => {
                self.bright_drag = Some(v);
                self.power.brightness = Some(v);
                return Task::perform(power::set_brightness(v), Message::Done);
            }
            Message::BrightnessDone => self.bright_drag = None,
            Message::Profile(pr) => {
                self.power.profile = Some(pr.clone());
                return Task::perform(power::set_profile(pr), |_| Message::Poll);
            }

            Message::WifiPower(on) => {
                self.net.wifi_enabled = on;
                return Task::perform(net::set_wifi(on), |_| Message::Poll);
            }
            Message::PickNetwork(ssid, known, secure) => {
                self.net_msg = None;
                if known || !secure {
                    self.net_msg = Some(format!("Joining {ssid}…"));
                    return Task::perform(net::connect(ssid, None, known), Message::Joined);
                }
                if self.pw_for.as_deref() == Some(ssid.as_str()) {
                    self.pw_for = None;
                    return Task::none();
                }
                self.pw_for = Some(ssid);
                self.pw.clear();
                return iced::widget::operation::focus(iced::widget::Id::new(PASSWORD));
            }
            Message::Password(s) => self.pw = s,
            Message::Join => {
                if let Some(ssid) = self.pw_for.clone() {
                    self.net_msg = Some(format!("Joining {ssid}…"));
                    let pw = std::mem::take(&mut self.pw);
                    return Task::perform(net::connect(ssid, Some(pw), false), Message::Joined);
                }
            }
            Message::Joined(r) => {
                self.net_msg = r.err();
                if self.net_msg.is_none() {
                    self.pw_for = None;
                }
                return Task::perform(net::read_full(false), Message::Net);
            }
            Message::BtPower(on) => {
                self.bt.powered = on;
                return Task::perform(bt::set_power(on), |_| Message::Poll);
            }
            Message::BtDevice(mac, paired, connected) => {
                let f = async move { if connected { bt::disconnect(mac).await } else { bt::connect(mac, paired).await } };
                return Task::perform(f, |_| Message::Poll);
            }

            Message::Settings(page) => {
                sys::spawn("olafsettings", &["--page", page]);
                return self.close();
            }
            Message::Lock => {
                power::lock();
                return self.close();
            }
            // ask first: one click (or Enter in the launcher) never ends the session
            Message::Logout => return self.ask(PowerAct::Logout),
            Message::Reboot => return self.ask(PowerAct::Reboot),
            Message::Poweroff => return self.ask(PowerAct::Poweroff),
            Message::Scanned(now) => {
                let Some(c) = &mut self.confirm else { return Task::none() };
                let mut ask = vec![];
                if let Some(wt) = &mut c.waiting {
                    // gone since the last look: closed
                    for old in c.items.iter().flatten() {
                        if !now.iter().any(|n| n.id == old.id && (old.id != 0 || n.app == old.app)) {
                            wt.closed.push(old.clone());
                        }
                    }
                    // a terminal whose job finished, and windows opened meanwhile: ask them too
                    for n in &now {
                        if n.id != 0 && n.kind != Kind::Busy && !wt.asked.contains_key(&n.id) {
                            wt.asked.insert(n.id, Instant::now());
                            ask.push(n.id);
                        }
                    }
                    if now.is_empty() {
                        let act = c.act;
                        c.items = Some(now);
                        return Task::done(Message::DoPower(act));
                    }
                }
                c.items = Some(now);
                return Task::batch(ask.into_iter().map(|id| Task::perform(session::close(id), Message::Done)));
            }
            Message::Gracefully => {
                let Some(c) = &mut self.confirm else { return Task::none() };
                if c.waiting.is_some() {
                    return Task::none();
                }
                let items = c.items.clone().unwrap_or_default();
                if items.is_empty() && c.items.is_some() {
                    return Task::done(Message::DoPower(c.act));
                }
                // every window but a terminal still running its job gets the polite close request
                let ids: Vec<i64> = items.iter().filter(|i| i.id != 0 && i.kind != Kind::Busy).map(|i| i.id).collect();
                c.waiting = Some(Waiting { asked: ids.iter().map(|id| (*id, Instant::now())).collect(), closed: vec![] });
                c.last_scan = Instant::now();
                return Task::batch(ids.into_iter().map(|id| Task::perform(session::close(id), Message::Done)));
            }
            Message::PowerShow(id) => {
                // focus it and step aside; while nudging, the card comes back with ⏻
                let waiting = self.confirm.as_ref().is_some_and(|c| c.waiting.is_some());
                let t = if waiting {
                    if let Some(c) = &mut self.confirm {
                        c.hidden = true;
                    }
                    self.open = None;
                    self.show()
                } else {
                    self.close()
                };
                return Task::batch([t, Task::perform(session::show(id), Message::Done)]);
            }
            Message::PowerForce(pid) => session::force_quit(pid),
            Message::DoPower(act) => {
                self.confirm = None;
                let t = self.close();
                return match act {
                    PowerAct::Logout => Task::batch([t, Task::perform(power::logout(), Message::Done)]),
                    PowerAct::Reboot => { power::reboot(); t }
                    PowerAct::Poweroff => { power::poweroff(); t }
                };
            }
            Message::Done(_) => {}
            Message::Spin => {}
            Message::ApplyTheme(i) => {
                if self.theme_busy.is_some() {
                    return Task::none();
                }
                let Some((path, _)) = self.themes.get(i) else { return Task::none() };
                self.sel = i;
                self.theme_busy = Some((i, Instant::now()));
                let f = path.to_string_lossy().to_string();
                // the same code path as Settings' Apply (one place that knows how)
                return Task::perform(async move { sys::act_for("olafsettings", &["--apply-file", &f], 30).await }, Message::ThemeApplied);
            }
            Message::ThemeApplied(_) => {
                self.theme_busy = None;
                self.theme_file = chosen_theme_file();
                return self.reload_theme();
            }
            Message::ShotMode(m) => {
                self.shot_mode = m;
                self.shot_sel = (m == shot::Mode::Screen).then(|| iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(self.screen_w as f32, self.screen_h as f32)));
            }
            Message::ShotSelect(r) => self.shot_sel = Some(r),
            Message::Capture(c) => return self.capture(c),
            _ => {} // layer-shell actions are handled by iced_layershell
        }
        Task::none()
    }

    /// Commands sent through `swaymsg -t send_tick olafbar:<cmd>`.
    fn remote(&mut self, cmd: &str) -> Task<Message> {
        // the power card (Super+Shift+E, scripts): it asks, never acts at once
        match cmd {
            // Settings applied a theme: restyle now instead of on the next 5 s tick
            "reload" => return self.reload_theme(),
            "poweroff" => return self.ask(PowerAct::Poweroff),
            "reboot" => return self.ask(PowerAct::Reboot),
            "logout" => return self.ask(PowerAct::Logout),
            _ => {}
        }
        let panel = match cmd {
            "keys" => Some(Panel::Keys),
            "launcher" => Some(Panel::Launcher),
            "layout" => Some(Panel::Layout),
            "workspaces" => Some(Panel::Workspaces),
            "control" => Some(Panel::Control),
            "wifi" => Some(Panel::Wifi),
            "bluetooth" => Some(Panel::Bluetooth),
            "battery" => Some(Panel::Battery),
            "sound" => Some(Panel::Sound),
            "overview" => Some(Panel::Overview),
            "themes" => Some(Panel::Themes),
            "shot" => Some(Panel::Shot),
            "clipboard" => Some(Panel::Clipboard),
            _ => None,
        };
        if let Some(p) = panel {
            return if self.open == Some(p) { self.close() } else { self.open(p) };
        }
        let kind = match cmd {
            "osd-volume" => Osd::Volume,
            "osd-brightness" => Osd::Brightness,
            _ => return Task::none(),
        };
        let fresh = self.osd.is_none() && self.open.is_none();
        self.osd = Some((kind, Instant::now()));
        let read = match kind {
            Osd::Volume => Task::perform(audio::read(), Message::Audio),
            Osd::Brightness => Task::perform(power::read(), Message::Power),
        };
        if fresh { Task::batch([read, self.show()]) } else { read }
    }

    fn open(&mut self, panel: Panel) -> Task<Message> {
        self.open = Some(panel);
        self.osd = None;
        self.net_msg = None;
        // sizes depend on what the panel will list: load first, then show
        let mut t = vec![Task::perform(sway::outputs(), Message::Outputs)];
        match panel {
            Panel::Launcher => {
                self.query.clear();
                self.sel = 0;
                self.apps = apps::list();
                self.hist = apps::history();
                t.push(iced::widget::operation::focus(iced::widget::Id::new(SEARCH)));
            }
            Panel::Layout => {
                self.sel = layout::LAYOUTS.iter().position(|l| l.id == self.sway.layout).unwrap_or(0);
            }
            Panel::Workspaces | Panel::Overview => {
                self.wsel = self.focused_num();
                t.push(Task::perform(sway::overview(), Message::Overview));
            }
            Panel::Themes => {
                self.themes = ui::assets::appearance_files().into_iter().filter_map(|f| Theme::load_from(&f).map(|t| (f, t))).collect();
                self.theme_file = chosen_theme_file();
                self.sel = self.themes.iter().position(|(f, _)| Some(f) == self.theme_file.as_ref()).unwrap_or(0);
            }
            Panel::Clipboard => {
                self.clips = clip::list();
                self.clip_q.clear();
                self.sel = 0;
                t.push(iced::widget::operation::focus(iced::widget::Id::new(CLIPSEARCH)));
            }
            Panel::Shot => {
                self.shot_mode = shot::Mode::Region;
                self.shot_sel = None;
                t.push(Task::perform(sway::overview(), Message::Overview));
            }
            Panel::Wifi => {
                // the cached list shows at once; a spinner runs until this fresh scan is back
                self.wifi_scan = Some(Instant::now());
                t.push(Task::perform(net::read_full(true), Message::NetFresh))
            }
            Panel::Bluetooth => t.push(Task::perform(
                async {
                    let quick = bt::read(true).await;
                    if quick.powered {
                        bt::scan(4).await;
                    }
                    bt::read(true).await
                },
                Message::Bt,
            )),
            _ => t.push(Task::done(Message::Poll)),
        }
        t.insert(0, self.show());
        Task::batch(t)
    }

    /// Show "Shut down?" (or Restart / Log out) in place of whatever panel is open.
    fn ask(&mut self, act: PowerAct) -> Task<Message> {
        // already nudging apps to close (card hidden by Show): bring it back as it is
        match &mut self.confirm {
            Some(c) if c.waiting.is_some() => c.hidden = false,
            _ => self.confirm = Some(Confirm::new(act)),
        }
        let open = self.open(Panel::Confirm);
        Task::batch([open, Task::perform(session::scan(), Message::Scanned)])
    }

    fn close(&mut self) -> Task<Message> {
        if self.open.is_none() && self.osd.is_none() {
            return Task::none();
        }
        self.open = None;
        self.osd = None;
        self.pw_for = None;
        self.confirm = None;   // closing the card = Cancel (apps already closed stay closed)
        self.show()
    }

    fn key(&mut self, k: keyboard::Key) -> Task<Message> {
        use keyboard::key::Named;
        // launcher and layout menu share the same keys: arrows move, Enter applies, Esc closes
        match self.open {
            Some(Panel::Workspaces) => return self.overview_key(k, 0),
            Some(Panel::Overview) => return self.overview_key(k, self.overview_cols()),
            Some(Panel::Themes) => return self.themes_key(k),
            Some(Panel::Shot) => return self.shot_key(k),
            Some(Panel::Clipboard) => return self.clip_key(k),
            Some(Panel::Confirm) => {
                return match k {
                    keyboard::Key::Named(Named::Escape) => self.close(),
                    keyboard::Key::Named(Named::Enter) => match &self.confirm {
                        Some(c) if c.waiting.is_none() => Task::done(Message::Gracefully),
                        _ => Task::none(),
                    },
                    _ => Task::none(),
                };
            }
            _ => {}
        }
        let len = match self.open {
            Some(Panel::Launcher) => self.results().len(),
            Some(Panel::Layout) => layout::LAYOUTS.len(),
            _ => 0,
        };
        match k {
            keyboard::Key::Named(Named::Escape) => return self.close(),
            // the layout picker is a grid: up/down jump a row, left/right a cell
            keyboard::Key::Named(Named::ArrowDown) if len > 0 => {
                let step = if self.open == Some(Panel::Layout) { LAYOUT_COLS } else { 1 };
                if self.sel + step < len { self.sel += step } else if step == 1 { self.sel = len - 1 }
            }
            keyboard::Key::Named(Named::ArrowUp) if len > 0 => {
                let step = if self.open == Some(Panel::Layout) { LAYOUT_COLS } else { 1 };
                if self.sel >= step { self.sel -= step } else if step == 1 { self.sel = 0 }
            }
            keyboard::Key::Named(Named::ArrowRight) if self.open == Some(Panel::Layout) => self.sel = (self.sel + 1).min(len - 1),
            keyboard::Key::Named(Named::ArrowLeft) if self.open == Some(Panel::Layout) => self.sel = self.sel.saturating_sub(1),
            // (the launcher's Enter comes from its search field's on_submit)
            keyboard::Key::Named(Named::Enter) if self.open == Some(Panel::Layout) => {
                return Task::done(Message::SetLayout(layout::LAYOUTS[self.sel.min(len - 1)].id));
            }
            _ => {}
        }
        Task::none()
    }

    /// Overview keys: ←/→ browse workspaces (↑/↓ a row in a grid of `cols`), Enter
    /// (or 1-9) goes there, Esc closes.
    fn overview_key(&mut self, k: keyboard::Key, cols: usize) -> Task<Message> {
        use keyboard::key::Named;
        let nums = self.ws_nums();
        let at = nums.iter().position(|n| *n == self.wsel).unwrap_or(0);
        match k {
            keyboard::Key::Named(Named::Escape) => return self.close(),
            keyboard::Key::Named(Named::ArrowLeft) => self.wsel = nums[at.saturating_sub(1)],
            keyboard::Key::Named(Named::ArrowRight) => self.wsel = nums[(at + 1).min(nums.len() - 1)],
            keyboard::Key::Named(Named::ArrowUp) if cols > 0 && at >= cols => self.wsel = nums[at - cols],
            keyboard::Key::Named(Named::ArrowDown) if cols > 0 && at + cols < nums.len() => self.wsel = nums[at + cols],
            keyboard::Key::Named(Named::Enter) => return Task::done(Message::Jump(self.wsel)),
            keyboard::Key::Character(c) => {
                if let Some(d) = c.parse::<i32>().ok().filter(|d| (1..=9).contains(d)) {
                    return Task::done(Message::Jump(d));
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// Theme strip keys: ←/→ pick, Enter applies, Esc closes.
    fn themes_key(&mut self, k: keyboard::Key) -> Task<Message> {
        use keyboard::key::Named;
        let n = self.themes.len();
        match k {
            keyboard::Key::Named(Named::Escape) => return self.close(),
            keyboard::Key::Named(Named::ArrowLeft) => self.sel = self.sel.saturating_sub(1),
            keyboard::Key::Named(Named::ArrowRight) if n > 0 => self.sel = (self.sel + 1).min(n - 1),
            keyboard::Key::Named(Named::Enter) if n > 0 => return Task::done(Message::ApplyTheme(self.sel)),
            _ => {}
        }
        Task::none()
    }

    /// Screenshot keys: Enter copies, S saves, E edits; R / W / F pick region, window
    /// or full screen; Esc cancels.
    fn shot_key(&mut self, k: keyboard::Key) -> Task<Message> {
        use keyboard::key::Named;
        match k {
            keyboard::Key::Named(Named::Escape) => return self.close(),
            keyboard::Key::Named(Named::Enter) => return Task::done(Message::Capture(Capture::Copy)),
            keyboard::Key::Character(c) => match c.as_str() {
                "s" => return Task::done(Message::Capture(Capture::Save)),
                "e" if self.has_swappy => return Task::done(Message::Capture(Capture::Edit)),
                "r" => return Task::done(Message::ShotMode(shot::Mode::Region)),
                "w" => return Task::done(Message::ShotMode(shot::Mode::Window)),
                "f" => return Task::done(Message::ShotMode(shot::Mode::Screen)),
                _ => {}
            },
            _ => {}
        }
        Task::none()
    }

    /// Hide the tool, give the compositor a moment to drop it from the screen, then
    /// grab the selection with grim: to the clipboard, to ~/Pictures/Screenshots, or
    /// into swappy to mark it up. A notification says where it went.
    fn capture(&mut self, c: Capture) -> Task<Message> {
        let Some(r) = self.shot_sel else { return Task::none() };
        let g = format!("{},{} {}x{}", self.shot_out.0 + r.x.round() as i32, self.shot_out.1 + r.y.round() as i32, r.width.round() as i32, r.height.round() as i32);
        let dir = ui::home().join("Pictures/Screenshots");
        let file = dir.join(format!("Screenshot {}.png", Local::now().format("%Y-%m-%d %H.%M.%S")));
        let hide = self.close();
        let job = Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(220)).await;
                let (d, f) = (dir.to_string_lossy().to_string(), file.to_string_lossy().to_string());
                match c {
                    Capture::Copy => {
                        if sys::pipe("grim", &["-g", &g, "-"], "wl-copy", &["-t", "image/png"], true).await {
                            sys::spawn("notify-send", &["-a", "Screenshot", "-i", "camera-photo", "Screenshot copied", "Paste it anywhere."]);
                        }
                    }
                    Capture::Save => {
                        let _ = std::fs::create_dir_all(&d);
                        if sys::act("grim", &["-g", &g, &f]).await {
                            sys::spawn("notify-send", &["-a", "Screenshot", "-i", &f, "Screenshot saved", &format!("Pictures/Screenshots/{}", file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())]);
                        }
                    }
                    // swappy stays open until you close it: detach
                    Capture::Edit => {
                        sys::pipe("grim", &["-g", &g, "-"], "swappy", &["-f", "-"], false).await;
                    }
                }
                true
            },
            Message::Done,
        );
        Task::batch([hide, job])
    }

    /// theme.toml changed (hot-reload, or the strip applied one): restyle everything.
    fn reload_theme(&mut self) -> Task<Message> {
        self.stamp = Theme::stamp();
        self.theme = Theme::load();
        self.p = Palette::from_theme(&self.theme).for_compositor(self.fx).for_wallpaper(self.wall_top);
        let h = strip_height(&self.p);
        let mut t = vec![load_fonts(&self.theme)];
        if let Some(id) = self.bar_id {
            t.push(Task::done(Message::SizeChange { id, size: (0, h) }));
            t.push(Task::done(Message::MarginChange { id, margin: strip_margin(&self.p) }));
            t.push(Task::done(Message::ExclusiveZoneChange { id, zone_size: bar_zone(&self.p) }));
        }
        // re-place whatever shows so it picks up new sizes and margins
        t.push(self.place(None, self.shown));
        Task::batch(t)
    }

    fn focused_num(&self) -> i32 {
        self.sway.workspaces.iter().find(|w| w.focused).map(|w| w.num).unwrap_or(1)
    }

    /// Workspaces 1-5 always, plus any higher ones in use.
    fn ws_nums(&self) -> Vec<i32> {
        let mut nums: Vec<i32> = (1..=5).collect();
        nums.extend(self.sway.workspaces.iter().map(|w| w.num).filter(|n| *n > 5));
        nums.sort();
        nums.dedup();
        nums
    }

    fn layout_of_ws(&self, n: i32) -> String {
        self.views.iter().find(|v| v.num == n).map(|v| v.layout.clone()).unwrap_or_else(|| sway::layout_of(&n.to_string()))
    }

    /// Preview size inside the overview card (screen-shaped).
    fn preview_size(&self) -> (f32, f32) {
        let w = self.panel_width(Panel::Workspaces) - 24.0;
        let aspect = self.screen_h.max(1) as f32 / self.screen_w.max(1) as f32;
        (w, (w * aspect).clamp(160.0, 340.0))
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(|| iced::stream::channel(32, async |out| sys::sway::watch(out).await)).map(Message::Sway),
            // every wake-up costs a redraw, so stay quiet when nothing is open:
            // the clock only shows minutes, the OSD needs its 1.4 s timeout
            iced::time::every(if self.osd.is_some() || self.confirm.is_some() { Duration::from_millis(250) } else { Duration::from_secs(5) })
                .map(|_| Message::Tick),
            iced::time::every(Duration::from_secs(if self.open.is_some() { 2 } else { 10 })).map(|_| Message::Poll),
            // one readlink: a new wallpaper re-picks the bar's tint within 2 s
            iced::time::every(Duration::from_secs(2)).map(|_| Message::WallCheck),
        ];
        if self.theme_busy.is_some() || (self.wifi_scan.is_some() && self.open == Some(Panel::Wifi)) {
            subs.push(iced::time::every(Duration::from_millis(33)).map(|_| Message::Spin));
        }
        if self.open.is_some() {
            // every key press, also the ones the search field captured
            // (keyboard::listen only sees ignored keys, so Esc never closed the launcher),
            subs.push(iced::event::listen_with(|e, _status, _window| match e {
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    Some(if modifiers.control() && matches!(key, keyboard::Key::Character(_)) { Message::CtrlKey(key) } else { Message::Key(key) })
                }
                _ => None,
            }));
        }
        Subscription::batch(subs)
    }

    // ------------------------------------------------------------------ launcher results

    fn results(&self) -> Vec<Item> {
        let q = self.query.trim().to_lowercase();
        let mut out = vec![];
        if let Some(v) = calc::eval(&q) {
            let s = calc::fmt(v);
            out.push(Item { group: "Calculator", icon: "calc", tile: None, title: format!("= {s}"), sub: "Enter copies the result".into(), msg: Message::Copy(s) });
        }
        let mut scored: Vec<(f32, usize)> = self.apps.iter().enumerate().map(|(i, a)| (apps::score(a, &q, &self.hist), i)).filter(|(s, _)| *s > 0.0).collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, i) in scored.into_iter().take(if q.is_empty() { 6 } else { 8 }) {
            let a = &self.apps[i];
            out.push(Item { group: "Apps", icon: "app", tile: Some(i), title: a.name.clone(), sub: if a.comment.is_empty() { a.exec.clone() } else { a.comment.clone() }, msg: Message::LaunchApp(i) });
        }
        if q.is_empty() {
            return out;
        }
        for l in layout::LAYOUTS {
            if l.name.to_lowercase().contains(&q) || l.id.contains(&q) || "layout".starts_with(&q) {
                out.push(Item { group: "Layouts", icon: "grid", tile: None, title: l.name.to_string(), sub: "Use for this workspace".into(), msg: Message::SetLayout(l.id) });
            }
        }
        for (page, name, ic) in PAGES {
            if name.to_lowercase().contains(&q) || page.contains(&q) {
                out.push(Item { group: "Settings", icon: ic, tile: None, title: name.to_string(), sub: "Open in Settings".into(), msg: Message::Settings(page) });
            }
        }
        for (name, ic, m) in [("Lock screen", "lock", Message::Lock), ("Log out", "logout", Message::Logout), ("Restart", "restart", Message::Reboot), ("Shut down", "power", Message::Poweroff)] {
            if name.to_lowercase().contains(&q) {
                out.push(Item { group: "System", icon: ic, tile: None, title: name.into(), sub: String::new(), msg: m });
            }
        }
        out
    }

    // ------------------------------------------------------------------ view

    fn view(&self, id: Id) -> Element<'_, Message> {
        let p = self.p;
        if Some(id) == self.bar_id {
            return container(self.bar()).into();
        }
        let kind = match self.shown {
            Some(Pop::Panel(_)) if Some(id) == self.scrim_id => {
                return mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::Close).into();
            }
            Some(Pop::Panel(Panel::Shot)) if Some(id) == self.shot_id => return self.shot_view(),
            Some(k @ Pop::Panel(_)) if Some(id) == self.pop_id => k,
            Some(Pop::Osd) if Some(id) == self.osd_id => Pop::Osd,
            // hidden surface: one transparent pixel
            _ => return Space::new().into(),
        };
        let m = if p.blur { 0.0 } else { 18.0 };
        let body: Element<Message> = match kind {
            Pop::Osd => self.osd_view(),
            Pop::Panel(Panel::Keys) => self.keys(),
            Pop::Panel(panel) => {
                let width = self.panel_width(panel);
                let content = self.panel(panel);
                // the Control Center tries the layered look: raised card, inset wells, raised controls
                let card = if panel == Panel::Control { container(content).style(ui::cc_panel(p, p.r_lg)) } else { container(content).style(ui::glass(p, p.r_lg)) };
                let card = if panel == Panel::Themes { card.padding([14, 16]).width(Length::Fill) } else { card.padding(if panel == Panel::Overview { 16 } else { 12 }).width(width) };
                // the clipboard card fills its surface: list and preview stretch to it. With
                // compositor blur every card fills its surface too: SwayFX frosts the whole
                // surface (cut to its rounded corners), so a shorter card would leave a
                // frosted empty box under it
                let card = if panel == Panel::Clipboard || p.blur { card.height(Length::Fill) } else { card };
                mouse_area(card).on_press(Message::Noop).into()
            }
        };
        // the card sits at the top; any transparent rest of the surface closes on click
        let holder = container(body).padding(m).width(Length::Fill).height(Length::Fill);
        let holder = if matches!(kind, Pop::Panel(Panel::Keys | Panel::Overview | Panel::Themes | Panel::Confirm | Panel::Clipboard)) { holder.center(Length::Fill) } else { holder };
        mouse_area(holder).on_press(Message::Close).into()
    }

    fn item<'a>(&self, content: Element<'a, Message>, open: bool, panel: Panel) -> Element<'a, Message> {
        button(container(content).center_y(Length::Fill))
            .height(26)
            .padding([0, 8])
            .style(ui::ghost(self.p, open && self.open == Some(panel)))
            .on_press(Message::Toggle(panel))
            .into()
    }

    fn bar(&self) -> Element<'_, Message> {
        let p = self.p;
        let fg = p.fg;
        let l = layout::by_id(&self.sway.layout);

        // the workspace strip is one big target: it opens the workspace overview
        let nums = row(self.ws_nums().into_iter().map(|n| {
            let ws = self.sway.workspaces.iter().find(|w| w.num == n);
            let focused = ws.map(|w| w.focused).unwrap_or(false);
            let occupied = ws.is_some();
            // empty workspaces stay readable (secondary text, not the disabled tertiary grey)
            let c = if focused { p.on_accent } else if occupied { p.fg } else { p.fg2 };
            let wt = if focused || occupied { iced::font::Weight::Bold } else { iced::font::Weight::Medium };
            container(text(n.to_string()).size(p.t_xs()).color(c).font(Font { weight: wt, ..p.font }))
                .center_x(20)
                .center_y(18)
                .style(ui::fill(if focused { p.accent } else { Color::TRANSPARENT }, p.r_icon))
                .into()
        }))
        .spacing(2)
        .align_y(Alignment::Center);
        let dots = button(container(nums).center_y(Length::Fill))
            .height(26)
            .padding([0, 4])
            .style(ui::ghost(p, self.open == Some(Panel::Workspaces)))
            .on_press(Message::Toggle(Panel::Workspaces));

        let left = row![
            self.item(icons::icon("search", 16.0, fg), true, Panel::Launcher),
            button(container(icons::icon(l.icon, 16.0, p.accent)).center(Length::Fill))
                .height(26)
                .width(36)
                .padding(0)
                .style(ui::accent_soft(p, self.open == Some(Panel::Layout)))
                .on_press(Message::Toggle(Panel::Layout)),
            dots,
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let now = Local::now();
        let clock = self.item(
            row![
                text(now.format("%a %b %-d").to_string()).color(p.fg2),
                text(now.format("%-I:%M %p").to_string()).font(Font { weight: iced::font::Weight::Semibold, ..p.font }),
            ]
            .spacing(6)
            .into(),
            false,
            Panel::Control,
        );

        let mut right = row![
            self.item(icons::icon("palette", 16.0, fg), true, Panel::Themes),
            self.item(icons::icon("help", 16.0, fg), true, Panel::Keys),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        if self.bt.adapter {
            right = right.push(self.item(icons::icon("bt", 16.0, if self.bt.powered { fg } else { p.fg3 }), true, Panel::Bluetooth));
        }
        let net_icon = if self.net.wifi.is_some() { "wifi" } else if self.net.wired { "ethernet" } else if self.net.has_wifi && !self.net.wifi_enabled { "wifi-off" } else { "wifi" };
        let net_col = if self.net.wifi.is_some() || self.net.wired { fg } else { p.fg3 };
        right = right.push(self.item(icons::icon(net_icon, 16.0, net_col), true, Panel::Wifi));
        right = right.push(self.item(icons::icon(vol_icon(&self.audio), 16.0, fg), true, Panel::Sound));
        if self.power.battery.present {
            let b = &self.power.battery;
            let c = if b.pct <= 15 && !b.charging { p.danger } else { fg };
            right = right.push(self.item(row![icons::battery(b.pct, 16.0, c), text(format!("{}%", b.pct)).size(p.t_sm()).color(p.fg2)].spacing(6).align_y(Alignment::Center).into(), true, Panel::Battery));
        }
        right = right.push(self.item(icons::icon("cc", 16.0, fg), true, Panel::Control));

        container(
            row![
                container(left).width(Length::Fill),
                clock,
                container(right).width(Length::Fill).align_right(Length::Fill),
            ]
            .align_y(Alignment::Center),
        )
        .height(BAR_H)
        .padding(Padding { top: 0.0, bottom: 0.0, left: if p.island { 4.0 } else { p.inset.max(4.0) }, right: if p.island { 4.0 } else { p.inset.max(4.0) } })
        .center_y(BAR_H)
        .style(ui::bar_strip(p))
        .into()
    }

    fn panel(&self, panel: Panel) -> Element<'_, Message> {
        match panel {
            Panel::Launcher => self.launcher(),
            Panel::Layout => self.layout_panel(),
            Panel::Workspaces => self.workspaces_panel(),
            Panel::Wifi => self.wifi(),
            Panel::Bluetooth => self.bluetooth(),
            Panel::Sound => self.sound(),
            Panel::Battery => self.battery(),
            Panel::Control => self.control(),
            Panel::Keys => self.keys(),
            Panel::Overview => self.overview_panel(),
            Panel::Themes => self.themes_panel(),
            Panel::Shot => Space::new().into(),
            Panel::Confirm => self.confirm_view(),
            Panel::Clipboard => self.clipboard(),
        }
    }

    fn panel_width(&self, panel: Panel) -> f32 {
        match panel {
            Panel::Launcher | Panel::Layout => 440.0,
            Panel::Workspaces => 480.0,
            Panel::Wifi | Panel::Bluetooth | Panel::Sound => 320.0,
            Panel::Battery => 300.0,
            Panel::Control => 340.0,
            Panel::Keys => 820.0,
            Panel::Confirm => 500.0,
            Panel::Clipboard => 780.0f32.min((self.screen_w as f32 - 2.0 * self.p.inset).max(400.0)),
            Panel::Overview => {
                let (cw, _) = self.overview_card();
                let c = self.overview_cols() as f32;
                c * (cw + 6.0) + (c - 1.0) * 12.0 + 32.0
            }
            Panel::Themes => {
                // just wide enough for every card at full size (and the hints), never wider than the screen
                let n = self.themes.len().max(1) as f32;
                let natural = n * (THEME_W + 6.0) + (n - 1.0) * 18.0 + 40.0;
                natural.max(620.0).min((self.screen_w as f32 - 2.0 * self.p.inset).max(400.0))
            }
            Panel::Shot => self.screen_w as f32,
        }
    }

    /// Height of the pop-up surface for a panel: enough for its tallest state
    /// (lists scroll inside). The card is top-aligned; the rest is transparent.
    fn panel_height(&self, panel: Panel) -> u32 {
        match panel {
            Panel::Launcher => 480,
            // header, rows of 34 px, hints, gaps, padding
            Panel::Layout => (40 + layout::LAYOUTS.len().div_ceil(LAYOUT_COLS) * 36 + 22 + HEAD_GAP as usize + 8 + 24) as u32,
            // header, preview, workspace buttons, hints, gaps, padding
            Panel::Workspaces => (40.0 + self.preview_size().1 + 48.0 + 22.0 + HEAD_GAP + 16.0 + 24.0) as u32,
            Panel::Control => 360,
            // header, rows of (preview + label), hints, gaps, padding
            Panel::Overview => {
                let (_, ph) = self.overview_card();
                let rows = self.ws_nums().len().div_ceil(self.overview_cols()) as f32;
                (44.0 + rows * (ph + 6.0 + 30.0) + (rows - 1.0) * 14.0 + 34.0 + 32.0) as u32
            }
            // header, scene cards (150 + name), hints, padding
            Panel::Themes => (40.0 + self.theme_card().1 + 34.0 + 28.0 + 28.0) as u32,
            Panel::Shot => self.screen_h,
            Panel::Battery => 300,
            // header, slider, label, a row per output, footer, padding
            Panel::Sound => 160 + 46 * self.audio.sinks.len().clamp(1, 6) as u32,
            Panel::Wifi => self.wifi_height(),
            Panel::Bluetooth if !self.bt.adapter || !self.bt.powered => 142,
            Panel::Bluetooth => 460,
            Panel::Keys => self.keys_height(),
            Panel::Confirm => 520,
            Panel::Clipboard => 500.min(self.screen_h.saturating_sub(60)),
        }
    }

    /// Header, wired line, the Wi-Fi rows (up to 12, then the list scrolls), footer.
    fn wifi_height(&self) -> u32 {
        let n = &self.net;
        let mut h = 40 + 46 + 20; // header, footer, padding
        if n.wired {
            h += 46;
        }
        if !n.has_wifi || !n.wifi_enabled {
            return h + 36;
        }
        if n.wifi.is_some() {
            h += 46;
        }
        let others = n.networks.iter().filter(|x| !x.active).take(12).count() as u32;
        h += 28 + if others == 0 { 36 } else { others * 47 };
        if self.pw_for.is_some() {
            h += 44;
        }
        if self.net_msg.is_some() {
            h += 28;
        }
        h.min(460)
    }

    /// Tall enough for every shortcut on a normal screen; on a short one the cards scroll.
    fn keys_height(&self) -> u32 {
        700.min(self.screen_h.saturating_sub(60))
    }

    fn head<'a>(&self, title: &str, trailing: Element<'a, Message>) -> Element<'a, Message> {
        container(row![w::bold(self.p, title.to_string(), self.p.t_md()), w::hspace(), trailing].align_y(Alignment::Center))
            .padding(Padding { top: 2.0, left: 4.0, right: 4.0, bottom: 6.0 })
            .into()
    }

    fn foot<'a>(&self, label: &str, page: &'static str) -> Element<'a, Message> {
        let p = self.p;
        column![
            container(Space::new().height(1)).width(Length::Fill).style(ui::divider(p)),
            button(text(label.to_string()).size(p.size)).width(Length::Fill).padding([6, 8]).style(ui::row_btn(p, false)).on_press(Message::Settings(page)),
        ]
        .spacing(6)
        .padding(Padding { top: 8.0, ..Default::default() })
        .into()
    }

    fn launcher(&self) -> Element<'_, Message> {
        let p = self.p;
        let field = container(
            row![
                icons::icon("search", 16.0, p.fg2),
                text_input("Search apps, settings, layouts…", &self.query)
                    .id(iced::widget::Id::new(SEARCH))
                    .on_input(Message::Query)
                    .on_submit(Message::Activate(self.sel))
                    .size(p.t_md())
                    .padding(0)
                    .style(ui::search(p)),
                w::kbd(p, "esc"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(ui::field_box(p, p.r_card));

        let results = self.results();
        let mut list = column![].spacing(1);
        let mut last = "";
        if results.is_empty() {
            list = list.push(container(text("No results").color(p.fg3)).padding(12));
        }
        for (i, it) in results.into_iter().enumerate() {
            if it.group != last {
                list = list.push(w::label(p, it.group));
                last = it.group;
            }
            let on = i == self.sel;
            let lead: Element<Message> = match &it.tile {
                Some(ai) => {
                    let a = &self.apps[*ai];
                    ui::appicons::app_icon(p, a.asset, apps::icon_file(&a.icon).as_deref(), &a.name, 30.0)
                }
                None => container(icons::icon(it.icon, 16.0, if on { p.on_accent } else { p.accent }))
                    .center(30)
                    .style(ui::fill(if on { Palette::a(Color::WHITE, 0.18) } else { Palette::a(p.accent, 0.18) }, p.r))
                    .into(),
            };
            let sub_c = if on { Palette::a(p.on_accent, 0.8) } else { p.fg2 };
            let mut r = row![lead, column![text(it.title).color(if on { p.on_accent } else { p.fg }), text(it.sub).size(p.t_sm()).color(sub_c)].width(Length::Fill)]
                .spacing(12)
                .align_y(Alignment::Center);
            if on {
                r = r.push(w::kbd(p, "↵"));
            }
            list = list.push(w::row_button(p, r.into(), Some(Message::Activate(i)), on));
        }
        column![field, container(w::vscroll(p, list)).max_height(352), hint_bar(p, "open", "Space")].spacing(4).into()
    }

    /// Same look and controls as the launcher: header pill, grouped rows with a tile,
    /// accent selection with ↵, the hint bar. Arrows move, Enter applies, Esc closes.
    fn layout_panel(&self) -> Element<'_, Message> {
        let p = self.p;
        let cur = self.sway.layout.as_str();
        let header = container(
            row![
                icons::icon("grid", 16.0, p.fg2),
                text("Layout").size(p.t_md()).color(p.fg),
                text(format!("Workspace {}", self.sway.focused)).size(p.t_md()).color(p.fg3).width(Length::Fill),
                w::kbd(p, "esc"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(ui::fill(p.line_a(0.08), p.r_card));

        // compact: two columns of icon + name (no descriptions); arrows move in the grid
        let cell = |i: usize, l: &layout::Layout| -> Element<'_, Message> {
            let on = i == self.sel;
            let fg = if on { p.on_accent } else { p.fg };
            let mut r = row![
                icons::icon(l.icon, 18.0, if on { p.on_accent } else { p.accent }),
                text(l.name).size(p.t_sm()).color(fg).width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            if l.id == cur {
                r = r.push(icons::icon("check", 14.0, if on { p.on_accent } else { p.accent }));
            }
            w::row_button(p, r.into(), Some(Message::SetLayout(l.id)), on)
        };
        let mut list = column![].spacing(2);
        for (k, pair) in layout::LAYOUTS.chunks(LAYOUT_COLS).enumerate() {
            let mut line = row![].spacing(2);
            for (c, l) in pair.iter().enumerate() {
                line = line.push(container(cell(k * LAYOUT_COLS + c, l)).width(Length::FillPortion(1)));
            }
            if pair.len() < LAYOUT_COLS {
                line = line.push(Space::new().width(Length::FillPortion(1)));
            }
            list = list.push(line);
        }
        // the header gets the same space below it as the panel's padding around it
        column![header, column![list, hint_bar(p, "apply", "\\")].spacing(4)].spacing(HEAD_GAP).into()
    }

    /// Workspace overview: the previewed workspace's windows as outlines and big
    /// workspace buttons. ←/→ browse (hover too), Enter or a click goes there.
    fn workspaces_panel(&self) -> Element<'_, Message> {
        let p = self.p;
        let view = self.views.iter().find(|v| v.num == self.wsel).cloned();
        let here = self.wsel == self.focused_num();
        let count = view.as_ref().map(|v| v.windows.len()).unwrap_or(0);
        let header = container(
            row![
                icons::icon("grid", 16.0, p.fg2),
                text(format!("Workspace {}", self.wsel)).size(p.t_md()).color(p.fg).font(Font { weight: iced::font::Weight::Semibold, ..p.font }),
                text(match (here, count) {
                    (true, _) => "current".to_string(),
                    (false, 0) => "empty".to_string(),
                    (false, 1) => "1 window".to_string(),
                    (false, n) => format!("{n} windows"),
                }).size(p.t_sm()).color(p.fg3).width(Length::Fill),
                w::kbd(p, "esc"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(ui::fill(p.line_a(0.08), p.r_card));

        let (pw, ph) = self.preview_size();
        let preview = mouse_area(overview::preview(p, view.as_ref(), (self.screen_w as f32, self.screen_h as f32), (p.island, if p.island { p.inset } else { 0.0 }, BAR_H), pw, ph))
            .on_press(Message::Jump(self.wsel))
            .interaction(iced::mouse::Interaction::Pointer);

        // big workspace buttons: hover previews, click goes there
        let nums = self.ws_nums();
        let bw = ((pw - 6.0 * (nums.len() as f32 - 1.0)) / nums.len() as f32).min(64.0);
        let wss = row(nums.into_iter().map(|n| {
            let sel = n == self.wsel;
            let focused = self.sway.workspaces.iter().any(|w| w.num == n && w.focused);
            let wins = self.views.iter().find(|v| v.num == n).map(|v| v.windows.len()).unwrap_or(0);
            let c = if sel { p.on_accent } else if wins > 0 || focused { p.fg } else { p.fg3 };
            // the workspace's tiling pattern sits inside its button
            let lic = layout::by_id(&self.layout_of_ws(n)).icon;
            let gc = if sel { Palette::a(p.on_accent, 0.85) } else if wins > 0 || focused { p.accent } else { Palette::a(p.fg3, 0.8) };
            let body = column![
                text(n.to_string()).size(p.t_md()).color(c).font(Font { weight: iced::font::Weight::Semibold, ..p.font }),
                icons::icon(lic, 13.0, gc),
            ]
            .spacing(1)
            .align_x(Alignment::Center);
            // window count as dots down the right edge; stops at MAX_DOTS
            const MAX_DOTS: usize = 4;
            let dc = if sel { Palette::a(p.on_accent, 0.85) } else { Palette::a(p.fg, 0.55) };
            let dots = column((0..wins.min(MAX_DOTS)).map(|_| {
                container(Space::new().width(4).height(4))
                    .style(move |_| container::Style { background: Some(dc.into()), border: iced::Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() })
                    .into()
            }))
            .spacing(3);
            let body = row![
                Space::new().width(9),
                container(body).center(Length::Fill),
                container(dots).width(9).center_y(Length::Fill),
            ];
            mouse_area(
                button(body)
                    .width(bw)
                    .height(48)
                    .padding(0)
                    .style(ui::ws_card(p, sel, focused))
                    .on_press(Message::Jump(n)),
            )
            .on_enter(Message::Preview(n))
            .into()
        }))
        .spacing(6);
        let wss = container(wss).center_x(Length::Fill);

        let hints = w::hints(p, &[(&["←", "→"], "workspace"), (&["↵"], "go")]);

        column![header, column![preview, wss, hints].spacing(8)].spacing(HEAD_GAP).into()
    }

    /// (width, height) of a theme card: as big as fits all of them, within reason.
    fn theme_card(&self) -> (f32, f32) {
        let n = self.themes.len().max(1) as f32;
        let avail = self.panel_width(Panel::Themes) - 40.0 - 6.0 * n - (n - 1.0) * 18.0;
        let w = (avail / n).clamp(150.0, THEME_W);
        (w, w * 0.6)
    }

    /// Columns of the all-workspaces overview.
    fn overview_cols(&self) -> usize {
        match self.ws_nums().len() {
            n @ 0..=4 => n.max(1),
            5 | 6 => 3,
            _ => 4,
        }
    }

    /// (width, height) of one workspace miniature in the overview: screen-shaped,
    /// as big as fits on the screen.
    fn overview_card(&self) -> (f32, f32) {
        let c = self.overview_cols() as f32;
        let rows = self.ws_nums().len().div_ceil(self.overview_cols()) as f32;
        let aspect = self.screen_h.max(1) as f32 / self.screen_w.max(1) as f32;
        let by_w = (self.screen_w as f32 - 200.0 - (c - 1.0) * 12.0) / c - 6.0;
        let by_h = ((self.screen_h as f32 - 220.0 - (rows - 1.0) * 14.0) / rows - 36.0) / aspect;
        let w = by_w.min(by_h).clamp(120.0, 340.0);
        (w, w * aspect)
    }

    /// Every workspace at once, centred (Super+O): its windows as outlines, the apps
    /// in it underneath. Arrows / hover pick, Enter or a click goes there.
    fn overview_panel(&self) -> Element<'_, Message> {
        let p = self.p;
        let (cw, ph) = self.overview_card();
        let cols = self.overview_cols();
        let busy = self.views.iter().filter(|v| !v.windows.is_empty()).count();
        let header = container(
            row![
                icons::icon("grid", 16.0, p.fg2),
                text("All workspaces").size(p.t_md()).color(p.fg).font(Font { weight: iced::font::Weight::Semibold, ..p.font }),
                text(match busy { 0 => "nothing open".to_string(), 1 => "1 in use".to_string(), n => format!("{n} in use") }).size(p.t_sm()).color(p.fg3).width(Length::Fill),
                w::kbd(p, "esc"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(ui::fill(p.line_a(0.08), p.r_card));

        let here = self.focused_num();
        let nums = self.ws_nums();
        let mut grid = column![].spacing(14);
        for chunk in nums.chunks(cols) {
            let mut line = row![].spacing(12);
            for &n in chunk {
                let view = self.views.iter().find(|v| v.num == n).cloned();
                let sel = n == self.wsel;
                // the apps in it: the first two names, then a count
                let mut apps: Vec<String> = vec![];
                for w in view.iter().flat_map(|v| v.windows.iter()) {
                    if !apps.contains(&w.app) {
                        apps.push(w.app.clone());
                    }
                }
                let summary = match apps.len() {
                    0 => "Empty".to_string(),
                    1 | 2 => apps.join(", "),
                    k => format!("{}, {} +{}", apps[0], apps[1], k - 2),
                };
                let preview = overview::preview(p, view.as_ref(), (self.screen_w as f32, self.screen_h as f32), (p.island, if p.island { p.inset } else { 0.0 }, BAR_H), cw, ph);
                let ring = if sel { p.accent } else { Color::TRANSPARENT };
                let frame = container(preview).padding(3).style(move |_: &iced::Theme| container::Style {
                    border: iced::Border { color: ring, width: 2.0, radius: (p.r + 4.0).into() },
                    ..Default::default()
                });
                let mut label = row![
                    text(n.to_string()).size(p.t_md()).color(if sel { p.accent } else { p.fg }).font(Font { weight: iced::font::Weight::Bold, ..p.font }),
                    text(summary).size(p.t_sm()).color(p.fg2).wrapping(text::Wrapping::None).width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                if n == here {
                    label = label.push(text("current").size(p.t_xs()).color(p.fg3));
                }
                let card = column![frame, container(label).padding([0, 4])].spacing(6).width(cw + 6.0);
                line = line.push(mouse_area(card).on_enter(Message::Preview(n)).on_press(Message::Jump(n)));
            }
            grid = grid.push(line);
        }

        let hints = w::hints(p, &[(&["←", "→", "↑", "↓"], "pick"), (&["↵"], "go"), (&["1–9"], "jump"), (&[ui::keys::SUPER, "O"], "toggle")]);
        column![header, grid, hints].spacing(14).into()
    }

    /// The appearance strip: every file in the theme folder as a tiny desktop in its
    /// own colours, named after the file. ←/→ pick, Enter or a click applies it.
    fn themes_panel(&self) -> Element<'_, Message> {
        let p = self.p;
        let cur = self.theme_file.as_deref().map(ui::assets::theme_name).unwrap_or_default();
        let header = row![
            icons::icon("palette", 16.0, p.fg2),
            text("Appearance").size(p.t_md()).color(p.fg).font(Font { weight: iced::font::Weight::Semibold, ..p.font }),
            text(cur).size(p.t_sm()).color(p.fg3).width(Length::Fill),
            w::kbd(p, "esc"),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let phase = self.theme_busy.map(|(_, t0)| (t0.elapsed().as_secs_f32() * 1.25).fract()).unwrap_or(0.0);
        let rad = p.r_card.min(12.0);
        let (tw, th) = self.theme_card();
        let cards: Vec<Element<Message>> = self
            .themes
            .iter()
            .enumerate()
            .map(|(i, (f, t))| {
                let on = i == self.sel;
                let in_use = self.theme_file.as_ref() == Some(f);
                let ring = if on { p.accent } else { p.window_edge() };
                let frame = container(w::theme_scene(t, tw, th, rad)).padding(3).style(move |_: &iced::Theme| container::Style {
                    border: iced::Border { color: ring, width: if on { 2.5 } else { 1.0 }, radius: (rad + 3.0).into() },
                    ..Default::default()
                });
                let mut label = row![text(ui::assets::theme_name(f)).size(p.t_sm()).color(if on { p.fg } else { p.fg2 }).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
                if self.theme_busy.is_some_and(|(b, _)| b == i) {
                    label = label.push(w::spinner(p.fg2, 12.0, phase));
                } else if in_use {
                    label = label.push(icons::icon("check", 14.0, p.accent));
                }
                button(column![frame, container(label).padding([0, 4])].spacing(8))
                    .width(tw + 6.0)
                    .padding(0)
                    .style(|_, _| button::Style::default())
                    .on_press_maybe(self.theme_busy.is_none().then_some(Message::ApplyTheme(i)))
                    .into()
            })
            .collect();
        let n = cards.len() as f32;
        let fits = n * (tw + 6.0) + (n - 1.0).max(0.0) * 18.0 <= self.panel_width(Panel::Themes) - 32.0;
        let strip: Element<Message> = if cards.is_empty() {
            container(text(format!("No appearance files in {}", ui::assets::themes_dir().display())).color(p.fg3)).center_x(Length::Fill).center_y(th + 34.0).into()
        } else if fits {
            container(row(cards).spacing(18)).center_x(Length::Fill).into()
        } else {
            scrollable(row(cards).spacing(18))
                .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(4).scroller_width(4)))
                .style(ui::scroller(p))
                .width(Length::Fill)
                .into()
        };
        let hints = w::hints(p, &[(&["←", "→"], "choose"), (&["↵"], "apply"), (&[ui::keys::SUPER, "⇧", "T"], "toggle"), (&[], "Your own themes go in ~/.config/olaf/themes")]);
        column![header, strip, hints].spacing(12).into()
    }

    /// The screenshot tool: the dimmed screen with the selection, and a toolbar.
    fn shot_view(&self) -> Element<'_, Message> {
        let p = self.p;
        let wins: Vec<iced::Rectangle> = self
            .views
            .iter()
            .find(|v| v.focused)
            .map(|v| v.windows.iter().map(|w| iced::Rectangle { x: w.x, y: w.y, width: w.w, height: w.h }).collect())
            .unwrap_or_default();
        let canvas = iced::widget::canvas(shot::Canvas { p, mode: self.shot_mode, sel: self.shot_sel, wins, on_select: Message::ShotSelect })
            .width(Length::Fill)
            .height(Length::Fill);
        let has = self.shot_sel.is_some();
        let mode = |m: shot::Mode, ic: &'static str, label: &'static str| -> Element<Message> {
            let on = self.shot_mode == m;
            button(row![icons::icon(ic, 14.0, if on { p.on_accent } else { p.fg2 }), text(label).size(p.t_sm())].spacing(6).align_y(Alignment::Center))
                .padding([6, 10])
                .style(ui::row_btn(p, on))
                .on_press(Message::ShotMode(m))
                .into()
        };
        let act = |label: &'static str, key: &'static str, c: Capture| -> Element<Message> {
            button(row![text(label).size(p.t_sm()).color(if has { p.fg } else { p.fg3 }), w::kbd(p, key)].spacing(6).align_y(Alignment::Center))
                .padding([5, 10])
                .style(ui::secondary(p))
                .on_press_maybe(has.then_some(Message::Capture(c)))
                .into()
        };
        let sep = || container(Space::new().width(1).height(22)).style(ui::fill(p.line_a(0.15), 0.0));
        let mut tools = row![
            mode(shot::Mode::Region, "layout-manual", "Region"),
            mode(shot::Mode::Window, "app", "Window"),
            mode(shot::Mode::Screen, "monitor", "Screen"),
            sep(),
            act("Copy", "↵", Capture::Copy),
            act("Save", "S", Capture::Save),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        if self.has_swappy {
            tools = tools.push(act("Edit", "E", Capture::Edit));
        }
        tools = tools.push(sep()).push(button(w::kbd(p, "esc")).padding([4, 6]).style(ui::ghost(p, false)).on_press(Message::Close));
        let hint = match (self.shot_mode, has) {
            (shot::Mode::Region, false) => "Drag to select an area",
            (shot::Mode::Window, false) => "Click a window",
            _ => "",
        };
        let mut col = column![].spacing(10).align_x(Alignment::Center);
        if !hint.is_empty() {
            col = col.push(container(text(hint).size(p.t_sm()).color(p.fg)).padding([5, 12]).style(ui::glass(p, p.r_lg)));
        }
        col = col.push(container(tools).padding(6).style(ui::glass(p, p.r_lg)));
        let toolbar = mouse_area(col).on_press(Message::Noop).interaction(iced::mouse::Interaction::Idle);
        stack![canvas, container(toolbar).center_x(Length::Fill).align_bottom(Length::Fill).padding(Padding { bottom: 40.0, ..Default::default() })].into()
    }

    fn wifi(&self) -> Element<'_, Message> {
        let p = self.p;
        let n = &self.net;
        let mut c = column![self.head("Wi-Fi", if n.has_wifi { w::switch(p, n.wifi_enabled, Message::WifiPower(!n.wifi_enabled)) } else { Space::new().into() })];
        if n.wired {
            c = c.push(w::line(vec![w::badge(p, "ethernet", true), w::titled(p, "Ethernet".into(), Some("Connected".into()), None)]));
        }
        if !n.has_wifi {
            c = c.push(container(text("No Wi-Fi adapter").color(p.fg3)).padding(8));
        } else if !n.wifi_enabled {
            c = c.push(container(text("Wi-Fi is off.").color(p.fg2)).padding(8));
        } else {
            if let Some(cur) = &n.wifi {
                c = c.push(w::line(vec![w::badge(p, "wifi", true), w::titled(p, cur.clone(), Some("Connected".into()), None), icons::icon("lock-sm", 14.0, p.fg2)]));
            }
            let spin = self.wifi_scan.map(|t0| (t0.elapsed().as_secs_f32() * 1.25).fract());
            c = c.push(match spin {
                Some(ph) => row![w::label(p, "Other networks"), w::hspace(), container(w::spinner(p.fg2, 12.0, ph)).padding([0, 10])].align_y(Alignment::Center).into(),
                None => w::label(p, "Other networks"),
            });
            let mut list = column![].spacing(1);
            for net in n.networks.iter().filter(|x| !x.active).take(12) {
                let mut r = row![w::badge(p, "wifi", false), text(net.ssid.clone()).width(Length::Fill)].spacing(12).align_y(Alignment::Center);
                if net.secure {
                    r = r.push(icons::icon("lock-sm", 14.0, p.fg3));
                }
                r = r.push(bars(p, net::bars(net.signal)));
                list = list.push(w::row_button(p, r.into(), Some(Message::PickNetwork(net.ssid.clone(), net.known, net.secure)), false));
                if self.pw_for.as_deref() == Some(net.ssid.as_str()) {
                    list = list.push(
                        container(
                            row![
                                text_input("Password", &self.pw).id(iced::widget::Id::new(PASSWORD)).secure(true).on_input(Message::Password).on_submit(Message::Join).padding([6, 10]).style(ui::field(p)),
                                button(text("Join").size(p.t_sm())).padding([6, 12]).style(ui::primary(p)).on_press(Message::Join),
                            ]
                            .spacing(8),
                        )
                        .padding(Padding { top: 2.0, bottom: 6.0, left: 48.0, right: 8.0 }),
                    );
                }
            }
            if n.networks.iter().all(|x| x.active) {
                let msg = if spin.is_some() { "Searching…" } else { "No other networks in range" };
                list = list.push(container(text(msg).color(p.fg3)).padding(8));
            }
            c = c.push(w::vscroll(p, list).height(Length::Shrink));
            if let Some(m) = &self.net_msg {
                c = c.push(container(text(m.clone()).size(p.t_sm()).color(p.warn)).padding([4, 8]));
            }
        }
        c.push(self.foot("Wi-Fi Settings…", "wifi")).into()
    }

    fn bluetooth(&self) -> Element<'_, Message> {
        let p = self.p;
        let b = &self.bt;
        let mut c = column![self.head("Bluetooth", if b.adapter { w::switch(p, b.powered, Message::BtPower(!b.powered)) } else { Space::new().into() })];
        if !b.adapter {
            c = c.push(container(text("No Bluetooth adapter").color(p.fg3)).padding(8));
        } else if !b.powered {
            c = c.push(container(text("Bluetooth is off.").color(p.fg2)).padding(8));
        } else {
            for (title, paired) in [("Devices", true), ("Nearby", false)] {
                let devs: Vec<_> = b.devices.iter().filter(|d| d.paired == paired).collect();
                if devs.is_empty() {
                    continue;
                }
                c = c.push(w::label(p, title));
                for d in devs {
                    let sub = match (d.connected, d.battery) {
                        (true, Some(bat)) => Some(format!("Connected · {bat}%")),
                        (true, None) => Some("Connected".into()),
                        (false, _) if !paired => Some("Click to pair".into()),
                        _ => None,
                    };
                    let r = row![w::badge(p, bt::icon_for(d), d.connected), w::titled(p, d.name.clone(), sub, None)].spacing(12).align_y(Alignment::Center);
                    c = c.push(w::row_button(p, r.into(), Some(Message::BtDevice(d.mac.clone(), d.paired, d.connected)), false));
                }
            }
            if b.devices.is_empty() {
                c = c.push(container(row![text("Looking for devices…").color(p.fg3)]).padding(8));
            }
        }
        c.push(self.foot("Bluetooth Settings…", "bluetooth")).into()
    }

    fn vol_slider(&self) -> Element<'_, Message> {
        let v = self.vol_drag.unwrap_or(if self.audio.muted { 0 } else { self.audio.volume });
        w::level(self.p, v, vol_icon(&self.audio), Message::Volume, Message::VolumeDone, false)
    }

    fn sound(&self) -> Element<'_, Message> {
        let p = self.p;
        let a = &self.audio;
        let mut c = column![
            self.head("Sound", button(text(if a.muted { "Muted".to_string() } else { format!("{}%", a.volume) }).size(p.t_sm()).color(p.fg3)).padding(0).style(ui::ghost(p, false)).on_press(Message::Mute).into()),
            self.vol_slider(),
            w::label(p, "Output"),
        ];
        for s in &a.sinks {
            // nothing plugged in: greyed out and not choosable, but still listed
            let name = text(s.name.clone()).color(if s.available { p.fg } else { p.fg3 });
            let mut r = row![w::badge(p, audio::icon_for(&s.name), s.default), name.width(Length::Fill)].spacing(12).align_y(Alignment::Center);
            if !s.available {
                r = r.push(text("Not plugged in").size(p.t_sm()).color(p.fg3));
            } else if s.default {
                r = r.push(icons::icon("check", 16.0, p.accent));
            }
            c = c.push(w::row_button(p, r.into(), s.available.then_some(Message::Sink(s.id)), false));
        }
        if a.sinks.is_empty() {
            c = c.push(container(text("No output devices").color(p.fg3)).padding(8));
        }
        c.push(self.foot("Sound Settings…", "sound")).into()
    }

    fn profile_seg(&self, labels: bool) -> Element<'_, Message> {
        let cur = self.power.profile.clone().unwrap_or_default();
        let opts = [("power-saver", "leaf", "Saver"), ("balanced", "gauge", "Balanced"), ("performance", "zap", "Perf")];
        w::seg(self.p, opts.iter().map(|(id, ic, l)| (Some(*ic), if labels { l.to_string() } else { String::new() }, Message::Profile(id.to_string()), cur == *id)).collect())
    }

    fn battery(&self) -> Element<'_, Message> {
        let p = self.p;
        let b = &self.power.battery;
        let state = if !b.present { "No battery".to_string() } else if b.full { "Fully charged".to_string() } else if b.charging {
            b.minutes.map(|m| format!("{} until full", power::fmt_minutes(m))).unwrap_or("Charging".into())
        } else {
            b.minutes.map(|m| format!("{} remaining", power::fmt_minutes(m))).unwrap_or("On battery".into())
        };
        let pct = if b.present { format!("{}%", b.pct) } else { String::new() };
        let mut c = column![self.head("Battery", text(pct).size(p.t_sm()).color(p.fg3).into()), container(text(state).color(p.fg2)).padding([0, 4])].spacing(4);
        if self.power.profile.is_some() {
            c = c.push(w::label(p, "Power mode")).push(self.profile_seg(true));
        }
        c.push(self.foot("Power Settings…", "power")).into()
    }

    fn control(&self) -> Element<'_, Message> {
        let p = self.p;
        let tile = |on: bool, ic: &'static str, name: &str, sub: String, msg: Message| -> Element<Message> {
            button(row![w::badge(p, ic, on), column![text(name.to_string()).size(p.t_sm()).font(Font { weight: iced::font::Weight::Semibold, ..p.font }), text(sub).size(p.t_xs()).color(p.fg2)]].spacing(8).align_y(Alignment::Center))
                .padding(8)
                .width(Length::Fill)
                .style(ui::cc_tile(p))
                .on_press(msg)
                .into()
        };
        let n = &self.net;
        let wifi_sub = n.wifi.clone().unwrap_or_else(|| if n.wired { "Ethernet".into() } else if n.wifi_enabled { "Not connected".into() } else { "Off".into() });
        let bt_sub = if !self.bt.adapter { "No adapter".to_string() } else if self.bt.powered { format!("{} connected", self.bt.devices.iter().filter(|d| d.connected).count()) } else { "Off".into() };
        // a well pressed into the card; what sits in it stands out again
        fn block<'a>(p: Palette, label: Element<'a, Message>, body: Element<'a, Message>) -> Element<'a, Message> {
            container(column![label, body].spacing(8)).padding(12).width(Length::Fill).style(ui::cc_block(p)).into()
        }
        let lbl = |s: &str| -> Element<Message> { text(s.to_string()).size(p.t_sm()).font(Font { weight: iced::font::Weight::Semibold, ..p.font }).into() };

        let tiles = column![
            row![
                tile(n.wifi_enabled || n.wired, if n.wired && n.wifi.is_none() { "ethernet" } else { "wifi" }, "Wi-Fi", wifi_sub, Message::Toggle(Panel::Wifi)),
                tile(self.bt.powered, "bt", "Bluetooth", bt_sub, Message::Toggle(Panel::Bluetooth)),
            ]
            .spacing(8),
            row![
                tile(false, "grid", "Layout", layout::by_id(&self.sway.layout).name.to_string(), Message::Toggle(Panel::Layout)),
                tile(false, "keyboard", "Shortcuts", format!("{} /", ui::keys::SUPER), Message::Toggle(Panel::Keys)),
            ]
            .spacing(8),
        ]
        .spacing(8);
        // the tiles sit in a groove as deep as the volume slider's
        let mut c = column![container(tiles).padding(if p.layered { 6 } else { 0 }).width(Length::Fill).style(ui::cc_tiles(p))].spacing(if p.layered { 10 } else { 8 });
        if let Some(bv) = self.power.brightness {
            let v = self.bright_drag.unwrap_or(bv);
            c = c.push(block(p, lbl("Display"), w::level(p, v, "sun", Message::Brightness, Message::BrightnessDone, false)));
        }
        let out = self.audio.sinks.iter().find(|s| s.default).map(|s| s.name.clone()).unwrap_or_default();
        c = c.push(block(p,
            row![lbl("Sound"), w::hspace(), button(text(format!("{out} ›")).size(p.t_sm()).color(p.fg2)).padding([2, 8]).style(ui::ghost(p, false)).on_press(Message::Toggle(Panel::Sound))].into(),
            self.vol_slider(),
        ));
        if self.power.profile.is_some() {
            c = c.push(block(p, lbl("Power mode"), self.profile_seg(true)));
        }
        let icon_btn = |ic: &'static str, m: Message| -> Element<Message> { button(container(icons::icon(ic, 16.0, p.fg)).center(30)).padding(0).style(ui::ghost(p, false)).on_press(m).into() };
        c = c.push(
            row![
                button(text("Settings…").size(p.t_sm())).padding([6, 12]).style(ui::secondary(p)).on_press(Message::Settings("")),
                w::hspace(),
                icon_btn("lock", Message::Lock),
                icon_btn("logout", Message::Logout),
                icon_btn("power", Message::Poweroff),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        );
        c.into()
    }

    /// The power card: what's open (unsaved work, running jobs, the rest), then the
    /// polite nudge. Always the same size; the list scrolls.
    fn confirm_view(&self) -> Element<'_, Message> {
        let p = self.p;
        let Some(c) = &self.confirm else { return Space::new().into() };
        let act = c.act;
        let items = c.items.clone().unwrap_or_default();
        let look = items.iter().filter(|i| i.kind != Kind::Other).count();
        let (title, sub) = match (&c.waiting, &c.items) {
            (Some(_), _) => {
                let n = items.len();
                (act.going().to_string(), format!("Waiting for {n} {}. It goes ahead once {}.", if n == 1 { "thing" } else { "things" }, if n == 1 { "it finishes" } else { "they finish" }))
            }
            (None, None) => (format!("{}?", act.verb()), "Looking at what's open…".to_string()),
            (None, Some(_)) if items.is_empty() => {
                let left = CONFIRM_SECS.saturating_sub(c.at.elapsed().as_secs());
                (format!("{}?", act.verb()), format!("Nothing is open. Going ahead in {left} s."))
            }
            (None, Some(_)) if look == 0 => (format!("{}?", act.verb()), format!("{} open {} will close.", items.len(), if items.len() == 1 { "app" } else { "apps" })),
            (None, Some(_)) => (
                format!("{}?", act.verb()),
                format!("{look} {} a look first. The rest just close.", if look == 1 { "app wants" } else { "apps want" }),
            ),
        };
        let head = row![
            container(icons::icon(act.icon(), 18.0, Color::WHITE)).center(34).style(ui::fill(p.danger, p.r_icon)),
            column![w::bold(p, title, p.t_lg()), text(sub).size(p.t_sm()).color(p.fg2)].spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        let mut list = column![].spacing(6);
        fn group(p: Palette, list: iced::widget::Column<'static, Message>, name: &str, rows: Vec<Element<'static, Message>>) -> iced::widget::Column<'static, Message> {
            if rows.is_empty() {
                return list;
            }
            let mut box_ = column![].spacing(0);
            for r in rows {
                box_ = box_.push(r);
            }
            list.push(w::label(p, name)).push(container(box_).padding([2, 0]).style(ui::card(p)))
        }
        match &c.waiting {
            None => {
                let unsaved: Vec<_> = items.iter().filter(|i| i.kind == Kind::Unsaved).map(|i| self.power_row(i, None, true, None)).collect();
                let busy: Vec<_> = items.iter().filter(|i| matches!(i.kind, Kind::Busy | Kind::Lock)).map(|i| self.power_row(i, None, i.kind == Kind::Busy, None)).collect();
                let others: Vec<&session::Item> = items.iter().filter(|i| i.kind == Kind::Other).collect();
                list = group(p, list, "Unsaved changes", unsaved);
                list = group(p, list, "Still working", busy);
                if !others.is_empty() {
                    let folded = session::Item { id: 0, pid: None, app: fold_names(&others), detail: "close without asking anything".into(), kind: Kind::Other };
                    list = group(p, list, "Also open", vec![self.power_row(&folded, None, false, None)]);
                }
            }
            Some(wt) => {
                let rows: Vec<_> = items
                    .iter()
                    .map(|i| {
                        let asked = wt.asked.get(&i.id).map(|t| t.elapsed());
                        let stuck = asked.is_some_and(|e| e >= Duration::from_secs(STUCK_SECS));
                        let tag = match i.kind {
                            Kind::Busy | Kind::Lock => ("waiting".to_string(), p.warn),
                            _ if stuck => ("not responding".to_string(), p.danger),
                            Kind::Unsaved => ("answer it".to_string(), p.warn),
                            _ if asked.is_some_and(|e| e >= Duration::from_secs(3)) => ("answer it".to_string(), p.warn),
                            _ => ("closing…".to_string(), p.fg3),
                        };
                        let force = if stuck { i.pid } else { None };
                        self.power_row(i, Some(tag), i.id != 0, force)
                    })
                    .collect();
                list = group(p, list, "Waiting for you", rows);
                let closed: Vec<_> = wt.closed.iter().map(|i| self.power_row(i, Some(("closed".into(), p.ok)), false, None)).collect();
                list = group(p, list, "Closed", closed);
            }
        }
        let list = w::vscroll(p, list).height(Length::Fill);

        // footer: Cancel and Now are the same size and grey (Now in red text); Gracefully fills the middle
        let side = |label: &str, danger: bool, m: Message| -> Element<'static, Message> {
            button(container(text(label.to_string()).color(if danger { p.danger } else { p.fg })).center_x(Length::Fill))
                .width(130)
                .padding([8, 12])
                .style(ui::secondary(p))
                .on_press(m)
                .into()
        };
        let middle: Element<Message> = match &c.waiting {
            None => button(container(text(format!("{} Gracefully", act.button())).color(Color::WHITE).font(Font { weight: iced::font::Weight::Semibold, ..p.font })).center_x(Length::Fill))
                .width(Length::Fill)
                .padding([8, 12])
                .style(ui::danger_btn(p))
                .on_press(Message::Gracefully)
                .into(),
            Some(_) => container(text("waiting…").color(p.fg3)).center_x(Length::Fill).into(),
        };
        let footer = row![side("Cancel", false, Message::Close), middle, side(&format!("{} Now", act.button()), true, Message::DoPower(act))]
            .spacing(10)
            .align_y(Alignment::Center);
        column![head, list, footer]
            .spacing(12)
            .height(Length::Fill)
            .into()
    }

    /// One row of the power card: app tile, name, detail, an optional status tag, Show / Force quit.
    fn power_row(&self, it: &session::Item, tag: Option<(String, Color)>, show: bool, force: Option<i32>) -> Element<'static, Message> {
        let p = self.p;
        let letter = it.app.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
        let tile = container(text(letter).color(Color::WHITE).font(Font { weight: iced::font::Weight::Semibold, ..p.font }))
            .center(28)
            .style(ui::icon_tile(tile_color(&it.app), p.r_icon.min(8.0)));
        let detail_c = if it.kind == Kind::Unsaved { p.warn } else { p.fg2 };
        let mut r = row![
            tile,
            column![
                text(it.app.clone()).color(p.fg).wrapping(text::Wrapping::None),
                text(it.detail.clone()).size(p.t_sm()).color(detail_c).wrapping(text::Wrapping::None)
            ]
            .spacing(1)
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if let Some((t, col)) = tag {
            r = r.push(row![container(Space::new().width(6).height(6)).style(ui::fill(col, 3.0)), text(t).size(p.t_sm()).color(col)].spacing(6).align_y(Alignment::Center));
        }
        if let Some(pid) = force {
            r = r.push(button(text("Force quit").size(p.t_sm()).color(p.danger)).padding([4, 10]).style(ui::secondary(p)).on_press(Message::PowerForce(pid)));
        } else if show && it.id != 0 {
            r = r.push(button(text("Show").size(p.t_sm())).padding([4, 10]).style(ui::secondary(p)).on_press(Message::PowerShow(it.id)));
        }
        container(r).padding([8, 12]).into()
    }

    /// The clipboard entries the search leaves.
    fn clip_shown(&self) -> Vec<&clip::Entry> {
        self.clips.iter().filter(|e| e.matches(&self.clip_q)).collect()
    }

    /// Clipboard keys: ↑/↓ choose, Enter copies (from the search field's on_submit too), Del removes, Esc closes.
    fn clip_key(&mut self, k: keyboard::Key) -> Task<Message> {
        use keyboard::key::Named;
        let n = self.clip_shown().len();
        match k {
            keyboard::Key::Named(Named::Escape) => return self.close(),
            keyboard::Key::Named(Named::ArrowDown) if n > 0 => self.sel = (self.sel + 1).min(n - 1),
            keyboard::Key::Named(Named::ArrowUp) => self.sel = self.sel.saturating_sub(1),
            keyboard::Key::Named(Named::Delete) => return Task::done(Message::ClipRemove),
            _ => {}
        }
        Task::none()
    }

    /// Clipboard history (plan/proposals/clipboard.md): search on top, the list on the
    /// left, a big preview of the selected entry on the right, the key hints centred below.
    fn clipboard(&self) -> Element<'_, Message> {
        let p = self.p;
        let shown = self.clip_shown();
        let field = container(
            row![
                icons::icon("search", 16.0, p.fg2),
                text_input("Search clipboard…", &self.clip_q)
                    .id(iced::widget::Id::new(CLIPSEARCH))
                    .on_input(Message::ClipQuery)
                    .on_submit(Message::ClipCopy)
                    .size(p.t_md())
                    .padding(0)
                    .style(ui::search(p)),
                w::kbd(p, "esc"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(ui::field_box(p, p.r_card));

        let mut list = column![].spacing(1);
        if shown.is_empty() {
            let why = if self.clips.is_empty() { "Nothing copied yet" } else { "No matches" };
            list = list.push(container(text(why).color(p.fg3)).padding(12));
        }
        for (i, e) in shown.iter().enumerate() {
            let on = i == self.sel;
            let lead: Element<Message> = match e.kind {
                // a centred square cut from the picture (never stretched), the same tile as the other rows
                clip::Kind::Image => {
                    let mut img = iced::widget::image(iced::widget::image::Handle::from_path(&e.data)).width(36).height(36).content_fit(iced::ContentFit::Cover).border_radius(p.r);
                    if let Some((w, h)) = e.dims {
                        let side = w.min(h);
                        img = img.crop(iced::Rectangle { x: (w - side) / 2, y: (h - side) / 2, width: side, height: side });
                    }
                    container(img).center(36).into()
                }
                k => {
                    let ic = if k == clip::Kind::Files { "files" } else { "text" };
                    container(icons::icon(ic, 16.0, if on { p.on_accent } else { p.accent }))
                        .center(36)
                        .style(ui::fill(if on { Palette::a(Color::WHITE, 0.18) } else { Palette::a(p.accent, 0.18) }, p.r))
                        .into()
                }
            };
            let sub_c = if on { Palette::a(p.on_accent, 0.8) } else { p.fg2 };
            let sub = if e.app.is_empty() { ago(e.at) } else { format!("{} · {}", e.app, ago(e.at)) };
            let mut r = row![
                lead,
                column![
                    text(e.title()).color(if on { p.on_accent } else { p.fg }).wrapping(iced::widget::text::Wrapping::None),
                    text(sub).size(p.t_sm()).color(sub_c),
                ]
                .width(Length::Fill)
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            if e.pinned {
                r = r.push(icons::icon("pin", 14.0, if on { p.on_accent } else { p.fg2 }));
            }
            list = list.push(w::row_button(p, r.into(), Some(Message::ClipSelect(i)), on));
        }
        let left = container(w::vscroll(p, list)).width(300).height(Length::Fill);

        let preview: Element<Message> = match shown.get(self.sel) {
            None => container(icons::icon("clipboard", 40.0, p.fg3)).center(Length::Fill).into(),
            Some(e) => {
                let body: Element<Message> = match e.kind {
                    clip::Kind::Image => container(iced::widget::image(iced::widget::image::Handle::from_path(&e.data)).content_fit(iced::ContentFit::Contain))
                        .center(Length::Fill)
                        .into(),
                    clip::Kind::Files => w::vscroll(p, column(e.text.lines().map(|l| row![icons::icon("file", 14.0, p.fg2), text(l.to_string()).size(p.t_sm()).color(p.fg)].spacing(8).into())).spacing(6))
                        .height(Length::Fill)
                        .into(),
                    clip::Kind::Text => {
                        let mut s: String = e.text.chars().take(6000).collect();
                        if e.text.chars().count() > 6000 {
                            s.push('…');
                        }
                        w::vscroll(p, text(s).size(p.t_sm()).color(p.fg).font(p.mono).width(Length::Fill)).height(Length::Fill).into()
                    }
                };
                let what = match e.kind {
                    clip::Kind::Text => format!("Text · {} characters", e.text.chars().count()),
                    clip::Kind::Image => format!("{} · {}", if e.mime == "image/png" { "PNG" } else { "JPEG" }, human_bytes(e.bytes)),
                    clip::Kind::Files => format!("{} files", e.text.lines().count()),
                };
                let from = if e.app.is_empty() { ago(e.at) } else { format!("from {} · {}", e.app, ago(e.at)) };
                let mut foot = row![text(what).size(p.t_xs()).color(p.fg3), w::hspace(), text(from).size(p.t_xs()).color(p.fg3)].spacing(8);
                if e.pinned {
                    foot = foot.push(text("· pinned").size(p.t_xs()).color(p.fg3));
                }
                column![container(body).padding(12).width(Length::Fill).height(Length::Fill).style(ui::fill(p.line_a(0.05), p.r_card)), foot].spacing(6).into()
            }
        };
        let pin_word = if shown.get(self.sel).is_some_and(|e| e.pinned) { "unpin" } else { "pin" };
        let hints = container(w::hints(p, &[(&["↑", "↓"], "choose"), (&["↵"], "copy"), (&["Del"], "remove"), (&["Ctrl", "P"], pin_word), (&["esc"], "close")]))
            .padding(Padding { top: 4.0, ..Default::default() });
        column![field, row![left, container(preview).width(Length::Fill).height(Length::Fill)].spacing(12).height(Length::Fill), hints]
            .spacing(HEAD_GAP)
            .height(Length::Fill)
            .into()
    }

    fn keys(&self) -> Element<'_, Message> {
        let p = self.p;
        let head = row![
            container(icons::icon("keyboard", 18.0, p.on_accent)).center(34).style(ui::fill(p.accent, p.r_icon)),
            column![w::bold(p, "Keyboard shortcuts", p.t_lg()), text(format!("{} is the Super (Windows) key", ui::keys::SUPER)).size(p.t_sm()).color(p.fg2)].spacing(2),
            w::hspace(),
            w::kbd(p, "esc"),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let body = column![
            head,
            // every group fits on a normal screen; a short one scrolls instead of cutting off
            w::vscroll(p, w::shortcut_cards(p, 2, "")).height(Length::Fill),
            row![
                text("Change these in ~/.config/sway/config").size(p.t_xs()).color(p.fg3),
                w::hspace(),
                button(text("Open Keyboard Guide…").size(p.t_sm())).padding([6, 12]).style(ui::secondary(p)).on_press(Message::Settings("guide")),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(16);
        mouse_area(container(body).padding(20).width(820).height(self.keys_height() as f32).style(ui::glass(p, p.r_lg))).on_press(Message::Noop).into()
    }

    fn osd_view(&self) -> Element<'_, Message> {
        let p = self.p;
        let Some((kind, _)) = self.osd else { return Space::new().into() };
        let (ic, v) = match kind {
            Osd::Volume => (vol_icon(&self.audio), if self.audio.muted { 0 } else { self.audio.volume.min(100) }),
            Osd::Brightness => ("sun", self.power.brightness.unwrap_or(0)),
        };
        let filled = container(Space::new().height(6)).width(Length::FillPortion(v.max(1) as u16)).style(ui::fill(p.fg, p.r_slider));
        let empty = container(Space::new().height(6)).width(Length::FillPortion((100 - v).max(1) as u16));
        let track = container(row![filled, empty]).width(Length::Fill).style(ui::fill(p.line_a(0.15), p.r_slider));
        let pill = container(row![icons::icon(ic, 18.0, p.fg), track, text(v.to_string()).size(p.t_sm()).color(p.fg2).width(28)].spacing(12).align_y(Alignment::Center))
            .padding([10, 16])
            .width(260)
            // exactly its surface (260 x 40), so the compositor's frost matches the pill
            .height(40)
            .center_y(40)
            .style(ui::glass(p, p.r_lg));
        pill.into()
    }
}

/// The launcher-style hint bar: ↑ ↓ move · ↵ <action> · ❖ <key> toggle.
fn hint_bar<'a>(p: Palette, action: &'a str, toggle: &'a str) -> Element<'a, Message> {
    container(w::hints(p, &[(&["↑", "↓"], "move"), (&["↵"], action), (&[ui::keys::SUPER, toggle], "toggle")]))
        .padding(Padding { top: 8.0, ..Default::default() })
        .into()
}

const PAGES: [(&str, &str, &str); 8] = [
    ("layouts", "Layouts", "grid"),
    ("wifi", "Wi-Fi", "wifi"),
    ("bluetooth", "Bluetooth", "bt"),
    ("sound", "Sound", "vol"),
    ("power", "Power", "zap"),
    ("display", "Display", "monitor"),
    ("appearance", "Appearance", "palette"),
    ("guide", "Keyboard Guide", "keyboard"),
];

fn vol_icon(a: &audio::State) -> &'static str {
    if a.muted || a.volume == 0 { "mute" } else if a.volume < 40 { "vol-low" } else { "vol" }
}

fn bars<'a>(p: Palette, n: u8) -> Element<'a, Message> {
    row((1..=4u8).map(|i| {
        container(Space::new().width(3).height(i as f32 * 3.0)).style(ui::fill(if i <= n { p.fg } else { p.line_a(0.25) }, 1.0)).into()
    }))
    .spacing(2)
    .align_y(Alignment::End)
    .into()
}


/// A long-lived surface parked out of the way: 1x1, transparent, no keyboard.
fn hidden(layer: Layer, namespace: &str) -> NewLayerShellSettings {
    NewLayerShellSettings {
        size: Some((1, 1)),
        anchor: Anchor::Top | Anchor::Left,
        layer,
        keyboard_interactivity: KeyboardInteractivity::None,
        namespace: Some(namespace.into()),
        ..Default::default()
    }
}

/// Input region covering the whole surface, or nothing (clicks fall through).
fn region(all: bool) -> iced_layershell::actions::ActionCallback {
    iced_layershell::actions::ActionCallback::new(move |r| {
        // the region object is shared between surfaces: start from empty every time
        r.subtract(0, 0, i32::MAX, i32::MAX);
        if all {
            r.add(0, 0, i32::MAX, i32::MAX);
        }
    })
}

/// Show a parked surface with the given geometry and keyboard mode.
fn reveal(id: Id, s: NewLayerShellSettings) -> Vec<Task<Message>> {
    let (top, right, bottom, left) = s.margin.unwrap_or((0, 0, 0, 0));
    vec![
        Task::done(Message::MarginChange { id, margin: (top, right, bottom, left) }),
        Task::done(Message::AnchorSizeChange { id, anchor: s.anchor, size: s.size.unwrap_or((1, 1)) }),
        Task::done(Message::KeyboardInteractivityChange { id, keyboard_interactivity: s.keyboard_interactivity }),
        Task::done(Message::SetInputRegion { id, callback: region(true) }),
    ]
}

/// Park a surface again: 1x1 in the corner, no keyboard, no input.
fn conceal(id: Id) -> Vec<Task<Message>> {
    vec![
        Task::done(Message::KeyboardInteractivityChange { id, keyboard_interactivity: KeyboardInteractivity::None }),
        Task::done(Message::SetInputRegion { id, callback: region(false) }),
        Task::done(Message::MarginChange { id, margin: (0, 0, 0, 0) }),
        Task::done(Message::AnchorSizeChange { id, anchor: Anchor::Top | Anchor::Left, size: (1, 1) }),
    ]
}

/// Load the theme's font files (if it points at any) so their families resolve.
fn load_fonts(t: &Theme) -> Task<Message> {
    Task::batch(t.font_files().into_iter().map(|b| iced::font::load(b).map(|_| Message::Noop)))
}

/// "just now", "5 min ago", "2 h ago", "3 d ago".
fn ago(t: SystemTime) -> String {
    let s = SystemTime::now().duration_since(t).unwrap_or_default().as_secs();
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86399 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86400),
    }
}

/// 812 KB, 3.4 MB.
fn human_bytes(b: u64) -> String {
    if b < 1024 * 1024 { format!("{} KB", b.div_ceil(1024)) } else { format!("{:.1} MB", b as f64 / 1048576.0) }
}
