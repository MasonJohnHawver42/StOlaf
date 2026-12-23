//! Workspaces + layouts via the sway IPC socket, and the olaflayout daemon state.

use futures::StreamExt;
use swayipc_async::{Connection, EventType};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ws {
    pub num: i32,
    pub name: String,
    pub focused: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// sway only keeps workspaces that are focused or have windows
    pub workspaces: Vec<Ws>,
    pub focused: String,
    /// olaflayout id of the focused workspace (tile, dwindle, ...)
    pub layout: String,
    pub swayfx: bool,
}

/// SwayFX prints "swayfx version …". Plain sway has no blur and rejects SwayFX commands.
/// The installed package is checked too, so detection doesn't hinge on the version string.
pub fn is_swayfx() -> bool {
    std::path::Path::new("/usr/share/licenses/swayfx").exists()
        || std::path::Path::new("/usr/share/doc/swayfx").exists()
        || std::process::Command::new("sway")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("swayfx"))
        .unwrap_or(false)
}

pub fn layout_of(ws: &str) -> String {
    let p = crate::runtime_dir().join("olaflayout.json");
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get(ws).and_then(|x| x.as_str()).map(String::from))
        .unwrap_or_else(|| std::env::var("OLAF_LAYOUT_DEFAULT").unwrap_or_else(|_| "tile".into()))
}

pub async fn read() -> Option<State> {
    let mut c = Connection::new().await.ok()?;
    let ws = c.get_workspaces().await.ok()?;
    let mut list: Vec<Ws> = ws.iter().map(|w| Ws { num: w.num, name: w.name.clone(), focused: w.focused }).collect();
    list.sort_by_key(|w| w.num);
    let focused = list.iter().find(|w| w.focused).map(|w| w.name.clone()).unwrap_or_default();
    let swayfx = c
        .get_version()
        .await
        .map(|v| v.human_readable.to_lowercase().contains("fx") || v.loaded_config_file_name.contains("swayfx"))
        .unwrap_or(false);
    Some(State { layout: layout_of(&focused), focused, workspaces: list, swayfx })
}

