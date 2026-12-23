//! olafsettings: the Settings app. A normal window (app_id olafsettings), so
//! sway and olaflayout tile it like any other app.
//!
//! Single instance: `olafsettings --page wifi` hands the page to a running copy
//! over $XDG_RUNTIME_DIR/olafsettings.sock, focuses it and exits.

use iced::widget::{Space, button, column, container, row, text, text_input};
// parked with the appearance editor: image, pick_list, slider
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Subscription, Task};
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use sys::{audio, bt, net, power, sway};
use ui::{Palette, Theme, icons, layout, w};

/// Sidebar tile colour per page (white glyph on a coloured tile, like the app icons).
fn page_color(id: &str) -> Color {
    let (r, g, b) = match id {
        "layouts" => (94, 92, 230),
        "wifi" => (10, 132, 255),
        "bluetooth" => (52, 120, 246),
        "sound" => (255, 55, 95),
        "power" => (48, 176, 90),
        "display" => (50, 173, 230),
        "appearance" => (175, 82, 222),
        _ => (128, 128, 136),
    };
    Color::from_rgb8(r, g, b)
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

/* PARKED (appearance editor: back once every knob exists in theme.toml)
const ACCENTS: [(&str, &str); 8] = [
    ("Ocean", "#409CC4"),
    ("Blue", "#3D8BFD"),
    ("Purple", "#AF52DE"),
    ("Pink", "#E8465F"),
    ("Orange", "#FF9500"),
    ("Yellow", "#E6B422"),
    ("Green", "#34B36B"),
    ("Graphite", "#8E8E93"),
];

*/
const SCALES: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];
const PASSWORD: &str = "settings-password";

fn socket() -> PathBuf {
    sys::runtime_dir().join("olafsettings.sock")
}

fn page_arg() -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--page")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--page=").map(String::from)))
        .unwrap_or_default()
}

