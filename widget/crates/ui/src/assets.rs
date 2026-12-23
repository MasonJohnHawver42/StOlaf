//! User-chosen asset locations (theme `[assets]`, font files), each with a silent
//! fallback: a folder or file that is missing or unusable simply means "use the
//! built-in one", never an error on screen.

use iced::widget::svg;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, RwLock};

/// Expand a leading `~/`.
pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => crate::home().join(rest),
        None => PathBuf::from(p),
    }
}

/// Where relative asset paths in a theme (`themes/retro/icons`) are looked up, user first:
/// ~/.local/share/olaf/assets, then the image's /usr/share/olaf/assets.
pub fn asset_roots() -> [PathBuf; 2] {
    [crate::home().join(".local/share/olaf/assets"), PathBuf::from("/usr/share/olaf/assets")]
}

/// Candidates for a theme value: absolute or ~ as written; relative under each asset root.
fn candidates(p: &str) -> Vec<PathBuf> {
    let p = p.trim();
    if p.is_empty() {
        return vec![];
    }
    // a system file (/usr/share/...) may have a user copy (~/.local/share/...) that wins,
    // like the asset folders: new wallpapers work before the image that ships them
    if let Some(rest) = p.strip_prefix("/usr/share/") {
        return vec![crate::home().join(".local/share").join(rest), PathBuf::from(p)];
    }
    if p.starts_with('/') || p.starts_with("~/") {
        return vec![expand(p)];
    }
    asset_roots().iter().map(|r| r.join(p)).collect()
}

/// A usable directory from a theme value, or None (empty, missing, not a dir).
pub fn dir(p: &str) -> Option<PathBuf> {
    candidates(p).into_iter().find(|d| d.is_dir())
}

/// A usable file from a theme value, or None.
pub fn file(p: &str) -> Option<PathBuf> {
    candidates(p).into_iter().find(|f| f.is_file())
}

// ------------------------------------------------------------------ icon folders

struct Override {
    dir: Option<PathBuf>,
    cache: HashMap<String, Option<svg::Handle>>,
}

static UI_ICONS: LazyLock<RwLock<Override>> = LazyLock::new(|| RwLock::new(Override { dir: None, cache: HashMap::new() }));
static APP_ICONS: LazyLock<RwLock<Override>> = LazyLock::new(|| RwLock::new(Override { dir: None, cache: HashMap::new() }));

fn set(o: &RwLock<Override>, d: Option<PathBuf>) {
    let mut o = o.write().unwrap();
    if o.dir != d {
        o.dir = d;
        o.cache.clear();
    }
}

fn lookup(o: &RwLock<Override>, name: &str) -> Option<svg::Handle> {
    {
        let r = o.read().unwrap();
        r.dir.as_ref()?;
        if let Some(h) = r.cache.get(name) {
            return h.clone();
        }
    }
    let mut w = o.write().unwrap();
    let h = w.dir.as_ref().map(|d| d.join(format!("{name}.svg"))).filter(|f| f.is_file()).map(svg::Handle::from_path);
    w.cache.insert(name.to_string(), h.clone());
    h
}

/// Point the UI icons (bar glyphs, Settings) and app tiles at user folders.
/// Unusable folders reset to the built-in set.
pub fn set_icon_dirs(ui: &str, apps: &str) {
    set(&UI_ICONS, dir(ui));
    set(&APP_ICONS, dir(apps));
}

/// `<ui icons>/<name>.svg` if the user folder has it.
pub fn ui_icon(name: &str) -> Option<svg::Handle> {
    lookup(&UI_ICONS, name)
}

/// `<app icons>/<name>.svg` if the user folder has it.
pub fn app_icon(name: &str) -> Option<svg::Handle> {
    lookup(&APP_ICONS, name)
}

// ------------------------------------------------------------------ fonts

/// Does a font setting name a file rather than an installed family?
pub fn is_font_file(v: &str) -> bool {
    let l = v.trim().to_lowercase();
    l.contains('/') || l.ends_with(".ttf") || l.ends_with(".otf") || l.ends_with(".ttc")
}

/// (family name, bytes) of a font file; None if unreadable or not a font.
pub fn font_file(v: &str) -> Option<(String, Vec<u8>)> {
    static CACHE: LazyLock<Mutex<HashMap<PathBuf, Option<(String, Vec<u8>)>>>> = LazyLock::new(Default::default);
    let f = file(v)?;
    CACHE
        .lock()
        .unwrap()
        .entry(f.clone())
        .or_insert_with(|| {
            let bytes = std::fs::read(&f).ok()?;
            let face = ttf_parser::Face::parse(&bytes, 0).ok()?;
            let family = face
                .names()
                .into_iter()
                .filter(|n| n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY || n.name_id == ttf_parser::name_id::FAMILY)
                .filter(|n| n.is_unicode())
                .min_by_key(|n| if n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY { 0 } else { 1 })
                .and_then(|n| n.to_string())?;
            Some((family, bytes))
        })
        .clone()
}

