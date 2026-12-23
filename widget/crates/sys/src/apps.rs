//! Installed applications (.desktop files) + launch history for ranking.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub comment: String,
    /// the command, for showing and searching (from `argv`)
    pub exec: String,
    /// Exec= parsed per the Desktop Entry spec: started directly, never through a shell
    /// or sway's command parser
    pub argv: Vec<String>,
    pub keywords: String,
    pub terminal: bool,
    /// Icon= from the desktop file (theme name or path)
    pub icon: String,
    /// our own icon (widget/assets/apps/<asset>.svg) for apps we know
    pub asset: Option<&'static str>,
}

/// Apps we present our way: desktop id -> (name shown, icon asset).
const KNOWN: &[(&str, &str, &str)] = &[
    ("foot.desktop", "Terminal", "terminal"),
    ("org.mozilla.firefox.desktop", "Firefox", "browser"),
    ("firefox.desktop", "Firefox", "browser"),
    ("org.gnome.Nautilus.desktop", "Files", "files"),
    ("code.desktop", "VS Code", "code"),
    ("olafscreenshot.desktop", "Screenshot", "screenshot"),
    ("olafsettings.desktop", "Settings", "settings"),
    ("blueman-manager.desktop", "Bluetooth Devices", "bluetooth"),
    ("network.cycles.wdisplays.desktop", "Displays", "displays"),
    ("org.pulseaudio.pavucontrol.desktop", "Volume Mixer", "mixer"),
    ("org.gnome.SystemMonitor.desktop", "System Monitor", "monitor"),
    ("gnome-system-monitor.desktop", "System Monitor", "monitor"),
    ("system-config-printer.desktop", "Printers", "printer"),
    ("nm-connection-editor.desktop", "Network Connections", "network"),
];

/// Helpers and duplicates that should not clutter the launcher.
const HIDE: &[&str] = &[
    "footclient.desktop", "foot-server.desktop", "org.freedesktop.Xwayland.desktop", "geoclue-demo-agent.desktop",
    "nm-applet.desktop", "xdg-desktop-portal-gtk.desktop", "panel-desktop-handler.desktop", "panel-preferences.desktop",
    "htop.desktop", "org.gnome.Nautilus.Autorun.desktop", "nautilus-autorun-software.desktop", "blueman-adapters.desktop",
    "lxpolkit.desktop", "fuzzel.desktop", "mako.desktop",
];

fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut v = vec![std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(&home).join(".local/share"))];
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    v.push(PathBuf::from(&home).join(".local/share/flatpak/exports/share"));
    v.push("/var/lib/flatpak/exports/share".into());
    v
}

fn parse(id: String, text: &str) -> Option<App> {
    let mut in_entry = false;
    let mut kv: HashMap<&str, &str> = HashMap::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            kv.entry(k.trim()).or_insert(v.trim());
        }
    }
    let yes = |k| kv.get(k).map(|v| *v == "true").unwrap_or(false);
    if kv.get("Type") != Some(&"Application") || yes("NoDisplay") || yes("Hidden") {
        return None;
    }
    if let Some(only) = kv.get("OnlyShowIn") {
        if !only.split(';').any(|d| d.eq_ignore_ascii_case("sway") || d.eq_ignore_ascii_case("wlroots")) {
            return None;
        }
    }
    let name = kv.get("Name")?.to_string();
    let argv = exec_argv(kv.get("Exec")?, &name);
    if argv.is_empty() {
        return None;
    }
    let exec = argv.join(" ");
    Some(App {
        id,
        argv,
        name,
        comment: kv.get("Comment").or(kv.get("GenericName")).unwrap_or(&"").to_string(),
        keywords: kv.get("Keywords").unwrap_or(&"").replace(';', " "),
        terminal: yes("Terminal"),
        icon: kv.get("Icon").unwrap_or(&"").to_string(),
        asset: None,
        exec,
    })
}

pub fn list() -> Vec<App> {
    let mut seen = std::collections::HashSet::new();
    let mut apps = vec![];
    for d in data_dirs() {
        let Ok(rd) = std::fs::read_dir(d.join("applications")) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("desktop") {
                continue;
            }
            let id = p.file_name().unwrap().to_string_lossy().to_string();
            if !seen.insert(id.clone()) || HIDE.contains(&id.as_str()) {
                continue;
            }
            if let Some(mut a) = std::fs::read_to_string(&p).ok().and_then(|t| parse(id, &t)) {
                if let Some((_, name, asset)) = KNOWN.iter().find(|(k, _, _)| *k == a.id) {
                    // keep the original name searchable ("foot", "nautilus")
                    a.keywords = format!("{} {}", a.keywords, a.name);
                    a.name = name.to_string();
                    a.asset = Some(asset);
                }
                apps.push(a);
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

/// Exec= -> argv, per the Desktop Entry spec: the key's string escapes (\s \n \t \r \\),
/// then quoting ("..." with \" \` \$ \\ inside), then field codes: %f %F %u %U %d %D %n
/// %N %v %m %k %i are dropped (the launcher opens no files), %c is the app name, %% is %.
pub fn exec_argv(exec: &str, name: &str) -> Vec<String> {
    // 1. string escapes of the desktop file itself
    let mut raw = String::new();
    let mut it = exec.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('s') => raw.push(' '),
                Some('n') => raw.push('\n'),
                Some('t') => raw.push('\t'),
                Some('r') => raw.push('\r'),
                Some('\\') => raw.push_str("\\\\"),   // stays an escape for the quoting step
                Some(o) => { raw.push('\\'); raw.push(o); }
                None => {}
            }
        } else {
            raw.push(c);
        }
    }
    // 2. split into arguments, honouring double quotes
    let (mut args, mut cur, mut inq, mut any) = (Vec::new(), String::new(), false, false);
    let mut it = raw.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => { inq = !inq; any = true; }
            '\\' if inq => { if let Some(n) = it.next() { cur.push(n); } }
            c if c.is_whitespace() && !inq => {
                if any || !cur.is_empty() { args.push(std::mem::take(&mut cur)); any = false; }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        args.push(cur);
    }
    // 3. field codes
    let mut out = Vec::new();
    for a in args {
        match a.as_str() {
            "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" | "%k" | "%i" => continue,
            "%c" => { out.push(name.to_string()); continue; }
            _ => {}
        }
        let mut s = String::new();
        let mut cs = a.chars().peekable();
        while let Some(c) = cs.next() {
            if c == '%' {
                match cs.next() {
                    Some('%') => s.push('%'),
                    Some('c') => s.push_str(name),
                    _ => {}   // any other embedded field code is dropped
                }
            } else {
                s.push(c);
            }
        }
        out.push(s);
    }
    out
}