fn main() -> iced::Result {
    match std::env::args().nth(1).as_deref() {
        Some("-h" | "--help") => {
            println!(
                "olafsettings - olaf's Settings app\n\n\
Usage: olafsettings [--page PAGE]     open Settings (one window: a second call switches its page)\n\
       olafsettings --apply-file FILE use a theme file (also writes sway's colours)\n\
       olafsettings --apply-theme     write sway's colours from the theme in use\n\
       olafsettings --version\n\n\
Pages: layouts, wifi, bluetooth, sound, power, display, appearance, guide. See man olafsettings."
            );
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("olafsettings {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    // Plain sway: CPU rendering (tiny-skia), same pixels at ~1/7 the memory of wgpu.
    // SwayFX: wgpu, because tiny-skia/softbuffer has no alpha on Wayland and the window
    // could not be frosted. ICED_BACKEND overrides either way.
    if std::env::var_os("ICED_BACKEND").is_none() && !sway::is_swayfx() {
        // SAFETY: first thing in main, before any thread exists
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    if std::env::args().any(|a| a == "--apply-theme") {
        apply_theme_headless();
        return Ok(());
    }
    // `olafsettings --apply-file <theme.toml>`: make that file the appearance in use
    // (the bar's theme strip runs this)
    let args: Vec<String> = std::env::args().collect();
    if let Some(f) = args.iter().position(|a| a == "--apply-file").and_then(|i| args.get(i + 1)) {
        if let Err(e) = apply_file(std::path::Path::new(f), sway::is_swayfx()) {
            eprintln!("olafsettings: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let page = page_arg();
    // Already running? Hand over the page and bring it forward.
    if let Ok(mut s) = std::os::unix::net::UnixStream::connect(socket()) {
        let _ = writeln!(s, "{page}");
        let _ = std::process::Command::new("swaymsg").arg("[app_id=\"olafsettings\"] focus").output();
        return Ok(());
    }
    let _ = std::fs::remove_file(socket());

    // the focused screen's scale, so hairlines are one screen pixel wide
    if let Some(o) = futures::executor::block_on(sway::outputs()).iter().find(|o| o.focused) {
        ui::set_scale(o.scale);
    }
    let theme = Theme::load();
    let p = Palette::from_theme(&theme);
    iced::application(move || App::boot(page.clone()), App::update, App::view)
        .title(|a: &App| format!("Settings — {}", page_name(&a.page)))
        .theme(|a: &App| ui::iced_theme(&a.p))
        .subscription(App::subscription)
        // no solid backdrop: the window draws its own translucent surface (window_bg),
        // so SwayFX can frost what shows through
        .style(|a: &App, _: &iced::Theme| iced::theme::Style { background_color: Color::TRANSPARENT, text_color: a.p.fg })
        .settings(iced::Settings { default_font: p.font, default_text_size: p.size.into(), antialiasing: true, ..Default::default() })
        .window(iced::window::Settings {
            size: iced::Size::new(960.0, 680.0),
            min_size: Some(iced::Size::new(560.0, 380.0)),
            transparent: true,
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "olafsettings".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

fn page_name(id: &str) -> &'static str {
    PAGES.iter().find(|(p, _, _)| *p == id).map(|(_, n, _)| *n).unwrap_or("Layouts")
}

struct App {
    page: String,
    theme: Theme,
    p: Palette,
    stamp: Option<SystemTime>,
    // hex: String, (parked with the appearance editor)
    sway: sway::State,
    outputs: Vec<sway::Output>,
    audio: audio::State,
    net: net::State,
    bt: bt::State,
    power: power::State,
    filter: String,
    pw_for: Option<String>,
    pw: String,
    status: Option<String>,
    /// Some(start) while an appearance is being applied (spinner on its card)
    applying: Option<std::time::Instant>,
    /// the appearance file in use (remembered across runs)
    file: Option<PathBuf>,
    /// that file's mtime when it was last applied: newer = edited since, Apply again
    applied_mtime: Option<SystemTime>,
    /// every appearance file in the theme folder
    presets: Vec<(PathBuf, Theme)>,
    fx: bool,
    /* PARKED (appearance editor state)
    hex: String,
    file_theme: Option<Theme>,
    active: Theme,
    hexes: std::collections::HashMap<&'static str, String>,
    fonts: Vec<String>,
    walls: Vec<Wall>,
    */
    scanning: bool,
    /// set while building a view: width of the page content (picks grid columns)
    content_w: std::cell::Cell<f32>,
    /// set while building a view: the content column is narrow, stack setting rows
    narrow: std::cell::Cell<bool>,
}

/* PARKED (appearance editor: back once every knob exists in theme.toml)
/// A wallpaper the Appearance page offers.
#[derive(Debug, Clone)]
struct Wall {
    name: String,
    path: PathBuf,
    thumb: Option<PathBuf>,
}

*/
#[derive(Debug, Clone)]
#[allow(dead_code)] // Done(bool): results we only wait for
enum Message {
    Page(String),
    Tick,
    Poll,
    Sway(Option<sway::State>),
    Outputs(Vec<sway::Output>),
    Audio(audio::State),
    Net(net::State),
    Bt(bt::State),
    Power(power::State),
    Done(bool),
    /// applying an appearance finished (Err: what went wrong)
    Applied(Result<(), String>),
    /// spinner frame while applying
    Spin,
    // layouts
    SetLayout(&'static str),
    // wifi
    WifiPower(bool),
    Rescan,
    PickNetwork(String, bool, bool),
    Password(String),
    Join,
    Joined(Result<(), String>),
    NetEditor,
    // bluetooth
    BtPower(bool),
    BtScan,
    Scanned(bt::State),
    BtConnect(String, bool, bool),
    BtForget(String),
    // sound
    Volume(u8),
    MicVolume(u8),
    Mute,
    Default(u32),
    // power + display
    Profile(String),
    Brightness(u8),
    Scale(String, f64),
    Lock,
    Suspend,
    Logout,
    Reboot,
    Poweroff,
    // appearance: a selector of appearance files; the look itself is edited in the file
    /// use this appearance file (applies it)
    Preset(PathBuf),
    /// open the file in the text editor
    EditFile,
    /// open the theme folder
    OpenFolder,
    FontLoaded,
    /// apply the file in use again (after editing it)
    Reapply,
    /* PARKED (appearance editor messages)
    /// pick the appearance file to save to / edit (system file chooser)
    ChooseFile,
    FileChosen(Option<PathBuf>),
    ColorHex(&'static str, String),
    FontFile(bool),
    FontFileChosen(bool, Option<PathBuf>),
    AssetPick(&'static str),
    AssetChosen(&'static str, Option<PathBuf>),
    AssetReset(&'static str),
    FontLoaded,
    BarStyle(&'static str),
    Accent(String),
    Hex(String),
    Glass(Knob, f32),
    WindowsBlur(bool),
    Fonts(Vec<String>),
    FontUi(String),
    FontMono(String),
    Wallpaper(PathBuf),
    Edited,
    Save,
    Apply,
    */
    // guide
    Filter(String),
}

/* PARKED (appearance editor: back once every knob exists in theme.toml)
#[derive(Debug, Clone, Copy)]
enum Knob {
    FontSize,
    Opacity,
    Blur,
    Windows,
    Radius,
    RBar,
    RPopups,
    RButtons,
    RSliders,
    RIcons,
    RCards,
    Gap,
    Edge,
}

*/
impl App {
    fn boot(page: String) -> (Self, Task<Message>) {
        let theme = Theme::load();
        let fx = sway::is_swayfx();
        let app = App {
            page: if page.is_empty() { "layouts".into() } else { page },
            p: Palette::from_theme(&theme).for_compositor(fx),
            theme,
            stamp: Theme::stamp(),
            sway: Default::default(),
            outputs: vec![],
            audio: Default::default(),
            net: Default::default(),
            bt: Default::default(),
            power: power::State { battery: power::battery(), ..Default::default() },
            filter: String::new(),
            pw_for: None,
            pw: String::new(),
            status: None,
            applying: None,
            file: chosen_file(),
            applied_mtime: chosen_file().and_then(|f| mtime(&f)),
            presets: presets(),
            scanning: false,
            fx,
            content_w: std::cell::Cell::new(700.0),
            narrow: std::cell::Cell::new(false),
        };
        let t = Task::batch([app.refresh(true), load_fonts(&app.theme)]);
        (app, t)
    }

    /// Re-read what the current page shows (`deep` = also slow scans).
    fn refresh(&self, deep: bool) -> Task<Message> {
        let mut t = vec![Task::perform(sway::read(), Message::Sway)];
        match self.page.as_str() {
            // quick device read first: a full rescan takes seconds, and until then the page
            // would say "No Wi-Fi adapter found"
            "wifi" => t.push(Task::perform(net::read_cached(), Message::Net).chain(Task::perform(net::read_full(deep), Message::Net))),
            "bluetooth" => t.push(Task::perform(bt::read(true), Message::Bt)),
            "sound" => t.push(Task::perform(audio::read(), Message::Audio)),
            "power" | "display" => {
                t.push(Task::perform(power::read(), Message::Power));
                t.push(Task::perform(sway::outputs(), Message::Outputs));
            }
            _ => {}
        }
        Task::batch(t)
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Page(pg) => {
                let pg = pg.trim().to_string();
                if !pg.is_empty() && pg != self.page {
                    self.page = pg;
                    self.status = None;
                    self.pw_for = None;
                    return self.refresh(true);
                }
            }
            Message::Tick => {
                // another theme was chosen (the bar's theme strip) or the chosen file was edited: follow it
                let st = Theme::stamp();
                if st != self.stamp && self.applying.is_none() {
                    self.stamp = st;
                    self.file = chosen_file();
                    self.applied_mtime = self.file.as_deref().and_then(mtime);
                    let t = Theme::load();
                    if t != self.theme {
                        self.theme = t;
                        self.p = Palette::from_theme(&self.theme).for_compositor(self.fx);
                        return load_fonts(&self.theme);
                    }
                }
                // files added to / edited in the theme folder show up while you look
                if self.page == "appearance" {
                    self.presets = presets();
                }
            }
            Message::Poll => return self.refresh(false),
            Message::Sway(s) => {
                if let Some(s) = s {
                    self.sway = s;
                }
            }
            Message::Outputs(o) => self.outputs = o,
            Message::Audio(a) => self.audio = a,
            Message::Net(n) => {
                let keep = n.networks.is_empty() && !self.net.networks.is_empty() && n.wifi_enabled;
                let old = std::mem::take(&mut self.net.networks);
                self.net = n;
                if keep {
                    self.net.networks = old;
                }
            }
            Message::Bt(b) => self.bt = b,
            Message::Scanned(b) => {
                self.scanning = false;
                self.bt = b;
            }
            Message::Power(p) => self.power = p,
            Message::Done(_) => {}
            Message::Applied(r) => {
                self.applying = None;
                self.status = r.err();
                self.stamp = Theme::stamp();
                self.applied_mtime = self.file.as_deref().and_then(mtime);
                self.theme = Theme::load();
                self.p = Palette::from_theme(&self.theme).for_compositor(self.fx);
                return load_fonts(&self.theme);
            }
            Message::Spin => {}

            Message::SetLayout(id) => {
                self.sway.layout = id.into();
                return Task::perform(sway::set_layout(id.into()), Message::Done);
            }

            Message::WifiPower(on) => {
                self.net.wifi_enabled = on;
                return Task::perform(net::set_wifi(on), |_| Message::Poll);
            }
            Message::Rescan => return Task::perform(net::read_full(true), Message::Net),
            Message::PickNetwork(ssid, known, secure) => {
                self.status = None;
                if known || !secure {
                    self.status = Some(format!("Joining {ssid}…"));
                    return Task::perform(net::connect(ssid, None, known), Message::Joined);
                }
                self.pw_for = if self.pw_for.as_deref() == Some(&ssid) { None } else { Some(ssid) };
                self.pw.clear();
                return iced::widget::operation::focus(iced::widget::Id::new(PASSWORD));
            }
            Message::Password(s) => self.pw = s,
            Message::Join => {
                if let Some(ssid) = self.pw_for.clone() {
                    self.status = Some(format!("Joining {ssid}…"));
                    return Task::perform(net::connect(ssid, Some(std::mem::take(&mut self.pw)), false), Message::Joined);
                }
            }
            Message::Joined(r) => {
                self.status = r.err();
                if self.status.is_none() {
                    self.pw_for = None;
                }
                return Task::perform(net::read_full(false), Message::Net);
            }
            Message::NetEditor => net::open_editor(),

            Message::BtPower(on) => {
                self.bt.powered = on;
                return Task::perform(bt::set_power(on), |_| Message::Poll);
            }
            Message::BtScan => {
                self.scanning = true;
                return Task::perform(
                    async {
                        bt::scan(8).await;
                        bt::read(true).await
                    },
                    Message::Scanned,
                );
            }
            Message::BtConnect(mac, paired, connected) => {
                let f = async move { if connected { bt::disconnect(mac).await } else { bt::connect(mac, paired).await } };
                return Task::perform(f, |_| Message::Poll);
            }
            Message::BtForget(mac) => return Task::perform(bt::forget(mac), |_| Message::Poll),

            Message::Volume(v) => {
                self.audio.volume = v;
                self.audio.muted = false;
                return Task::perform(audio::set_volume(v), Message::Done);
            }
            Message::MicVolume(v) => {
                self.audio.mic_volume = v;
                return Task::perform(audio::set_mic_volume(v), Message::Done);
            }
            Message::Mute => {
                self.audio.muted = !self.audio.muted;
                return Task::perform(audio::toggle_mute(), |_| Message::Poll);
            }
            Message::Default(id) => return Task::perform(audio::set_default(id), |_| Message::Poll),

            Message::Profile(pr) => {
                self.power.profile = Some(pr.clone());
                return Task::perform(power::set_profile(pr), |_| Message::Poll);
            }
            Message::Brightness(v) => {
                self.power.brightness = Some(v);
                return Task::perform(power::set_brightness(v), Message::Done);
            }
            Message::Scale(name, s) => {
                if let Some(o) = self.outputs.iter_mut().find(|o| o.name == name) {
                    o.scale = s;
                }
                save_outputs(&self.outputs);
                return Task::perform(sway::command(format!("output {name} scale {s}")), |_| Message::Poll);
            }
            Message::Lock => power::lock(),
            Message::Suspend => power::suspend(),
            Message::Logout => return Task::perform(power::logout(), Message::Done),
            Message::Reboot => power::reboot(),
            Message::Poweroff => power::poweroff(),

            Message::Preset(path) => return self.use_file(path),
            Message::FontLoaded => {}
            Message::Reapply => {
                if let Some(f) = self.file.clone() {
                    return self.use_file(f);
                }
            }
            Message::EditFile => {
                if let Some(f) = self.file.clone() {
                    // a built-in theme is read-only: edit your own copy of the same name,
                    // which takes its place (and is now the file in use)
                    let f = if ui::assets::is_shipped(&f) {
                        match own_copy(&f) {
                            Ok(c) => {
                                self.file = Some(c.clone());
                                self.applied_mtime = mtime(&c);
                                c
                            }
                            Err(e) => {
                                self.status = Some(e);
                                return Task::none();
                            }
                        }
                    } else {
                        f
                    };
                    // xdg-open: the default editor for .toml (VS Code in the image)
                    sys::spawn("xdg-open", &[&f.to_string_lossy()]);
                }
            }
            Message::OpenFolder => {
                let d = ui::assets::themes_dir();
                let _ = std::fs::create_dir_all(&d);
                sys::spawn("xdg-open", &[&d.to_string_lossy()]);
            }
            /* PARKED (appearance editor update)
            Message::Preset(path) => {
                // picking a card selects that file and loads it; the desktop changes on Apply
                if let Some(t) = Theme::load_from(&path) {
                    self.select(path, t);
                    return load_fonts(&self.theme);
                }
            }
            Message::ChooseFile => {
                let name = if self.theme.name.trim().is_empty() { "My appearance".to_string() } else { self.theme.name.clone() };
                return Task::perform(choose_file(name, self.file.clone()), Message::FileChosen);
            }
            Message::FileChosen(Some(path)) => {
                // an existing appearance file: edit it; a new name: save the draft there now
                if let Some(t) = Theme::load_from(&path) {
                    self.select(path, t);
                    return load_fonts(&self.theme);
                }
                self.theme.name = path.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default();
                self.file = Some(path.clone());
                let _ = ui::assets::select_theme(&path);
                self.save_file();
                self.touch();
            }
            Message::FileChosen(None) => {}
            Message::ColorHex(key, h) => {
                if let Some(c) = ui::hex(&h) {
                    self.theme.colors.set(key, ui::to_hex(c));
                    if key == "accent" {
                        self.hex = self.theme.colors.accent.clone();
                    }
                    self.touch();
                }
                self.hexes.insert(key, h);
            }
            Message::FontFile(mono) => return Task::perform(choose_font(), move |f| Message::FontFileChosen(mono, f)),
            Message::FontFileChosen(mono, Some(f)) => {
                let v = f.to_string_lossy().to_string();
                if mono { self.theme.font.mono = v } else { self.theme.font.ui = v }
                self.touch();
                return load_fonts(&self.theme);
            }
            Message::FontFileChosen(_, None) => {}
            Message::AssetPick(key) => return Task::perform(choose_asset(key), move |f| Message::AssetChosen(key, f)),
            Message::AssetChosen(key, Some(f)) => {
                let v = f.to_string_lossy().to_string();
                match key {
                    "icons" => self.theme.assets.icons = v,
                    "app_icons" => self.theme.assets.app_icons = v,
                    _ => self.theme.assets.wallpaper = v,
                }
                self.touch();
            }
            Message::AssetChosen(_, None) => {}
            Message::AssetReset(key) => {
                match key {
                    "icons" => self.theme.assets.icons.clear(),
                    "app_icons" => self.theme.assets.app_icons.clear(),
                    _ => self.theme.assets.wallpaper.clear(),
                }
                self.touch();
            }
            Message::FontLoaded => {}
            Message::BarStyle(m) => {
                self.theme.bar.style = m.into();
                self.touch();
            }
            Message::Accent(h) => {
                self.hex = h.clone();
                self.theme.colors.accent = h;
                self.touch();
            }
            Message::Hex(h) => {
                self.hex = h.clone();
                if ui::hex(&h).is_some() {
                    self.theme.colors.accent = format!("#{}", h.trim().trim_start_matches('#').to_uppercase());
                    self.touch();
                }
            }
            Message::Glass(k, v) => {
                let g = &mut self.theme.glass;
                let s = &mut self.theme.shape;
                match k {
                    Knob::FontSize => self.theme.font.size = v,
                    Knob::Opacity => g.opacity = v,
                    Knob::Blur => g.blur = v as u32,
                    Knob::Windows => g.windows = v,
                    Knob::Radius => s.radius = v,
                    Knob::RBar => s.bar = Some(v),
                    Knob::RPopups => s.popups = Some(v),
                    Knob::RButtons => s.buttons = Some(v),
                    Knob::RSliders => s.sliders = Some(v),
                    Knob::RIcons => s.icons = Some(v),
                    Knob::RCards => s.cards = Some(v),
                    Knob::Gap => s.gap = v,
                    Knob::Edge => s.edge = v,
                }
                // a draft: only this window previews it until Apply
                self.touch();
            }
            Message::Fonts(f) => self.fonts = f,
            Message::FontUi(f) => {
                self.theme.font.ui = f;
                self.touch();
            }
            Message::FontMono(f) => {
                self.theme.font.mono = f;
                self.touch();
            }
            Message::Wallpaper(path) => {
                self.theme.assets.wallpaper = path.to_string_lossy().to_string();
                self.touch();
            }
            Message::WindowsBlur(on) => {
                self.theme.glass.windows_blur = on;
                self.touch();
            }
            // slider release / hex submit: the draft already holds the value
            Message::Edited => {}
            Message::Save => {
                // no file yet, or one we can't write (a built-in one): save a copy elsewhere
                if !self.save_file() {
                    return Task::done(Message::ChooseFile);
                }
            }
            Message::Apply => {
                if self.applying.is_some() {
                    return Task::none();
                }
                // 1. the selected file (if writable), 2. the active theme, 3. the desktop.
                // The slow part (processes, sway) runs off the UI thread behind a spinner;
                // Save / Apply / the file button are disabled until it is done.
                self.applying = Some(std::time::Instant::now());
                self.save_file();
                self.active = self.theme.clone();
                let t = self.theme.clone();
                let started = std::time::Instant::now();
                let desktop = self.apply_theme();
                let side = Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            set_wallpaper(&t.assets.wallpaper);
                            ui::assets::install_font_file(&t.font.ui);
                            ui::assets::install_font_file(&t.font.mono);
                            set_gtk_scheme(&t);
                        })
                        .await;
                    },
                    |_| Message::Spin,
                );
                return Task::batch([side, desktop]).chain(Task::perform(
                    async move {
                        // long enough to read as "working", never a flicker
                        let min = Duration::from_millis(450);
                        if let Some(rest) = min.checked_sub(started.elapsed()) {
                            tokio::time::sleep(rest).await;
                        }
                    },
                    |_| Message::Applied,
                ));
            }
            */
            Message::Filter(f) => self.filter = f,
        }
        Task::none()
    }

    /// Make `path` the theme in use: choose it, then sway, foot, wallpaper, fonts,
    /// GTK. Runs off the UI thread behind a spinner; at least 450 ms so it reads as work.
    fn use_file(&mut self, path: PathBuf) -> Task<Message> {
        if self.applying.is_some() {
            return Task::none();
        }
        self.applying = Some(std::time::Instant::now());
        self.status = None;
        self.file = Some(path.clone());
        let fx = self.fx;
        let started = std::time::Instant::now();
        Task::perform(
            async move {
                let r = tokio::task::spawn_blocking(move || apply_file(&path, fx)).await.unwrap_or_else(|e| Err(e.to_string()));
                if let Some(rest) = Duration::from_millis(450).checked_sub(started.elapsed()) {
                    tokio::time::sleep(rest).await;
                }
                r
            },
            Message::Applied,
        )
    }

    /// The file in use was saved since it was applied.
    fn edited(&self) -> bool {
        let now = self.file.as_deref().and_then(mtime);
        now.is_some() && now != self.applied_mtime
    }

    /* PARKED (appearance editor methods)
    /// Save theme.toml (the bar hot-reloads it) and push the compositor half to sway.
    /// Draft differs from the selected file.
    fn unsaved(&self) -> bool {
        match &self.file_theme {
            Some(t) => *t != self.theme,
            // no file yet: there is something to save once anything changed
            None => self.active != self.theme,
        }
    }

    /// Draft differs from what the desktop shows.
    fn unapplied(&self) -> bool {
        self.active != self.theme
    }

    /// Make `path` the selected appearance file and load it as the draft.
    fn select(&mut self, path: PathBuf, t: Theme) {
        self.theme = t.clone();
        self.file_theme = Some(t);
        self.hex = self.theme.colors.accent.clone();
        self.hexes.clear();
        let _ = ui::assets::select_theme(&path);
        self.file = Some(path);
        self.touch();
    }

    /// Write the draft to the selected file. False if there is none or it can't be written.
    fn save_file(&mut self) -> bool {
        let Some(f) = self.file.clone() else { return false };
        // keep the file's own name (shown on its card) unless it never had one
        if self.theme.name.trim().is_empty() {
            self.theme.name = f.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default();
        }
        match self.theme.save_to(&f) {
            Ok(()) => {
                // what is on disk now (save_to fills in every colour)
                self.file_theme = Some(self.theme.clone());
                self.presets = presets();
                true
            }
            Err(_) => false,
        }
    }

    /// The Appearance draft changed: restyle this window only.
    fn touch(&mut self) {
        self.status = None;
        self.p = Palette::from_theme(&self.theme).for_compositor(self.fx);
    }

    fn apply_theme(&mut self) -> Task<Message> {
        self.p = Palette::from_theme(&self.theme).for_compositor(self.fx);
        if let Err(e) = self.theme.save() {
            self.status = Some(format!("Could not save theme: {e}"));
        }
        self.stamp = Theme::stamp();
        let fx = self.fx;
        let (file, cmds) = compositor_theme(&self.theme, fx);
        let path = sway_dir().join("config.d/50olaftheme.conf");
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(path, file);
        write_foot(&self.theme);
        let radius = self.theme.shape.radius.round() as i32;
        Task::perform(
            async move {
                let ok = sway::commands(cmds).await;
                // existing windows keep their radius unless it is set outside any window's context
                if fx {
                    sway::corner_radius_all(radius).await;
                }
                ok
            },
            Message::Done,
        )
    }

    */

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(single_instance).map(Message::Page),
            iced::time::every(Duration::from_secs(3)).map(|_| Message::Tick),
            iced::time::every(Duration::from_secs(6)).map(|_| Message::Poll),
            if self.applying.is_some() { iced::time::every(Duration::from_millis(33)).map(|_| Message::Spin) } else { Subscription::none() },
        ])
    }

    // ------------------------------------------------------------------ view

    fn view(&self) -> Element<'_, Message> {
        // tiling can make this window any size: adapt instead of clipping
        iced::widget::responsive(move |size| self.view_sized(size)).into()
    }

    fn view_sized(&self, size: iced::Size) -> Element<'_, Message> {
        let p = self.p;
        let rail = size.width < 600.0; // icon-only sidebar
        let side_w = if rail { 56.0 } else { 220.0 };
        let pad = if size.width < 600.0 { 14.0 } else { 32.0 };
        self.narrow.set(size.width - side_w - 2.0 * pad < 520.0);
        // the page column is at most 760 wide
        self.content_w.set((size.width - side_w - 2.0 * pad).min(760.0));
        let nav = column(PAGES.iter().map(|(id, name, ic)| {
            let on = self.page == *id;
            let badge = container(icons::icon(ic, 14.0, Color::WHITE)).center(24).style(ui::icon_tile(page_color(id), p.r_icon));
            let inner: Element<Message> = if rail {
                container(badge).center_x(Length::Fill).into()
            } else {
                row![badge, text(*name).size(p.size).color(if on { p.on_accent } else { p.fg })].spacing(10).align_y(Alignment::Center).into()
            };
            button(inner)
                .padding([5, 8])
                .width(Length::Fill)
                .style(ui::nav(p, on))
                .on_press(Message::Page(id.to_string()))
                .into()
        }))
        .spacing(2);
        let title: Element<Message> = if rail { Space::new().height(8).into() } else { container(w::bold(p, "Settings", p.t_md())).padding(Padding { top: 6.0, left: 8.0, bottom: 10.0, right: 0.0 }).into() };
        let side = container(column![title, nav])
            .padding(if rail { 6 } else { 10 })
            .width(side_w)
            .height(Length::Fill)
            .style(ui::sidebar(p));

        let body = match self.page.as_str() {
            "wifi" => self.wifi(),
            "bluetooth" => self.bluetooth(),
            "sound" => self.sound(),
            "power" => self.power(),
            "display" => self.display(),
            "appearance" => self.appearance(),
            "guide" => self.guide(),
            _ => self.layouts(),
        };
        let page = column![w::bold(p, page_name(&self.page), p.t_lg()), body].spacing(16).max_width(760);
        let main = w::vscroll(p, container(page).padding([24.0_f32.min(pad + 8.0), pad]).width(Length::Fill)).height(Length::Fill);
        let main: Element<Message> = main.into();
        container(row![side, main]).width(Length::Fill).height(Length::Fill).style(ui::window_bg(p)).into()
    }

    fn section<'a>(&self, title: Option<&str>, items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
        let p = self.p;
        let mut c = column![];
        let n = items.len();
        for (i, it) in items.into_iter().enumerate() {
            c = c.push(it);
            if i + 1 < n {
                c = c.push(container(Space::new().height(1)).width(Length::Fill).style(ui::divider(p)));
            }
        }
        let card = container(c).padding(4).width(Length::Fill).style(ui::card(p));
        match title {
            Some(t) => column![w::label(p, t), card].into(),
            None => card.into(),
        }
    }

    /// Settings row: title/subtitle on the left, control on the right.
    fn setting<'a>(&self, title: &str, sub: Option<String>, control: Element<'a, Message>) -> Element<'a, Message> {
        let label = w::titled(self.p, title.to_string(), sub, None);
        let body: Element<'a, Message> = if self.narrow.get() {
            column![label, control].spacing(8).into() // narrow window: control below its label
        } else {
            row![label, control].spacing(16).align_y(Alignment::Center).into()
        };
        container(body).padding([10, 12]).width(Length::Fill).into()
    }

    fn note<'a>(&self, s: impl Into<String>) -> Element<'a, Message> {
        container(text(s.into()).size(self.p.t_sm()).color(self.p.fg2)).padding([12, 12]).into()
    }

    fn layouts(&self) -> Element<'_, Message> {
        let p = self.p;
        let cur = self.sway.layout.as_str();
        // as many columns as fit cards ~200 px wide: 3, 2, or one per row when narrow
        let w = self.content_w.get();
        let cols = if w >= 640.0 { 3 } else if w >= 430.0 { 2 } else { 1 };
        let cards: Vec<Element<Message>> = layout::LAYOUTS
            .iter()
            .map(|l| {
                let title = row![
                    icons::icon(l.icon, 16.0, p.accent),
                    text(l.name).font(Font { weight: iced::font::Weight::Semibold, ..p.font }),
                ]
                .spacing(8);
                let desc = text(l.desc).size(p.t_sm()).color(p.fg2);
                // one per row: the picture on the left, the words get the width
                let body: Element<Message> = if cols == 1 {
                    row![layout::preview(l.id, p, 110.0), column![title, desc].spacing(6).width(Length::Fill)].spacing(14).align_y(Alignment::Center).into()
                } else {
                    column![layout::preview(l.id, p, 196.0), title, desc].spacing(8).into()
                };
                button(body)
                    .padding(12)
                    .width(Length::Fill)
                    .style(ui::choice_card(p, l.id == cur))
                    .on_press(Message::SetLayout(l.id))
                    .into()
            })
            .collect();
        let grid = grid_of(cards, cols, 12.0);
        column![
            text(format!("Choose how windows tile on workspace {}. Each workspace remembers its own layout.", self.sway.focused)).color(p.fg2),
            grid,
            self.section(
                Some("Shortcuts"),
                vec![
                    w::shortcut(p, "Layout picker", &[ui::keys::SUPER, "\\"]),
                    w::shortcut(p, "Next layout", &[ui::keys::SUPER, "]"]),
                    w::shortcut(p, "Previous layout", &[ui::keys::SUPER, "["]),
                    w::shortcut(p, "Float / tile window", &[ui::keys::SUPER, "⇧", "Space"]),
                ]
            ),
        ]
        .spacing(16)
        .into()
    }

    fn wifi(&self) -> Element<'_, Message> {
        let p = self.p;
        let n = &self.net;
        let mut c = column![].spacing(16);
        if !n.has_wifi {
            c = c.push(self.section(None, vec![self.note("No Wi-Fi adapter found.")]));
        } else {
            let sub = match (&n.wifi, n.wifi_enabled) {
                (Some(s), _) => Some(format!("Connected to {s}")),
                (None, true) => Some("Not connected".into()),
                _ => Some("Off".into()),
            };
            c = c.push(self.section(None, vec![self.setting("Wi-Fi", sub, w::switch(p, n.wifi_enabled, Message::WifiPower(!n.wifi_enabled)))]));
            if n.wifi_enabled {
                let mut rows: Vec<Element<Message>> = vec![];
                for net in n.networks.iter().take(30) {
                    let mut r = row![w::badge(p, "wifi", net.active), w::titled(p, net.ssid.clone(), net.active.then(|| "Connected".into()).or(net.known.then(|| "Saved".into())), None)]
                        .spacing(12)
                        .align_y(Alignment::Center);
                    if net.secure {
                        r = r.push(icons::icon("lock-sm", 14.0, p.fg3));
                    }
                    r = r.push(signal_bars(p, net::bars(net.signal)));
                    rows.push(w::row_button(p, r.into(), (!net.active).then(|| Message::PickNetwork(net.ssid.clone(), net.known, net.secure)), false));
                    if self.pw_for.as_deref() == Some(net.ssid.as_str()) {
                        rows.push(
                            container(
                                row![
                                    text_input("Password", &self.pw).id(iced::widget::Id::new(PASSWORD)).secure(true).on_input(Message::Password).on_submit(Message::Join).padding([7, 10]).style(ui::field(p)),
                                    button(text("Join")).padding([7, 16]).style(ui::primary(p)).on_press(Message::Join),
                                ]
                                .spacing(8),
                            )
                            .padding(Padding { top: 0.0, bottom: 8.0, left: 48.0, right: 8.0 })
                            .into(),
                        );
                    }
                }
                if rows.is_empty() {
                    rows.push(self.note("Searching for networks…"));
                }
                c = c.push(column![
                    row![w::label(p, "Networks"), w::hspace(), button(text("Scan").size(p.t_sm())).padding([4, 10]).style(ui::secondary(p)).on_press(Message::Rescan)].align_y(Alignment::End),
                    container(column(rows)).padding(4).style(ui::card(p)),
                ]);
            }
        }
        if let Some(s) = &self.status {
            c = c.push(text(s.clone()).color(p.warn));
        }
        c.push(row![w::hspace(), button(text("Advanced Network Settings…").size(p.t_sm())).padding([6, 12]).style(ui::secondary(p)).on_press(Message::NetEditor)]).into()
    }

    fn bluetooth(&self) -> Element<'_, Message> {
        let p = self.p;
        let b = &self.bt;
        if !b.adapter {
            return self.section(None, vec![self.note("No Bluetooth adapter found.")]);
        }
        let mut c = column![self.section(None, vec![self.setting("Bluetooth", Some(if b.powered { "On — discoverable as this computer" } else { "Off" }.into()), w::switch(p, b.powered, Message::BtPower(!b.powered)))])].spacing(16);
        if !b.powered {
            return c.into();
        }
        let dev_row = |d: &bt::Device| -> Element<Message> {
            let sub = match (d.connected, d.battery) {
                (true, Some(x)) => Some(format!("Connected · battery {x}%")),
                (true, None) => Some("Connected".into()),
                _ if d.paired => Some("Not connected".into()),
                _ => None,
            };
            let mut r = row![w::badge(p, bt::icon_for(d), d.connected), w::titled(p, d.name.clone(), sub, None)].spacing(12).align_y(Alignment::Center);
            let label = if d.connected { "Disconnect" } else if d.paired { "Connect" } else { "Pair" };
            r = r.push(button(text(label).size(p.t_sm())).padding([4, 10]).style(ui::secondary(p)).on_press(Message::BtConnect(d.mac.clone(), d.paired, d.connected)));
            if d.paired {
                r = r.push(button(text("Forget").size(p.t_sm()).color(p.danger)).padding([4, 10]).style(ui::ghost(p, false)).on_press(Message::BtForget(d.mac.clone())));
            }
            w::line(vec![r.into()])
        };
        let mine: Vec<Element<Message>> = b.devices.iter().filter(|d| d.paired).map(dev_row).collect();
        let near: Vec<Element<Message>> = b.devices.iter().filter(|d| !d.paired).map(dev_row).collect();
        if !mine.is_empty() {
            c = c.push(self.section(Some("My devices"), mine));
        }
        let scan = button(text(if self.scanning { "Scanning…" } else { "Scan" }).size(p.t_sm())).padding([4, 10]).style(ui::secondary(p)).on_press_maybe((!self.scanning).then_some(Message::BtScan));
        c = c.push(column![
            row![w::label(p, "Nearby"), w::hspace(), scan].align_y(Alignment::End),
            container(column(if near.is_empty() { vec![self.note("Put a device in pairing mode, then press Scan.")] } else { near })).padding(4).style(ui::card(p)),
        ]);
        c.into()
    }

    fn sound(&self) -> Element<'_, Message> {
        let p = self.p;
        let a = &self.audio;
        let dev_rows = |list: &[audio::Device]| -> Vec<Element<Message>> {
            if list.is_empty() {
                return vec![self.note("No devices")];
            }
            list.iter()
                .map(|d| {
                    // nothing plugged in: greyed out and not choosable, but still listed
                    let name = text(d.name.clone()).color(if d.available { p.fg } else { p.fg3 });
                    let mut r = row![w::badge(p, audio::icon_for(&d.name), d.default), name.width(Length::Fill)].spacing(12).align_y(Alignment::Center);
                    if !d.available {
                        r = r.push(text("Not plugged in").size(p.t_sm()).color(p.fg3));
                    } else if d.default {
                        r = r.push(icons::icon("check", 16.0, p.accent));
                    }
                    w::row_button(p, r.into(), d.available.then_some(Message::Default(d.id)), false)
                })
                .collect()
        };
        let vol_icon = if a.muted || a.volume == 0 { "mute" } else if a.volume < 40 { "vol-low" } else { "vol" };
        column![
            self.section(
                Some("Output"),
                vec![
                    container(row![
                        container(w::level(p, if a.muted { 0 } else { a.volume }, vol_icon, Message::Volume, Message::Poll, true)).width(Length::Fill),
                        button(text(if a.muted { "Unmute" } else { "Mute" }).size(p.t_sm())).padding([4, 10]).style(ui::secondary(p)).on_press(Message::Mute),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center))
                    .padding([12, 12])
                    .into(),
                ]
            ),
            self.section(Some("Output device"), dev_rows(&a.sinks)),
            self.section(Some("Input"), vec![container(w::level(p, a.mic_volume, "mic", Message::MicVolume, Message::Poll, true)).padding([12, 12]).into()]),
            self.section(Some("Input device"), dev_rows(&a.sources)),
        ]
        .spacing(16)
        .into()
    }

    fn power(&self) -> Element<'_, Message> {
        let p = self.p;
        let b = &self.power.battery;
        let mut c = column![].spacing(16);
        if b.present {
            let state = if b.full {
                "Fully charged".to_string()
            } else if b.charging {
                b.minutes.map(|m| format!("Charging — {} until full", power::fmt_minutes(m))).unwrap_or("Charging".into())
            } else {
                b.minutes.map(|m| format!("On battery — {} remaining", power::fmt_minutes(m))).unwrap_or("On battery".into())
            };
            let col = if b.pct <= 15 && !b.charging { p.danger } else { p.ok };
            c = c.push(self.section(
                Some("Battery"),
                vec![w::line(vec![
                    icons::battery(b.pct, 28.0, p.fg),
                    w::titled(p, format!("{}%", b.pct), Some(state), None),
                    container(Space::new().width(Length::FillPortion(b.pct.max(1) as u16)).height(6)).width(120).style(ui::fill(col, 3.0)).into(),
                ])],
            ));
        } else {
            c = c.push(self.section(Some("Battery"), vec![self.note("No battery — this computer runs on AC power.")]));
        }
        let cur = self.power.profile.clone().unwrap_or_default();
        if self.power.profile.is_some() {
            let opts = [("power-saver", "leaf", "Power saver", "Quieter and cooler, longer battery life"), ("balanced", "gauge", "Balanced", "Performance when you need it"), ("performance", "zap", "Performance", "Fastest, uses more power")];
            let cards: Vec<Element<Message>> = opts
                .iter()
                .map(|(id, ic, name, desc)| {
                    button(column![icons::icon(ic, 18.0, if cur == *id { p.accent } else { p.fg2 }), text(*name).font(Font { weight: iced::font::Weight::Semibold, ..p.font }), text(*desc).size(p.t_sm()).color(p.fg2)].spacing(6))
                        .padding(12)
                        .width(Length::Fill)
                        .style(ui::choice_card(p, cur == *id))
                        .on_press(Message::Profile(id.to_string()))
                        .into()
                })
                .collect();
            c = c.push(column![w::label(p, "Power mode"), grid_of(cards, 3, 12.0)]);
        }
        let act = |ic: &'static str, label: &'static str, m: Message, danger: bool| -> Element<Message> {
            button(column![icons::icon(ic, 18.0, if danger { p.danger } else { p.fg }), text(label).size(p.t_sm())].spacing(6).align_x(Alignment::Center))
                .padding([12, 8])
                .width(Length::Fill)
                .style(ui::tile(p))
                .on_press(m)
                .into()
        };
        c = c.push(column![
            w::label(p, "Session"),
            row![
                act("lock", "Lock", Message::Lock, false),
                act("moon", "Sleep", Message::Suspend, false),
                act("logout", "Log out", Message::Logout, false),
                act("restart", "Restart", Message::Reboot, false),
                act("power", "Shut down", Message::Poweroff, true),
            ]
            .spacing(12),
        ]);
        c.into()
    }

    fn display(&self) -> Element<'_, Message> {
        let p = self.p;
        let mut c = column![].spacing(16);
        if let Some(bv) = self.power.brightness {
            c = c.push(self.section(Some("Brightness"), vec![container(w::level(p, bv, "sun", Message::Brightness, Message::Poll, true)).padding([12, 12]).into()]));
        }
        if self.outputs.is_empty() {
            c = c.push(self.section(Some("Displays"), vec![self.note("Reading displays…")]));
        }
        for o in &self.outputs {
            let sub = if o.active { format!("{} × {} @ {:.0} Hz", o.width, o.height, o.refresh) } else { "Disabled".into() };
            let title = if o.model.is_empty() { o.name.clone() } else { format!("{} ({})", o.model, o.name) };
            let scale = w::seg(
                p,
                SCALES.iter().map(|s| (None, format!("{}%", (s * 100.0).round()), Message::Scale(o.name.clone(), *s), (o.scale - s).abs() < 0.01)).collect(),
            );
            let looks = (o.width as f64 / o.scale).round();
            c = c.push(self.section(
                None,
                vec![
                    w::line(vec![w::badge(p, "monitor", o.active), w::titled(p, title, Some(sub), None)]),
                    self.setting("Scale", Some(format!("Looks like {looks:.0} px wide")), container(scale).width(340).into()),
                ],
            ));
        }
        // connectors with nothing plugged in: listed, greyed out
        let off: Vec<Element<Message>> = sys::sway::unplugged_connectors()
            .into_iter()
            .filter(|n| !self.outputs.iter().any(|o| &o.name == n))
            .map(|n| {
                container(
                    row![w::badge(p, "monitor", false), text(n).color(p.fg3).width(Length::Fill), text("Nothing connected").size(p.t_sm()).color(p.fg3)]
                        .spacing(12)
                        .align_y(Alignment::Center),
                )
                .padding([10, 12])
                .into()
            })
            .collect();
        if !off.is_empty() {
            c = c.push(self.section(Some("Not connected"), off));
        }
        c.push(text("Scale is saved to ~/.config/sway/config.d/40-olafoutputs.conf").size(p.t_xs()).color(p.fg3)).into()
    }

    /// Appearance: pick one of the files in the theme folder. Each card is the theme
    /// drawn as a tiny desktop, named after its file. Changing a look means editing
    /// its file (Edit opens it), then Apply again.
    fn appearance(&self) -> Element<'_, Message> {
        let p = self.p;
        let busy = self.applying;
        let phase = busy.map(|t0| (t0.elapsed().as_secs_f32() * 1.25).fract()).unwrap_or(0.0);
        let cols = if self.narrow.get() { 2 } else { 3 };
        let cards: Vec<Element<Message>> = self
            .presets
            .iter()
            .map(|(path, t)| {
                let on = self.file.as_ref() == Some(path);
                let name = ui::assets::theme_name(path);
                let mut label = row![text(name).size(p.t_sm()).color(if on { p.fg } else { p.fg2 }).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
                if on && busy.is_some() {
                    label = label.push(w::spinner(p.fg2, 12.0, phase));
                } else if on {
                    label = label.push(icons::icon("check", 14.0, p.accent));
                }
                let scene = iced::widget::responsive(move |sz| w::theme_scene(t, sz.width, sz.width * 0.6, p.r_card.min(10.0))).height(Length::Fixed(124.0));
                button(column![scene, label].spacing(8))
                    .padding(6)
                    .width(Length::Fill)
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(if matches!(st, button::Status::Hovered) && !on { p.line_a(0.06) } else { Color::TRANSPARENT })),
                        border: Border { radius: (p.r_card.min(10.0) + 6.0).into(), width: if on { 2.0 } else { 0.0 }, color: p.accent },
                        ..Default::default()
                    })
                    .on_press_maybe(busy.is_none().then(|| Message::Preset(path.clone())))
                    .into()
            })
            .collect();
        let folder = short(&ui::assets::themes_dir());
        let grid: Element<Message> = if cards.is_empty() {
            self.section(None, vec![self.note(format!("No appearance files in {folder}."))])
        } else {
            grid_of(cards, cols, 12.0)
        };

        let mut c = column![
            text("Pick an appearance. Each one is a file: to change its colours, fonts, glass or shapes, edit the file and apply it again.").color(p.fg2),
            grid,
        ]
        .spacing(16);
        if let Some(f) = &self.file {
            let edited = self.edited();
            let sub = if edited { format!("{} — changed since it was applied", short(f)) } else { short(f) };
            let apply_label: Element<Message> = match busy {
                Some(_) => row![w::spinner(p.fg2, 13.0, phase), text("Applying").size(p.t_sm()).color(p.fg2)].spacing(7).align_y(Alignment::Center).into(),
                None => text("Apply again").size(p.t_sm()).into(),
            };
            let apply = button(apply_label)
                .padding([6, 14])
                .style(move |th: &iced::Theme, st| if edited { ui::primary(p)(th, st) } else { ui::secondary(p)(th, st) })
                .on_press_maybe(busy.is_none().then_some(Message::Reapply));
            let edit = button(row![icons::icon("file", 14.0, p.fg2), text("Edit").size(p.t_sm())].spacing(6).align_y(Alignment::Center))
                .padding([6, 12])
                .style(ui::secondary(p))
                .on_press(Message::EditFile);
            let name = ui::assets::theme_name(f);
            c = c.push(self.section(Some("In use"), vec![self.setting(&name, Some(sub), row![edit, apply].spacing(8).into())]));
        }
        let open = button(text("Open theme folder").size(p.t_sm())).padding([6, 12]).style(ui::secondary(p)).on_press(Message::OpenFolder);
        c = c.push(row![text(format!("Every appearance file in {folder} shows up here and in the bar's theme strip ({} ⇧ T).", ui::keys::SUPER)).size(p.t_xs()).color(p.fg3).width(Length::Fill), open].spacing(12).align_y(Alignment::Center));
        if let Some(s) = &self.status {
            c = c.push(text(s.clone()).size(p.t_sm()).color(p.warn));
        }
        if !self.fx {
            c = c.push(text("Blur and rounded window corners need SwayFX; this session runs plain sway.").size(p.t_sm()).color(p.fg3));
        }
        c.into()
    }

    /* PARKED (appearance editor views)
    /// Pinned under the Appearance page, trailing edge, macOS style: the appearance
    /// file (choose where to save / which to edit) and Apply. No strip, no paths.
    fn apply_bar(&self, pad: f32) -> Element<'_, Message> {
        let p = self.p;
        // while applying: spinner in Apply, every button disabled
        let busy = self.applying;
        let fname = self.file.as_ref().and_then(|f| f.file_stem()).map(|s| s.to_string_lossy().to_string());
        let file_btn = button(
            row![
                icons::icon("file", 14.0, p.fg2),
                text(fname.unwrap_or_else(|| "No file".into())).size(p.t_sm()).color(p.fg),
                icons::icon("chevron-down", 12.0, p.fg3),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .style(ui::secondary(p))
        .on_press_maybe(busy.is_none().then_some(Message::ChooseFile));
        // Save: an accent dot while the file is behind the draft (like an unsaved document)
        let unsaved = self.unsaved();
        let save_label: Element<Message> = if unsaved {
            row![container(Space::new()).width(7).height(7).style(ui::fill(p.accent, 4.0)), text("Save").size(p.t_sm()).color(p.fg)].spacing(6).align_y(Alignment::Center).into()
        } else {
            text("Save").size(p.t_sm()).color(p.fg3).into()
        };
        let save = button(save_label).padding([6, 14]).style(ui::secondary(p)).on_press_maybe((unsaved && busy.is_none()).then_some(Message::Save));
        let on = (self.unapplied() || unsaved) && busy.is_none();
        let label: Element<Message> = match busy {
            Some(t0) => row![
                w::spinner(p.fg2, 13.0, (t0.elapsed().as_secs_f32() * 1.25).fract()),
                text("Applying").size(p.t_sm()).color(p.fg2),
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .into(),
            None => text("Apply").size(p.t_sm()).color(if on { p.on_accent } else { p.fg3 }).into(),
        };
        let apply = button(label)
            .padding([6, 16])
            .style(move |th: &iced::Theme, st| if on { ui::primary(p)(th, st) } else { ui::secondary(p)(th, st) })
            .on_press_maybe(on.then_some(Message::Apply));
        let mut r = row![Space::new().width(Length::Fill)].spacing(8).align_y(Alignment::Center);
        if let Some(s) = &self.status {
            r = r.push(text(s.clone()).size(p.t_sm()).color(p.warn));
        }
        container(r.push(file_btn).push(save).push(apply)).padding([10.0, pad]).width(Length::Fill).into()
    }

    fn appearance(&self) -> Element<'_, Message> {
        let p = self.p;
        let t = &self.theme;
        let knob = |title: &str, sub: String, k: Knob, v: f32, range: std::ops::RangeInclusive<f32>, step: f32| -> Element<Message> {
            self.setting(
                title,
                Some(sub),
                container(slider(range, v, move |x| Message::Glass(k, x)).step(step).on_release(Message::Edited).style(thin_slider(p))).width(260).into(),
            )
        };
        // a per-element radius: shows the value in use, and whether it follows the windows'
        let radius = |title: &str, set: Option<f32>, used: f32, k: Knob| -> Element<Message> {
            let sub = match set {
                Some(v) => format!("{v:.0} px"),
                None => format!("{used:.0} px — follows windows"),
            };
            knob(title, sub, k, used, 0.0..=24.0, 1.0)
        };
        let choose = |label: &'static str, m: Message| -> Element<Message> {
            button(text(label).size(p.t_sm())).padding([5, 12]).style(ui::secondary(p)).on_press(m).into()
        };

        // presets: every appearance file, drawn as a tiny window in its own colours
        let resolved = t.resolved();
        let cards: Vec<Element<Message>> = self.presets.iter().map(|(path, pt)| {
            let pp = Palette::from_theme(pt);
            let on = self.file.as_ref() == Some(path);
            let mini = container(
                column![
                    container(Space::new()).width(Length::Fill).height(8).style(ui::fill(Palette::a(pp.surface, 0.95), pp.r.min(4.0))),
                    row![
                        container(Space::new()).width(28).height(Length::Fill).style(ui::fill(pp.surface2, pp.r.min(4.0))),
                        column![
                            container(Space::new()).width(Length::Fill).height(6).style(ui::fill(pp.fg2, 3.0)),
                            container(Space::new()).width(36).height(6).style(ui::fill(pp.accent, 3.0)),
                        ].spacing(5),
                    ].spacing(6).height(Length::Fill),
                ]
                .spacing(6),
            )
            .padding(8)
            .width(112)
            .height(72)
            .style(ui::fill(pp.bg, pp.r.min(10.0)));
            let name = if pt.name.trim().is_empty() { path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() } else { pt.name.clone() };
            button(column![mini, text(name).size(p.t_xs()).color(if on { p.fg } else { p.fg2 })].spacing(6).align_x(Alignment::Center))
                .padding(4)
                .style(move |_, st| button::Style {
                    background: Some(Background::Color(if matches!(st, button::Status::Hovered) && !on { p.line_a(0.06) } else { Color::TRANSPARENT })),
                    border: Border { radius: (p.r + 4.0).into(), width: if on { 2.0 } else { 0.0 }, color: p.accent },
                    ..Default::default()
                })
                .on_press(Message::Preset(path.clone()))
                .into()
        }).collect();
        let presets = container(row(cards).spacing(10).wrap()).padding([10, 12]).width(Length::Fill).into();

        // accent quick picks + every colour by hex
        let swatches = row(ACCENTS.iter().map(|(_name, h)| {
            let c = ui::hex(h).unwrap_or(p.accent);
            let on = t.colors.accent.eq_ignore_ascii_case(h);
            button(container(if on { icons::icon("check", 12.0, Color::WHITE) } else { Space::new().into() }).center(22))
                .padding(0)
                .width(26)
                .height(26)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c)),
                    border: Border { radius: p.r.into(), width: if on { 2.0 } else { 0.0 }, color: Palette::a(Color::WHITE, 0.9) },
                    ..Default::default()
                })
                .on_press(Message::Accent(h.to_string()))
                .into()
        }))
        .spacing(8);
        let mut swatches = Some(swatches);
        let mut colors = vec![];
        for (key, label) in ui::COLOR_KEYS {
            let cur = resolved.colors.get(key).cloned().unwrap_or_default();
            let shown = self.hexes.get(key).cloned().unwrap_or_else(|| cur.clone());
            let sw = ui::hex(&cur).unwrap_or(Color::BLACK);
            let swatch = container(Space::new()).width(22).height(22).style(move |_: &iced::Theme| container::Style {
                background: Some(Background::Color(sw)),
                border: Border { color: p.line_a(0.25), width: 1.0, radius: p.r.min(6.0).into() },
                ..Default::default()
            });
            let field = text_input("#RRGGBB", &shown).on_input(move |v| Message::ColorHex(key, v)).width(96).padding([5, 8]).size(p.t_sm()).style(ui::field(p));
            if key == "accent" {
                // quick picks, then the exact value
                colors.push(self.setting(label, None, row![swatches.take().unwrap(), field].spacing(12).align_y(Alignment::Center).wrap().into()));
                continue;
            }
            colors.push(self.setting(label, None, row![swatch, field].spacing(8).align_y(Alignment::Center).into()));
        }

        let fx = self.fx;
        let mut glass = vec![
            knob("Panel opacity", format!("Bar, menus and Settings — {:.0}%", t.glass.opacity * 100.0), Knob::Opacity, t.glass.opacity, 0.3..=1.0, 0.01),
            knob("Window opacity", format!("Terminal and Settings; other apps stay solid — {:.0}%", t.glass.windows * 100.0), Knob::Windows, t.glass.windows, 0.5..=1.0, 0.01),
        ];
        if fx {
            glass.push(knob("Blur", format!("Frost behind glass — {} px", t.glass.blur), Knob::Blur, t.glass.blur as f32, 0.0..=40.0, 1.0));
            glass.push(self.setting("Blur behind windows", Some("Frost behind Terminal and Settings".into()), w::switch(p, t.glass.windows_blur, Message::WindowsBlur(!t.glass.windows_blur))));
        }

        // fonts: an installed family, or any font file
        let pick = |list: &[&str], cur: &str| -> Vec<String> {
            let mut v: Vec<String> = list.iter().filter(|f| self.fonts.iter().any(|i| i == *f)).map(|f| f.to_string()).collect();
            if v.is_empty() {
                v = list.iter().map(|f| f.to_string()).collect();
            }
            if !cur.is_empty() && !ui::assets::is_font_file(cur) && !v.iter().any(|x| x == cur) {
                v.insert(0, cur.to_string());
            }
            v
        };
        let font_row = |title: &'static str, sub: &'static str, v: &str, list: &[&str], mono: bool| -> Element<Message> {
            let file = ui::assets::is_font_file(v);
            let shown = if file { None } else { Some(v.to_string()) };
            let sub = if file {
                format!("{} — {}", std::path::Path::new(v).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), if mono { t.mono_family() } else { t.ui_family() })
            } else {
                sub.to_string()
            };
            let list = pick(list, v);
            let pl = pick_list(list, shown, move |f| if mono { Message::FontMono(f) } else { Message::FontUi(f) })
                .placeholder("Font file")
                .width(180)
                .padding([6, 10])
                .style(ui::picker(p))
                .menu_style(ui::picker_menu(p));
            self.setting(title, Some(sub), row![pl, choose("File…", Message::FontFile(mono))].spacing(8).align_y(Alignment::Center).into())
        };
        let font = vec![
            font_row("Interface", "Bar, menus, Settings, window titles", &t.font.ui, UI_FONTS, false),
            font_row("Monospace", "Terminals and key caps", &t.font.mono, MONO_FONTS, true),
            knob("Size", format!("{:.0} px", t.font.size), Knob::FontSize, t.font.size, 11.0..=16.0, 1.0),
        ];

        // wallpapers as thumbnails (part of the appearance)
        let current = ui::assets::file(&t.assets.wallpaper);
        let cards: Vec<Element<Message>> = self.walls.iter().map(|wl| {
            let on = current.as_ref() == Some(&wl.path) || (current.is_none() && wl.name == "teton");
            let pic: Element<Message> = match &wl.thumb {
                Some(th) => image(th.clone()).width(148).height(92).content_fit(iced::ContentFit::Cover).border_radius(p.r).into(),
                None => container(text(wl.name.clone()).size(p.t_sm()).color(p.fg2)).center_x(148).center_y(92).style(ui::fill(p.line_a(0.08), p.r)).into(),
            };
            button(column![pic, text(wl.name.clone()).size(p.t_xs()).color(if on { p.fg } else { p.fg2 })].spacing(6).align_x(Alignment::Center))
                .padding(4)
                .style(move |_, st| button::Style {
                    background: Some(Background::Color(if matches!(st, button::Status::Hovered) && !on { p.line_a(0.06) } else { Color::TRANSPARENT })),
                    border: Border { radius: (p.r + 4.0).into(), width: if on { 2.0 } else { 0.0 }, color: p.accent },
                    ..Default::default()
                })
                .on_press(Message::Wallpaper(wl.path.clone()))
                .into()
        }).collect();
        let walls = container(row(cards).spacing(8).wrap()).padding([10, 12]).width(Length::Fill).into();

        // where icons and the wallpaper come from (unusable paths quietly use the built-in ones)
        let asset_row = |title: &'static str, key: &'static str, v: &str| -> Element<Message> {
            let sub = if v.trim().is_empty() { "Built-in".to_string() } else { short_path(v) };
            let mut r = row![choose("Choose…", Message::AssetPick(key))].spacing(8).align_y(Alignment::Center);
            if !v.trim().is_empty() {
                r = r.push(choose("Default", Message::AssetReset(key)));
            }
            self.setting(title, Some(sub), r.into())
        };
        let assets = vec![
            asset_row("Interface icons", "icons", &t.assets.icons),
            asset_row("App icons", "app_icons", &t.assets.app_icons),
            asset_row("Wallpaper file", "wallpaper", &t.assets.wallpaper),
        ];

        let mut c = column![
            self.section(Some("Appearance"), vec![presets]),
            self.section(Some("Wallpaper"), vec![walls]),
            self.section(Some("Colours"), colors),
            self.section(Some("Font"), font),
            self.section(Some("Glass"), glass),
            self.section(
                Some("Shape"),
                vec![
                    knob("Corner radius — windows", format!("{:.0} px; the others follow it until you set them", t.shape.radius), Knob::Radius, t.shape.radius, 0.0..=24.0, 1.0),
                    radius("Bar", t.shape.bar, p.r_bar, Knob::RBar),
                    radius("Popups", t.shape.popups, p.r_lg, Knob::RPopups),
                    radius("Buttons", t.shape.buttons, p.r_sm, Knob::RButtons),
                    radius("Sliders", t.shape.sliders, p.r_slider, Knob::RSliders),
                    radius("Icons", t.shape.icons, p.r_icon, Knob::RIcons),
                    radius("Cards", t.shape.cards, p.r_card, Knob::RCards),
                    knob("Window gaps", format!("Space between tiled windows — {:.0} px", t.shape.gap), Knob::Gap, t.shape.gap, 0.0..=32.0, 1.0),
                    knob("Screen edge", format!("Space around the screen edge — {:.0} px", t.shape.edge), Knob::Edge, t.shape.edge, 0.0..=32.0, 1.0),
                    self.setting("Bar", Some(if p.island { "Floats as an island".into() } else { "Attached to the top edge".into() }),
                        container(w::seg(p, vec![
                            (None, "Island".into(), Message::BarStyle("island"), p.island),
                            (None, "Attached".into(), Message::BarStyle("attached"), !p.island),
                        ])).width(220).into()),
                ]
            ),
            self.section(Some("Files"), assets),
        ]
        .spacing(16);
        if !fx {
            c = c.push(text("Blur and rounded window corners need SwayFX; this session runs plain sway.").size(p.t_sm()).color(p.fg3));
        }
        c.into()
    }

    */

    fn guide(&self) -> Element<'_, Message> {
        let p = self.p;
        column![
            text(format!("Everything on this desktop works from the keyboard. {} is the Super (Windows) key. Press {} / anywhere for a quick cheat sheet.", ui::keys::SUPER, ui::keys::SUPER)).color(p.fg2),
            container(
                row![icons::icon("search", 14.0, p.fg3), text_input("Filter shortcuts", &self.filter).on_input(Message::Filter).padding(0).style(ui::search(p))]
                    .spacing(8)
                    .align_y(Alignment::Center)
            )
            .padding([8, 12])
            .style(ui::field_box(p, p.r_sm)),
            // two columns while a card keeps ~300 px for its names and keys, else one per row
            w::shortcut_cards(p, if self.content_w.get() >= 620.0 { 2 } else { 1 }, &self.filter),
            text("Bindings live in ~/.config/sway/config (system default: /etc/sway/config).").size(p.t_xs()).color(p.fg3),
        ]
        .spacing(16)
        .into()
    }
}