/// The family to use for a font setting: a file's own family name, an installed
/// family as written, or `fallback` when a file can't be read.
pub fn font_family(v: &str, fallback: &str) -> String {
    if v.trim().is_empty() {
        return fallback.into();
    }
    let fam = if is_font_file(v) { font_file(v).map(|(f, _)| f).unwrap_or_default() } else { v.trim().to_string() };
    if safe_family(&fam) { fam } else { fallback.into() }
}

/// A font family name is written into the sway config, a live sway command and
/// foot.ini: only plain names, so a theme file can never add commands or config lines.
pub fn safe_family(f: &str) -> bool {
    !f.is_empty() && f.len() <= 64 && f.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '.' | '-'))
}

/// Make a font file visible to everything else (sway titles via pango, foot):
/// link it into ~/.local/share/fonts/olaf and refresh fontconfig.
pub fn install_font_file(v: &str) {
    let Some(src) = file(v) else { return };
    let Some(name) = src.file_name() else { return };
    let dir = crate::home().join(".local/share/fonts/olaf");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let link = dir.join(name);
    if std::fs::read_link(&link).ok().as_deref() == Some(src.as_path()) {
        return;
    }
    let _ = std::fs::remove_file(&link);
    if std::os::unix::fs::symlink(&src, &link).is_ok() {
        let _ = std::process::Command::new("fc-cache").arg("-f").arg(&dir).spawn();
    }
}

/// The small preview of a wallpaper setting: `<name>.thumb.jpg` next to the image,
/// else the image itself; the default landscape when unset or unusable.
pub fn wallpaper_thumb(v: &str) -> Option<PathBuf> {
    let img = file(v).or_else(|| {
        [crate::home().join(".local/share/backgrounds/olaf/teton.jpg"), PathBuf::from("/usr/share/backgrounds/olaf/teton.jpg")]
            .into_iter()
            .find(|p| p.exists())
    })?;
    let stem = img.file_stem()?.to_string_lossy().to_string();
    let thumb = img.with_file_name(format!("{stem}.thumb.jpg"));
    if thumb.exists() {
        return Some(thumb);
    }
    matches!(img.extension().and_then(|e| e.to_str()), Some("jpg" | "jpeg" | "png")).then_some(img)
}

/// The wallpaper on screen: what olafwallpaper shows (the user's choice, else the
/// default landscape), with links resolved.
pub fn current_wallpaper() -> Option<PathBuf> {
    [crate::home().join(".config/olaf/wallpaper"), crate::home().join(".local/share/backgrounds/olaf/teton.jpg"), PathBuf::from("/usr/share/backgrounds/olaf/teton.jpg")]
        .into_iter()
        .find(|p| p.exists())
        .and_then(|p| std::fs::canonicalize(p).ok())
}

/// How bright (0 = black, 1 = white) the top `frac` of a picture is: the band the
/// bar sits on. Read from a small thumbnail, so even a 4K photo takes a moment.
pub fn top_brightness(path: &std::path::Path, frac: f32) -> Option<f32> {
    let img = image::open(path).ok()?.thumbnail(96, 96).to_luma8();
    let rows = ((img.height() as f32 * frac).ceil() as u32).clamp(1, img.height());
    let (mut sum, mut n) = (0u64, 0u64);
    for y in 0..rows {
        for x in 0..img.width() {
            sum += img.get_pixel(x, y).0[0] as u64;
            n += 1;
        }
    }
    (n > 0).then(|| sum as f32 / n as f32 / 255.0)
}

// Themes: one file per theme.
//   built in:  /usr/share/olaf/assets/themes/<name>/<name>.toml   (the image; read in place)
//   your own:  ~/.config/olaf/themes/<name>.toml  (or <name>/<name>.toml with its own assets)
//   chosen:    ~/.config/olaf/theme   (one line: the theme's name)
// A theme of your own with a built-in theme's name takes its place.

/// The theme used when none is chosen (or the chosen one is gone).
pub const DEFAULT_THEME: &str = "dark";

/// Your own themes (~/.config/olaf/themes).
pub fn themes_dir() -> PathBuf {
    crate::config_dir().join("themes")
}

/// Built-in themes: assets/themes/<name>/<name>.toml in each asset root
/// (~/.local/share/olaf/assets is where `make vm-push` puts them, then the image's).
pub fn shipped_theme_dirs() -> Vec<PathBuf> {
    asset_roots().iter().map(|r| r.join("themes")).collect()
}

/// The file holding the chosen theme's name.
pub fn selection_path() -> PathBuf {
    crate::config_dir().join("theme")
}