/// Yields whenever workspaces, outputs or olaflayout change. Tick events carry
/// their payload, so other programs can poke the bar: `swaymsg -t send_tick olafbar:keys`.
pub async fn watch(mut out: futures::channel::mpsc::Sender<Option<String>>) {
    use futures::SinkExt;
    use swayipc_async::Event;
    loop {
        if let Ok(c) = Connection::new().await {
            if let Ok(mut events) = c.subscribe([EventType::Workspace, EventType::Tick, EventType::Output]).await {
                let _ = out.send(None).await;
                while let Some(ev) = events.next().await {
                    let msg = match ev {
                        Ok(Event::Tick(t)) if !t.first => Some(t.payload),
                        Ok(_) => None,
                        Err(_) => break,
                    };
                    if out.send(msg).await.is_err() {
                        break;
                    }
                }
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

/// One window in a workspace preview, in output coordinates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Win {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub app: String,
    /// the window that has (or would get) focus on its workspace
    pub focused: bool,
    pub floating: bool,
}

/// A workspace as the overview draws it: the output's size and its windows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WsView {
    pub num: i32,
    pub name: String,
    pub focused: bool,
    pub w: f32,
    pub h: f32,
    pub layout: String,
    pub windows: Vec<Win>,
}

pub(crate) fn label(n: &swayipc_async::Node) -> String {
    let raw = n
        .app_id
        .clone()
        .or_else(|| n.window_properties.as_ref().and_then(|p| p.class.clone()))
        .or_else(|| n.name.clone())
        .unwrap_or_default();
    app_name(&raw)
}

/// A readable app name from an app id or X11 class ("org.gnome.TextEditor" -> "Text Editor").
pub(crate) fn app_name(raw: &str) -> String {
    match raw {
        "foot" | "footclient" | "olafshot" => "Terminal".into(),
        "org.mozilla.firefox" | "firefox" => "Firefox".into(),
        "org.gnome.Nautilus" | "nautilus" => "Files".into(),
        "gnome-system-monitor" | "org.gnome.SystemMonitor" => "System Monitor".into(),
        "code" | "Code" | "code-url-handler" => "VS Code".into(),
        "olafsettings" => "Settings".into(),
        _ => {
            // "org.gnome.TextEditor" -> "Text Editor": the last part, CamelCase split into words
            let last = raw.rsplit('.').next().unwrap_or(raw);
            let mut out = String::new();
            let mut prev_lower = false;
            for ch in last.chars() {
                if ch.is_uppercase() && prev_lower {
                    out.push(' ');
                }
                prev_lower = ch.is_lowercase();
                out.push(ch);
            }
            let mut c = out.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

pub(crate) fn leaves(n: &swayipc_async::Node, out: &mut Vec<(swayipc_async::Node, bool)>, floating: bool) {
    use swayipc_async::NodeType;
    if n.nodes.is_empty() && n.floating_nodes.is_empty() && matches!(n.node_type, NodeType::Con | NodeType::FloatingCon) {
        out.push((n.clone(), floating));
        return;
    }
    for c in &n.nodes {
        leaves(c, out, floating);
    }
    for c in &n.floating_nodes {
        leaves(c, out, true);
    }
}

/// Every workspace with its windows, for the workspace overview.
pub async fn overview() -> Vec<WsView> {
    use swayipc_async::NodeType;
    let Ok(mut c) = Connection::new().await else { return vec![] };
    let Ok(tree) = c.get_tree().await else { return vec![] };
    let mut out = vec![];
    for o in tree.nodes.iter().filter(|o| o.node_type == NodeType::Output && !o.name.as_deref().unwrap_or("").starts_with("__")) {
        for ws in o.nodes.iter().filter(|w| w.node_type == NodeType::Workspace) {
            let mut wins = vec![];
            leaves(ws, &mut wins, false);
            let first = ws.focus.first().copied();
            // the focus list holds direct children: walk down to the leaf it leads to
            let mut lead = first;
            let mut node = ws;
            while let Some(id) = lead {
                match node.nodes.iter().chain(node.floating_nodes.iter()).find(|c| c.id == id) {
                    Some(c) => {
                        node = c;
                        lead = c.focus.first().copied();
                    }
                    None => break,
                }
            }
            let focused_leaf = node.id;
            let name = ws.name.clone().unwrap_or_default();
            out.push(WsView {
                num: ws.num.unwrap_or(0),
                focused: ws.focused || wins.iter().any(|(n, _)| n.focused),
                w: o.rect.width as f32,
                h: o.rect.height as f32,
                layout: layout_of(&name),
                name,
                windows: wins
                    .iter()
                    .map(|(n, fl)| Win {
                        x: (n.rect.x - o.rect.x) as f32,
                        y: (n.rect.y - o.rect.y) as f32,
                        w: n.rect.width as f32,
                        h: n.rect.height as f32,
                        app: label(n),
                        focused: n.id == focused_leaf,
                        floating: *fl,
                    })
                    .collect(),
            });
        }
    }
    out.sort_by_key(|w| w.num);
    out
}

fn focused_node(n: &swayipc_async::Node) -> Option<&swayipc_async::Node> {
    if n.focused {
        return Some(n);
    }
    n.nodes.iter().chain(n.floating_nodes.iter()).find_map(focused_node)
}

/// Set the corner radius of every window. SwayFX only updates existing windows
/// when `corner_radius` runs with no window in context; an IPC command always runs
/// in the focused window's context (and silently changes nothing). So focus the
/// workspace for a moment, set it, and give focus back.
pub async fn corner_radius_all(r: i32) -> bool {
    use std::sync::atomic::{AtomicI32, Ordering};
    use swayipc_async::NodeType;
    // other settings save too: only touch focus when the radius really changed
    static LAST: AtomicI32 = AtomicI32::new(i32::MIN);
    if LAST.swap(r, Ordering::Relaxed) == r {
        return true;
    }
    let Ok(mut c) = Connection::new().await else { return false };
    let focus = |t: &swayipc_async::Node| focused_node(t).map(|n| (n.id, n.node_type));
    let Some(was) = c.get_tree().await.ok().as_ref().and_then(focus) else { return false };
    let window = matches!(was.1, NodeType::Con | NodeType::FloatingCon);
    if window {
        for _ in 0..8 {
            let _ = c.run_command("focus parent").await;
            match c.get_tree().await.ok().as_ref().and_then(focus) {
                Some((_, NodeType::Con | NodeType::FloatingCon)) => continue,
                _ => break,
            }
        }
    }
    let ok = c.run_command(format!("corner_radius {r}")).await.map(|v| v.iter().all(|x| x.is_ok())).unwrap_or(false);
    if window {
        let _ = c.run_command(format!("[con_id={}] focus", was.0)).await;
    }
    ok
}

/// Switch to workspace `num` (if needed) and give it layout `id`.
pub async fn set_layout_on(num: i32, id: String) -> bool {
    goto(num).await;
    set_layout(id).await
}

pub async fn command(cmd: String) -> bool {
    match Connection::new().await {
        Ok(mut c) => c.run_command(cmd).await.map(|r| r.iter().all(|x| x.is_ok())).unwrap_or(false),
        Err(_) => false,
    }
}

/// Run several commands, one IPC message each: never joined with ';', so a value in
/// one command can't start another.
/// Display connectors with nothing plugged in ("HDMI-A-1", "DP-2"), from
/// /sys/class/drm/card*-<connector>/status, named the way sway names outputs.
pub fn unplugged_connectors() -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            // card0-HDMI-A-1 -> HDMI-A-1 (skip cardN itself and renderD*)
            let Some((card, conn)) = n.split_once('-') else { continue };
            if !card.starts_with("card") || conn.starts_with("Writeback") || conn.starts_with("Virtual") {
                continue;
            }
            if std::fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "disconnected") {
                out.push(conn.to_string());
            }
        }
    }
    out.sort();
    out
}

/// Send a tick (the bar listens for `olafbar:<cmd>`).
pub async fn tick(payload: String) -> bool {
    match Connection::new().await {
        Ok(mut c) => c.send_tick(payload).await.unwrap_or(false),
        Err(_) => false,
    }
}

pub async fn commands(cmds: Vec<String>) -> bool {
    let Ok(mut c) = Connection::new().await else { return false };
    let mut ok = true;
    for cmd in cmds {
        ok &= c.run_command(cmd).await.map(|r| r.iter().all(|x| x.is_ok())).unwrap_or(false);
    }
    ok
}

pub async fn goto(num: i32) -> bool {
    command(format!("workspace number {num}")).await
}

/// Launch through sway so the window opens on the current workspace and tiles.
pub async fn exec(cmdline: String) -> bool {
    command(format!("exec {cmdline}")).await
}

pub async fn set_layout(id: String) -> bool {
    crate::act("olaflayout", &["set", &id]).await
}

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub name: String,
    pub model: String,
    pub width: i32,
    pub height: i32,
    pub refresh: f32,
    pub scale: f64,
    pub active: bool,
    pub focused: bool,
    /// position + size in the layout (logical px), what grim -g expects
    pub x: i32,
    pub y: i32,
    pub lw: i32,
    pub lh: i32,
}

pub async fn outputs() -> Vec<Output> {
    let Ok(mut c) = Connection::new().await else { return vec![] };
    c.get_outputs()
        .await
        .map(|v| {
            v.into_iter()
                .map(|o| Output {
                    name: o.name.clone(),
                    model: format!("{} {}", o.make, o.model).trim().to_string(),
                    width: o.current_mode.map(|m| m.width).unwrap_or(0),
                    height: o.current_mode.map(|m| m.height).unwrap_or(0),
                    refresh: o.current_mode.map(|m| m.refresh as f32 / 1000.0).unwrap_or(0.0),
                    scale: o.scale.unwrap_or(1.0),
                    active: o.active,
                    focused: o.focused,
                    x: o.rect.x,
                    y: o.rect.y,
                    lw: o.rect.width,
                    lh: o.rect.height,
                })
                .collect()
        })
        .unwrap_or_default()
}