/// Listen on the single-instance socket; each line received is a page id.
fn single_instance() -> impl futures::Stream<Item = String> {
    iced::stream::channel(8, async |mut out: futures::channel::mpsc::Sender<String>| {
        use futures::SinkExt;
        use tokio::io::AsyncBufReadExt;
        let Ok(l) = tokio::net::UnixListener::bind(socket()) else { return };
        while let Ok((s, _)) = l.accept().await {
            let mut lines = tokio::io::BufReader::new(s).lines();
            if let Ok(Some(page)) = lines.next_line().await {
                let _ = out.send(page).await;
            }
        }
    })
}

/// `olafsettings --apply-theme`: write the compositor snippet from the chosen theme
/// without opening a window. Run by the session script before sway starts (and safe
/// to run inside a session: it then also applies the settings live).
fn apply_theme_headless() {
    let theme = Theme::load();
    let (file, cmds) = compositor_theme(&theme, sway::is_swayfx());
    let path = sway_dir().join("config.d/50olaftheme.conf");
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = std::fs::write(&path, file) {
        eprintln!("olafsettings: {}: {e}", path.display());
    }
    write_foot(&theme);   // terminals follow theme edits too, not only the Apply button
    if std::env::var_os("SWAYSOCK").is_some() {
        futures::executor::block_on(sway::commands(cmds));
    }
}