/// `<dir>/<name>.toml` or `<dir>/<name>/<name>.toml`.
fn in_dir(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    [dir.join(format!("{name}.toml")), dir.join(name).join(format!("{name}.toml"))].into_iter().find(|p| p.is_file())
}

/// Is this a usable theme name (a file name, nothing that walks out of the folder)?
fn ok_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && !n.starts_with('.') && n.chars().all(|c| c.is_alphanumeric() || " _-.".contains(c))
}

/// A theme's file by name: yours first, then the built-in one.
pub fn theme_file(name: &str) -> Option<PathBuf> {
    if !ok_name(name) {
        return None;
    }
    std::iter::once(themes_dir()).chain(shipped_theme_dirs()).find_map(|d| in_dir(&d, name))
}

/// The chosen theme's name (DEFAULT_THEME when none is chosen).
pub fn selected_theme_name() -> String {
    migrate_v1();
    std::fs::read_to_string(selection_path())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| ok_name(s))
        .unwrap_or_else(|| DEFAULT_THEME.into())
}

/// The chosen theme's file, if it exists.
pub fn selected_theme_file() -> Option<PathBuf> {
    theme_file(&selected_theme_name())
}

/// Choose a theme by its file. A file from outside the two theme folders is copied
/// into yours first (that's how you add a theme), never over one of the same name.
pub fn select_theme(path: &std::path::Path) -> std::io::Result<PathBuf> {
    let name = theme_name(path);
    if !ok_name(&name) {
        return Err(std::io::Error::other(format!("\"{name}\" is not a usable theme name")));
    }
    // compare real paths: on image-based Fedora /home is a link to /var/home
    let known = theme_file(&name).is_some_and(|f| same_file(&f, path));
    let file = if known {
        path.to_path_buf()
    } else {
        let dst = themes_dir().join(format!("{name}.toml"));
        if dst.exists() && !same_file(&dst, path) {
            return Err(std::io::Error::other(format!("you already have a theme called \"{name}\"")));
        }
        std::fs::create_dir_all(themes_dir())?;
        std::fs::copy(path, &dst)?;
        dst
    };
    std::fs::create_dir_all(crate::config_dir())?;
    std::fs::write(selection_path(), format!("{name}\n"))?;
    Ok(file)
}

/// Is this one of the image's built-in themes (not editable in place)?
pub fn is_shipped(path: &std::path::Path) -> bool {
    let real = |p: &std::path::Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let path = real(path);
    shipped_theme_dirs().iter().any(|d| path.starts_with(real(d)))
}

/// The same file, whichever links lead to it.
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// Before one-file-per-theme, shipped themes were copied into ~/.config/olaf/themes
/// (listed in .seeded), the chosen one copied again to theme.toml, and its path kept
/// in appearance-file. Once: drop copies identical to the built-in theme, and move
/// the others (older copies, or ones you edited) to themes/before-update/, which is
/// not loaded, so the built-in themes and their updates take effect and nothing is
/// lost. Carry over the choice.
fn migrate_v1() {
    let cfg = crate::config_dir();
    let seeded = themes_dir().join(".seeded");
    let old_choice = cfg.join("appearance-file");
    if !seeded.exists() && !old_choice.exists() {
        return;
    }
    for name in std::fs::read_to_string(&seeded).unwrap_or_default().lines() {
        let mine = themes_dir().join(name);
        let stem = name.trim_end_matches(".toml");
        let shipped = shipped_theme_dirs().iter().find_map(|d| in_dir(d, stem));
        if let (Ok(a), Some(Ok(b))) = (std::fs::read(&mine), shipped.map(std::fs::read)) {
            if a == b {
                let _ = std::fs::remove_file(&mine);
            } else {
                let keep = themes_dir().join("before-update");
                let _ = std::fs::create_dir_all(&keep);
                let _ = std::fs::rename(&mine, keep.join(name));
            }
        }
    }
    let _ = std::fs::remove_file(&seeded);
    if let Ok(p) = std::fs::read_to_string(&old_choice) {
        let name = theme_name(std::path::Path::new(p.trim()));
        if ok_name(&name) && !selection_path().exists() {
            let _ = std::fs::write(selection_path(), format!("{name}\n"));
        }
    }
    let _ = std::fs::remove_file(&old_choice);
    let live = cfg.join("theme.toml");
    if live.exists() {
        let _ = std::fs::rename(&live, cfg.join("theme.toml.old"));
    }
}

/// Does this file look like an appearance file? Any TOML parses into a Theme (every
/// key has a default), so it must also have at least one of the theme's sections.
pub fn is_theme_file(p: &std::path::Path) -> bool {
    let Ok(s) = std::fs::read_to_string(p) else { return false };
    let Ok(t) = s.parse::<toml::Table>() else { return false };
    ["colors", "glass", "shape", "font", "bar", "assets", "controls"].iter().any(|k| t.get(*k).is_some_and(|v| v.is_table()))
        && toml::from_str::<crate::Theme>(&s).is_ok()
}