/// What to run for an app (terminal apps inside foot).
pub fn command(a: &App) -> Vec<String> {
    let mut v = if a.terminal { vec!["foot".to_string(), "-e".to_string()] } else { vec![] };
    v.extend(a.argv.iter().cloned());
    v
}

/// Start an app directly (its own process group, so it outlives the bar), from $HOME.
pub fn launch(a: &App) -> bool {
    use std::os::unix::process::CommandExt;
    let argv = command(a);
    let Some((prog, rest)) = argv.split_first() else { return false };
    std::process::Command::new(prog)
        .args(rest)
        .current_dir(crate::home_dir())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .is_ok()
}

// ---- history: how often / how recently each app was launched

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Use {
    pub count: u32,
    pub last: u64,
}

fn history_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::env::var("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(home).join(".local/state")).join("olaf/launcher.json")
}

pub fn history() -> HashMap<String, Use> {
    std::fs::read_to_string(history_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn record(id: &str) {
    let mut h = history();
    let e = h.entry(id.to_string()).or_default();
    e.count += 1;
    e.last = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let p = history_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, serde_json::to_string(&h).unwrap_or_default());
}

/// Higher = better. 0 = no match. Frecency breaks ties and ranks the empty query.
pub fn score(a: &App, q: &str, h: &HashMap<String, Use>) -> f32 {
    let name = a.name.to_lowercase();
    let base = if q.is_empty() {
        1.0
    } else if name.starts_with(q) {
        100.0
    } else if name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        70.0
    } else if name.contains(q) {
        50.0
    } else if a.keywords.to_lowercase().contains(q) || a.comment.to_lowercase().contains(q) || a.exec.to_lowercase().contains(q) {
        20.0
    } else {
        return 0.0;
    };
    let f = h.get(&a.id).map(|u| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let days = (now.saturating_sub(u.last)) as f32 / 86400.0;
        (u.count as f32).ln_1p() * 8.0 / (1.0 + days / 7.0)
    });
    base + f.unwrap_or(0.0)
}

/// The file for an Icon= value: a path, or a name looked up in the hicolor
/// theme (largest first) and pixmaps. Cached; most apps have one.
pub fn icon_file(name: &str) -> Option<PathBuf> {
    use std::sync::{LazyLock, Mutex};
    static CACHE: LazyLock<Mutex<HashMap<String, Option<PathBuf>>>> = LazyLock::new(Default::default);
    if name.is_empty() {
        return None;
    }
    if let Some(hit) = CACHE.lock().unwrap().get(name) {
        return hit.clone();
    }
    let found = if name.starts_with('/') {
        Some(PathBuf::from(name)).filter(|p| p.exists())
    } else {
        let mut cands = vec![];
        for d in data_dirs() {
            let h = d.join("icons/hicolor");
            cands.push(h.join(format!("scalable/apps/{name}.svg")));
            for s in ["512x512", "256x256", "128x128", "96x96", "64x64", "48x48"] {
                cands.push(h.join(format!("{s}/apps/{name}.png")));
            }
            cands.push(d.join(format!("pixmaps/{name}.svg")));
            cands.push(d.join(format!("pixmaps/{name}.png")));
        }
        cands.into_iter().find(|p| p.exists())
    };
    CACHE.lock().unwrap().insert(name.to_string(), found.clone());
    found
}


#[cfg(test)]
mod tests {
    use super::exec_argv;

    #[test]
    fn exec_lines_parse_per_spec() {
        assert_eq!(exec_argv("firefox %u", "Firefox"), ["firefox"]);
        assert_eq!(exec_argv("code --unity-launch %F", "Code"), ["code", "--unity-launch"]);
        // quoting: ';' and ',' stay inside one argument (sway would have split them)
        assert_eq!(exec_argv(r#"sh -c "echo a; echo b, c""#, "x"), ["sh", "-c", "echo a; echo b, c"]);
        assert_eq!(exec_argv(r#"prog "with \"quote\"" plain"#, "x"), ["prog", "with \"quote\"", "plain"]);
        assert_eq!(exec_argv("prog --title=%c 100%%", "My App"), ["prog", "--title=My App", "100%"]);
        // \s is unescaped before splitting, so unquoted it separates (spec); quoted it doesn't
        assert_eq!(exec_argv(r"prog a\sb", "x"), ["prog", "a", "b"]);
        assert_eq!(exec_argv(r#"prog "a\sb""#, "x"), ["prog", "a b"]);
        assert_eq!(exec_argv("prog \"\"", "x"), ["prog", ""]);
        assert!(exec_argv("   ", "x").is_empty());
    }
}