/// Make a theme file the one in use, everywhere: choose it (the bar
/// and this window hot-reload it), remember it, then push it to sway (live + the
/// config snippet), foot, the wallpaper, font files and GTK. Blocking.
fn apply_file(path: &std::path::Path, fx: bool) -> Result<(), String> {
    if !ui::assets::is_theme_file(path) {
        return Err(format!("{} is not an appearance file", path.display()));
    }
    let t = Theme::load_from(path).ok_or_else(|| format!("{} does not parse", path.display()))?;
    // choosing it is all it takes: the bar and this window follow the chosen theme's file
    ui::assets::select_theme(path).map_err(|e| format!("could not choose theme: {e}"))?;
    let (file, cmds) = compositor_theme(&t, fx);
    let conf = sway_dir().join("config.d/50olaftheme.conf");
    if let Some(d) = conf.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    std::fs::write(&conf, file).map_err(|e| format!("{}: {e}", conf.display()))?;
    write_foot(&t);
    if std::env::var_os("SWAYSOCK").is_some() {
        futures::executor::block_on(sway::commands(cmds));
        // the bar restyles at once (it would otherwise notice on its next 5 s tick)
        futures::executor::block_on(sway::tick("olafbar:reload".into()));
        if fx {
            // existing windows keep their radius unless it is set outside any window's context
            futures::executor::block_on(sway::corner_radius_all(t.shape.radius.round() as i32));
        }
    }
    set_wallpaper(&t.assets.wallpaper);
    ui::assets::install_font_file(&t.font.ui);
    ui::assets::install_font_file(&t.font.mono);
    set_gtk_scheme(&t);
    Ok(())
}

fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// A path with ~ for the home folder.
fn short(p: &std::path::Path) -> String {
    let home = ui::home();
    match p.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

fn sway_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| ui::home().join(".config")).join("sway")
}

fn save_outputs(outs: &[sway::Output]) {
    let mut s = String::from("# written by olafsettings > Display\n");
    for o in outs {
        s.push_str(&format!("output {} scale {}\n", o.name, o.scale));
    }
    let path = sway_dir().join("config.d/40-olafoutputs.conf");
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, s);
}

/// The compositor half of theme.toml: a config snippet (persisted) and the same
/// settings as runtime commands. SwayFX-only commands are left out on plain sway,
/// Window gaps and screen edge as (config lines, runtime commands). Sway puts the
/// inner gap at the screen edge too, so the outer gap is the difference (may be negative).
fn gaps(t: &Theme) -> (Vec<String>, Vec<String>) {
    let inner = t.shape.gap.round() as i32;
    let outer = t.shape.edge.round() as i32 - inner;
    (
        vec![format!("gaps inner {inner}"), format!("gaps outer {outer}")],
        vec![format!("gaps inner all set {inner}"), format!("gaps outer all set {outer}")],
    )
}

/// which would reject them.
/// The only windows that are see-through and frosted (they draw their own glass).
const GLASS_APPS: &str = "^(foot|footclient|olafsettings)$";