/// Every theme, yours and built in, one file per name (yours wins), sorted by name.
pub fn appearance_files() -> Vec<PathBuf> {
    migrate_v1();
    let mut by_name = std::collections::BTreeMap::new();
    for d in std::iter::once(themes_dir()).chain(shipped_theme_dirs()) {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let f = if p.is_dir() { p.join(format!("{}.toml", p.file_name().unwrap_or_default().to_string_lossy())) } else { p };
            let name = theme_name(&f);
            if f.extension().is_some_and(|e| e == "toml") && ok_name(&name) && !by_name.contains_key(&name) && is_theme_file(&f) {
                by_name.insert(name, f);
            }
        }
    }
    by_name.into_values().collect()
}

/// What a theme is called everywhere: its file name without `.toml`.
pub fn theme_name(p: &std::path::Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // one test: it changes HOME / XDG_CONFIG_HOME for the whole process
    #[test]
    fn one_file_per_theme() {
        let home = std::env::temp_dir().join(format!("olaftheme{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::remove_var("XDG_CONFIG_HOME");
        }
        let theme = |name: &str| format!("name = \"{name}\"\n[colors]\naccent = \"#112233\"\n");
        let shipped = home.join(".local/share/olaf/assets/themes");
        for n in ["dark", "light"] {
            std::fs::create_dir_all(shipped.join(n)).unwrap();
            std::fs::write(shipped.join(n).join(format!("{n}.toml")), theme(n)).unwrap();
        }
        // nothing chosen: the built-in default, read in place
        assert_eq!(selected_theme_file(), Some(shipped.join("dark/dark.toml")));
        assert_eq!(crate::Theme::load().name, "dark");
        // your own theme of the same name replaces the built-in one
        std::fs::create_dir_all(themes_dir()).unwrap();
        std::fs::write(themes_dir().join("light.toml"), theme("my light")).unwrap();
        let files = appearance_files();
        assert_eq!(files, vec![shipped.join("dark/dark.toml"), themes_dir().join("light.toml")]);
        // choosing a file from elsewhere copies it in and selects it by name
        let elsewhere = home.join("Downloads/sunset.toml");
        std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
        std::fs::write(&elsewhere, theme("sunset")).unwrap();
        assert_eq!(select_theme(&elsewhere).unwrap(), themes_dir().join("sunset.toml"));
        assert_eq!(std::fs::read_to_string(selection_path()).unwrap().trim(), "sunset");
        assert_eq!(crate::Theme::load().name, "sunset");
        // ...but never over one of yours with the same name
        std::fs::write(&elsewhere, theme("other")).unwrap();
        assert!(select_theme(&elsewhere).is_err());
        // names can't walk out of the folders
        assert!(theme_file("../etc/passwd").is_none());
        // a built-in theme reached through a link (image-based Fedora: /home -> /var/home)
        // is chosen in place, never copied into your themes
        let link = std::env::temp_dir().join(format!("olafthemelink{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&home, &link).unwrap();
        let via_link = link.join(".local/share/olaf/assets/themes/dark/dark.toml");
        assert_eq!(select_theme(&via_link).unwrap(), via_link);
        assert!(!themes_dir().join("dark.toml").exists(), "built-in theme copied through a link");
        assert!(is_shipped(&via_link));
        std::fs::remove_file(&link).unwrap();
        // migration from copies + theme.toml + appearance-file
        std::fs::remove_file(selection_path()).unwrap();
        std::fs::write(themes_dir().join("dark.toml"), theme("dark")).unwrap(); // identical seeded copy
        std::fs::write(themes_dir().join(".seeded"), "dark.toml\nlight.toml\n").unwrap();
        std::fs::write(crate::config_dir().join("theme.toml"), theme("live")).unwrap();
        std::fs::write(themes_dir().join("mine.toml"), theme("mine")).unwrap(); // not seeded: yours
        std::fs::write(crate::config_dir().join("appearance-file"), themes_dir().join("light.toml").to_string_lossy().as_bytes()).unwrap();
        assert_eq!(selected_theme_name(), "light");
        assert!(!themes_dir().join("dark.toml").exists(), "identical copy dropped");
        assert!(themes_dir().join("before-update/light.toml").exists(), "older/edited copy kept aside");
        assert!(themes_dir().join("mine.toml").exists(), "your own theme untouched");
        assert_eq!(selected_theme_file(), Some(shipped.join("light/light.toml")));
        assert!(crate::config_dir().join("theme.toml.old").exists());
        assert!(!crate::config_dir().join("appearance-file").exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