fn compositor_theme(t: &Theme, swayfx: bool) -> (String, Vec<String>) {
    let g = &t.glass;
    let (gap_conf, gap_cmds) = gaps(t);
    let mut conf = vec![
        "# generated by olafsettings from the chosen olaf theme - edits are overwritten".to_string(),
        gap_conf[0].clone(),
        gap_conf[1].clone(),
        sway_font(t),
        // no compositor opacity on anyone: third-party apps (Firefox, ...) stay solid.
        // Only our own windows are see-through, and they draw that themselves
        // (terminals via foot's alpha, Settings via its surface), keeping text crisp.
    ];
    let mut cmds = vec![sway_font(t), gap_cmds[0].clone(), gap_cmds[1].clone(), "[all] opacity 1".to_string()];
    // accent-coloured focus border; inactive borders blend into the surface
    // inactive: a translucent hairline, so it sits right on light apps (Files, GTK) and dark
    // ones (Firefox, foot) alike instead of a solid dark frame
    // both come from theme [edges] (windows / focused, each with an opacity)
    let pal = ui::Palette::of(t);
    let text2 = if t.colors.mode == "light" { "#585C66" } else { "#A8ADB8" };
    // [pixels] solid_window_edges: mix the edge over the window surface, so the outline is
    // one steady colour instead of changing with whatever wallpaper shows through it
    // (opacity 0 = no outline at all: fully clear, never mixed into a solid colour)
    let inactive = if t.pixels.solid_window_edges && pal.edge_window.a > 0.0 { ui::to_hex_alpha(ui::over(pal.edge_window, pal.surface)) } else { ui::to_hex_alpha(pal.edge_window) };
    let acc = ui::to_hex_alpha(pal.edge_focus);
    let bw = t.shape.border_width.round().clamp(0.0, 8.0) as i32;
    for line in [
        format!("client.focused {acc} {acc} #FFFFFF {acc} {acc}"),
        format!("client.unfocused {inactive} {inactive} {text2} {inactive} {inactive}"),
        format!("client.focused_inactive {inactive} {inactive} {text2} {inactive} {inactive}"),
    ] {
        conf.push(line.clone());
        cmds.push(line);
    }
    conf.push(format!("default_border pixel {bw}"));
    conf.push(format!("default_floating_border pixel {bw}"));
    cmds.push(format!("[all] border pixel {bw}"));
    if swayfx {
        let blur = if g.blur > 0 { "enable" } else { "disable" };
        let fx = [
            format!("corner_radius {}", t.shape.radius.round() as i32),
            format!("blur {blur}"),
            // SwayFX strength ~ radius * 2^passes: 22 -> 7 px x 3 passes = a deep, Apple-like frost
            format!("blur_radius {}", (g.blur / 3).clamp(1, 12)),
            "blur_noise 0.02".to_string(),
            format!("blur_passes {}", g.blur_passes.clamp(1, 4)),
            format!("blur_saturation {:.2}", g.saturation),
        ];
        conf.extend(fx.iter().cloned());
        cmds.extend(fx);
        // soft macOS-like window shadows
        for l in ["shadows enable", "shadow_blur_radius 24", "shadow_color #00000066"] {
            conf.push(l.into());
            cmds.push(l.into());
        }
        // frost behind the bar + its drop-downs (quoted: the effect list itself contains ';').
        // [pixels] blur_clip "shape": each surface is exactly its card, so the frost is cut
        // to the same rounded corners, smoothly; "none": no frost behind them
        for l in layer_effects(t) {
            conf.push(l.clone());
            cmds.push(l);
        }
        // windows: only the whitelist (terminals, Settings) is see-through, so only it is
        // frosted; Firefox and every other app stay solid and cost no blur
        conf.push("for_window [all] blur disable".into());
        cmds.push("[all] blur disable".into());
        if g.windows_blur && g.blur > 0 {
            conf.push(format!("for_window [app_id=\"{GLASS_APPS}\"] blur enable"));
            cmds.push(format!("[app_id=\"{GLASS_APPS}\"] blur enable"));
        }
    }
    (conf.join("\n") + "\n", cmds)
}

/// SwayFX layer_effects for the bar ("olafbar") and its drop-downs and OSD ("olafpop").
fn layer_effects(t: &Theme) -> Vec<String> {
    // never blur_ignore_transparent: besides stair-stepping every rounded corner, SwayFX 0.6
    // segfaults (wlr_scene_blur_set_transparency_mask_source) when a reload turns it off again
    let p = ui::Palette::of(t);
    if t.pixels.blur_clip == "none" || t.glass.blur == 0 {
        return vec![
            "layer_effects \"olafbar\" \"blur disable\"".to_string(),
            "layer_effects \"olafpop\" \"blur disable\"".to_string(),
        ];
    }
    let bar = if p.island { p.r_bar } else { 0.0 };
    vec![
        format!("layer_effects \"olafbar\" \"blur enable; corner_radius {}\"", bar.round() as i32),
        format!("layer_effects \"olafpop\" \"blur enable; corner_radius {}\"", p.r_lg.round() as i32),
    ]
}

/// Window title font for sway: the UI font at the matching point size.
fn sway_font(t: &Theme) -> String {
    format!("font pango:{} Medium {}", t.ui_family(), (t.font.size * 0.75).round() as i32)
}

/* PARKED (appearance editor helpers)
const UI_FONTS: &[&str] = &["Inter", "Inter Display", "IBM Plex Sans", "Adwaita Sans", "Cantarell", "Noto Sans", "DejaVu Sans"];
const MONO_FONTS: &[&str] = &["JetBrains Mono", "IBM Plex Mono", "Fira Code", "Adwaita Mono", "DejaVu Sans Mono", "Terminus"];

/// Font families fontconfig knows about.
async fn installed_fonts() -> Vec<String> {
    let out = sys::run("fc-list", &[":", "family"]).await.unwrap_or_default();
    let mut v: Vec<String> = out.lines().flat_map(|l| l.split(',')).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    v.sort();
    v.dedup();
    v
}

*/
/// Every appearance file in the theme folder.
fn presets() -> Vec<(PathBuf, Theme)> {
    ui::assets::appearance_files().into_iter().filter_map(|p| Theme::load_from(&p).map(|t| (p, t))).collect()
}

/// The theme file in use (yours, or the built-in one).
fn chosen_file() -> Option<PathBuf> {
    ui::assets::selected_theme_file()
}

/// Your own copy of a built-in theme (same name, so it takes the built-in's place).
/// An existing copy is kept as it is.
fn own_copy(shipped: &std::path::Path) -> Result<PathBuf, String> {
    let name = ui::assets::theme_name(shipped);
    let dst = ui::assets::themes_dir().join(format!("{name}.toml"));
    if !dst.exists() {
        std::fs::create_dir_all(ui::assets::themes_dir()).map_err(|e| e.to_string())?;
        let body = std::fs::read_to_string(shipped).map_err(|e| e.to_string())?;
        let note = format!("# Your copy of the built-in \"{name}\" theme: it replaces the built-in one.\n# Delete this file to go back to the built-in theme.\n");
        std::fs::write(&dst, note + &body).map_err(|e| e.to_string())?;
    }
    Ok(dst)
}

/* PARKED (appearance editor helpers)
fn short_path(v: &str) -> String {
    let home = ui::home().to_string_lossy().to_string();
    match v.strip_prefix(&home) {
        Some(rest) => format!("~{rest}"),
        None => v.to_string(),
    }
}

*/
/// Load the theme's font files into iced so their family names resolve.
fn load_fonts(t: &Theme) -> Task<Message> {
    Task::batch(t.font_files().into_iter().map(|b| iced::font::load(b).map(|_| Message::FontLoaded)))
}

/// GTK apps (the file chooser, Files, ...) follow the appearance's light/dark base.
fn set_gtk_scheme(t: &Theme) {
    let dark = Palette::from_theme(t).dark;
    let (scheme, theme) = if dark { ("prefer-dark", "Adwaita-dark") } else { ("default", "Adwaita") };
    sys::spawn("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", scheme]);
    sys::spawn("gsettings", &["set", "org.gnome.desktop.interface", "gtk-theme", theme]);
}

/// Point ~/.config/olaf/wallpaper at the theme's wallpaper (or the default when
/// unset / unusable) and redraw it.
fn set_wallpaper(v: &str) {
    let link = ui::home().join(".config/olaf/wallpaper");
    if let Some(d) = link.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let want = ui::assets::file(v);
    if std::fs::read_link(&link).ok() == want {
        return;
    }
    let _ = std::fs::remove_file(&link);
    if let Some(w) = want {
        let _ = std::os::unix::fs::symlink(w, &link);
    }
    sys::spawn("olafwallpaper", &[]);
}

/* PARKED (appearance editor helpers)
/// The system file chooser (xdg portal) as a normal window: pick an existing
/// appearance file to edit it, or type a new name to save the current one there.
async fn choose_file(name: String, current: Option<PathBuf>) -> Option<PathBuf> {
    let dir = current.as_ref().and_then(|f| f.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| ui::home().join(".local/share/olaf/themes"));
    let _ = std::fs::create_dir_all(&dir);
    let file = current.as_ref().and_then(|f| f.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| format!("{}.toml", name.to_lowercase().replace(' ', "-")));
    rfd::AsyncFileDialog::new()
        .set_title("Appearance file — choose one to edit, or a new name to save")
        .set_directory(&dir)
        .set_file_name(file)
        .add_filter("Appearance", &["toml"])
        .save_file()
        .await
        .map(|h| h.path().to_path_buf())
}

async fn choose_font() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Font file")
        .set_directory(ui::home().join(".local/share/fonts"))
        .add_filter("Fonts", &["ttf", "otf", "ttc"])
        .pick_file()
        .await
        .map(|h| h.path().to_path_buf())
}

async fn choose_asset(key: &'static str) -> Option<PathBuf> {
    let d = rfd::AsyncFileDialog::new().set_directory(ui::home());
    if key == "wallpaper" {
        d.set_title("Wallpaper").add_filter("Images", &["jpg", "jpeg", "png", "svg"]).pick_file().await
    } else {
        d.set_title(if key == "icons" { "Interface icons folder (name.svg files)" } else { "App icons folder (name.svg files)" }).pick_folder().await
    }
    .map(|h| h.path().to_path_buf())
}

fn wallpapers() -> Vec<Wall> {
    let mut out: Vec<Wall> = vec![];
    // the image's, each asset pack's (assets/<pack>/wallpapers, image then user), the user's
    let mut dirs = vec![PathBuf::from("/usr/share/backgrounds/olaf")];
    for root in ui::assets::asset_roots().iter().rev() {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        let mut packs: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("wallpapers")).filter(|d| d.is_dir()).collect();
        packs.sort();
        dirs.extend(packs);
    }
    dirs.push(ui::home().join(".local/share/backgrounds/olaf"));
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let Some(file) = path.file_name().and_then(|f| f.to_str()) else { continue };
            let Some((name, ext)) = file.rsplit_once('.') else { continue };
            if name.ends_with(".thumb") || !matches!(ext, "jpg" | "jpeg" | "png" | "svg") {
                continue;
            }
            let thumb = dir.join(format!("{name}.thumb.jpg"));
            let wall = Wall { name: name.to_string(), thumb: thumb.exists().then_some(thumb), path: path.clone() };
            match out.iter_mut().find(|w| w.name == name) {
                Some(w) => *w = wall,
                None => out.push(wall),
            }
        }
    }
    out
}

*/
/// Terminal look from the theme: ~/.config/foot/foot.ini includes the system file
/// and overrides font + background alpha. A foot.ini the user wrote is left alone.
fn write_foot(t: &Theme) {
    const MARK: &str = "# generated by olafsettings";
    let path = ui::home().join(".config/foot/foot.ini");
    if let Ok(old) = std::fs::read_to_string(&path) {
        if !old.starts_with(MARK) {
            return;
        }
    }
    let body = format!(
        "{MARK} (Appearance) - edits are overwritten; delete to stop\n\
         include=/etc/xdg/foot/foot.ini\n\n[main]\nfont={}:size={}\n\n[colors-dark]\nalpha={:.2}\nbackground={}\nforeground={}\n",
        t.mono_family(),
        (t.font.size - 2.0).round().max(7.0),
        t.glass.windows.min(0.97),
        ui::to_hex(Palette::from_theme(t).bg).trim_start_matches('#'),
        ui::to_hex(Palette::from_theme(t).fg).trim_start_matches('#'),
    );
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, body);
}

/// app_ids that paint their own translucent background (foot alpha, our Settings window).

fn grid_of<'a>(cards: Vec<Element<'a, Message>>, cols: usize, gap: f32) -> Element<'a, Message> {
    let mut g = column![].spacing(gap);
    let mut it = cards.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = row![].spacing(gap);
        for _ in 0..cols {
            r = r.push(it.next().unwrap_or_else(|| Space::new().width(Length::Fill).into()));
        }
        g = g.push(r);
    }
    g.into()
}

fn signal_bars<'a>(p: Palette, n: u8) -> Element<'a, Message> {
    row((1..=4u8).map(|i| container(Space::new().width(3).height(i as f32 * 3.0)).style(ui::fill(if i <= n { p.fg } else { p.line_a(0.25) }, 1.0)).into()))
        .spacing(2)
        .align_y(Alignment::End)
        .into()
}

/* PARKED (appearance editor helpers)
/// System Settings style: thin accent track, white knob that picks up the
/// accent edge on hover and grows a little while dragged.
/// Knobless slider: a rounded track that fills with the accent (no circle handle).
/// The track thickens on hover and while dragging so it still reads as grabbable.
fn thin_slider(p: Palette) -> impl Fn(&iced::Theme, slider::Status) -> slider::Style {
    move |_, st| {
        let (h, empty) = match st {
            slider::Status::Dragged => (8.0, p.line_a(0.24)),
            slider::Status::Hovered => (8.0, p.line_a(0.20)),
            slider::Status::Active => (6.0, p.line_a(0.14)),
        };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (Background::Color(p.accent), Background::Color(empty)),
                width: h,
                border: Border { radius: p.r_slider.min(h / 2.0).into(), ..Default::default() },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 0.0 },
                background: Background::Color(Color::TRANSPARENT),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        }
    }
}

*/
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_appearances_are_complete() {
        for (file, name, mode) in [("dark", "Dark", "dark"), ("light", "Light", "light"), ("retro", "Retro", "dark")] {
            let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../assets/themes/{file}/{file}.toml"));
            let t = Theme::load_from(&p).unwrap_or_else(|| panic!("{} does not parse", p.display()));
            assert_eq!(t.name, name);
            assert_eq!(t.colors.mode, mode);
            for (key, _) in ui::COLOR_KEYS {
                assert!(t.colors.get(key).and_then(|v| ui::hex(v)).is_some(), "{file}: colour {key} missing");
            }
        }
    }

    /// Critique §1.1: a shared theme file must not be able to add sway commands or
    /// config lines through a font name (newline -> new config line, ';' -> new command).
    #[test]
    fn theme_fonts_cannot_inject_sway_commands() {
        for evil in ["Inter Medium 10\nexec cd ~ && touch PWNED\n#", "Inter; exec touch PWNED", "Inter, exec x", "Inter\"; exec x"] {
            let mut t = Theme::default();
            t.font.ui = evil.into();
            t.font.mono = evil.into();
            let (conf, cmds) = compositor_theme(&t, true);
            assert!(!conf.contains("PWNED") && !conf.contains("exec"), "{evil:?} reached the sway config:\n{conf}");
            for c in &cmds {
                // (layer_effects legitimately has a quoted ';'; the payload must not appear anywhere)
                assert!(!c.contains("exec") && !c.contains("PWNED") && !c.contains('\n'), "{evil:?} reached a sway command: {c}");
            }
            assert_eq!(t.ui_family(), "Inter");
            assert_eq!(t.mono_family(), "JetBrains Mono");
        }
        let mut t = Theme::default();
        t.font.ui = "IBM Plex Sans".into();
        assert_eq!(t.ui_family(), "IBM Plex Sans");
    }

    #[test]
    fn plain_sway_gets_no_swayfx_commands() {
        let (conf, cmds) = compositor_theme(&Theme::default(), false);
        for fx in ["blur", "corner_radius", "shadow", "layer_effects"] {
            assert!(!conf.contains(fx), "{fx} in plain-sway config");
            assert!(!cmds.iter().any(|c| c.contains(fx)), "{fx} in plain-sway commands");
        }
        assert!(conf.contains("gaps inner 10"));
        assert!(conf.contains("client.focused #409CC4"));
    }

    #[test]
    fn edges_set_colour_and_opacity_everywhere() {
        let mut t = Theme::default();
        let e = |c: Option<&str>, o: Option<f32>| Some(ui::Edge { color: c.map(Into::into), opacity: o });
        t.edges.windows = e(Some("#FF0000"), Some(0.5));
        t.edges.focused = e(Some("#00FF00"), None);
        t.edges.bar = e(Some("accent"), Some(0.25));
        t.edges.popups = e(None, Some(0.0));
        let (conf, _) = compositor_theme(&t, false);
        // solid by default: half red over the dark surface
        assert!(conf.contains("client.unfocused #8E0F12FF"), "{conf}");
        t.pixels.solid_window_edges = false;
        assert!(compositor_theme(&t, false).0.contains("client.unfocused #FF000080"));
        // opacity 0: no outline, even with solid edges on
        t.pixels.solid_window_edges = true;
        t.edges.windows = e(Some("#000000"), Some(0.0));
        assert!(compositor_theme(&t, false).0.contains("client.unfocused #00000000"));
        assert!(conf.contains("client.focused #00FF00FF"), "{conf}");
        let p = ui::Palette::of(&t);
        assert_eq!(ui::to_hex_alpha(p.edge_bar), "#409CC440");
        assert_eq!(p.edge_popup.a, 0.0);
        // the same, read from a theme file
        let f: Theme = ui::toml::from_str("[edges]\nfocused = { color = \"#00FF00\", opacity = 0.5 }\n").unwrap();
        assert_eq!(ui::to_hex_alpha(ui::Palette::of(&f).edge_focus), "#00FF0080");
        // left out: the built-in see-through hairline
        let d = ui::Palette::of(&Theme::default());
        assert_eq!(ui::to_hex_alpha(d.edge_popup), "#FFFFFF1F");
    }

    #[test]
    fn swayfx_layer_effects_are_quoted() {
        let (conf, _) = compositor_theme(&Theme::default(), true);
        // smooth by default: the frost is cut to the island's and the panels' corners
        assert!(conf.contains("layer_effects \"olafbar\" \"blur enable; corner_radius 12\""), "{conf}");
        assert!(conf.contains("layer_effects \"olafpop\" \"blur enable; corner_radius 16\""), "{conf}");
        assert!(conf.contains("corner_radius 12"));
        let mut t = Theme::default();
        t.pixels.blur_clip = "none".into();
        let off = compositor_theme(&t, true).0;
        assert!(off.contains("layer_effects \"olafpop\" \"blur disable\""), "{off}");
        // the SwayFX crash path is never written
        assert!(!off.contains("blur_ignore_transparent") && !conf.contains("blur_ignore_transparent"));
    }
}
