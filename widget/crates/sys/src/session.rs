//! What is open before the session ends (Shut down / Restart / Log out): windows
//! with unsaved work, terminals still running a job, shutdown locks; and the polite
//! close request that lets each app ask about its own unsaved work.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// the title carries a "modified" mark (● / • / * / (modified) / [+])
    Unsaved,
    /// a terminal running something other than its shell
    Busy,
    /// a logind shutdown lock (a system update, disc burning, ...)
    Lock,
    /// anything else: closes without asking
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// sway container id (0 for a shutdown lock)
    pub id: i64,
    pub pid: Option<i32>,
    /// "Code", "Terminal", or the lock's owner
    pub app: String,
    /// the window title, "running cargo build (2 min)", or the lock's reason
    pub detail: String,
    pub kind: Kind,
}

/// Does a window title say there is unsaved work? Editors mark it at the start or
/// the end: "● main.rs - Code", "*notes.txt - Text Editor", "photo.xcf (modified)",
/// vim's "[+]".
pub fn unsaved_title(t: &str) -> bool {
    let t = t.trim();
    let lower = t.to_lowercase();
    t.starts_with(['●', '•', '*']) || t.ends_with('*') || t.contains("[+]") || lower.contains("(modified)") || lower.contains("— modified") || lower.contains("- modified")
}

const SHELLS: &[&str] = &["bash", "zsh", "fish", "sh", "dash", "nu", "elvish", "xonsh", "tcsh", "ksh"];
const TERMINALS: &[&str] = &["foot", "footclient", "kitty", "Alacritty", "alacritty", "org.wezfurlong.wezterm", "com.mitchellh.ghostty", "org.gnome.Ptyxis", "org.gnome.Console"];

/// /proc/<pid>/stat fields after the command name: [state, ppid, pgrp, session, tty, tpgid, ...]
fn stat(pid: i32) -> Option<(String, Vec<i64>)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (l, r) = (s.find('(')?, s.rfind(')')?);
    let comm = s[l + 1..r].to_string();
    let rest = s[r + 2..].split_whitespace().skip(1).map(|f| f.parse().unwrap_or(0)).collect();
    Some((comm, rest))
}

fn children(pid: i32) -> Vec<i32> {
    // /proc/<pid>/task/*/children lists direct children (CONFIG_PROC_CHILDREN, on in Fedora)
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(format!("/proc/{pid}/task")) {
        for t in rd.flatten() {
            if let Ok(s) = std::fs::read_to_string(t.path().join("children")) {
                out.extend(s.split_whitespace().filter_map(|p| p.parse::<i32>().ok()));
            }
        }
    }
    out
}

fn cmdline(pid: i32) -> String {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|b| b.split(|c| *c == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).to_string()).collect::<Vec<_>>())
        .unwrap_or_default()
        .iter()
        .take(4)
        .map(|a| a.rsplit('/').next().unwrap_or(a).to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// How long a process has run, "2 min" / "40 s".
fn age(pid: i32) -> Option<String> {
    let (_, f) = stat(pid)?;
    // starttime is field 22 of stat; f starts at field 4 (ppid), so index 18
    let start = *f.get(18)? as f64 / 100.0; // clock ticks; 100 Hz on Fedora
    let up: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
    let s = (up - start).max(0.0) as u64;
    Some(if s < 60 { format!("{s} s") } else if s < 3600 { format!("{} min", s / 60) } else { format!("{} h", s / 3600) })
}

/// The job a terminal is running, if any: the foreground process of its shell's tty,
/// or the terminal's own command when it wasn't started with a shell.
pub fn terminal_job(term_pid: i32) -> Option<String> {
    for child in children(term_pid) {
        let Some((comm, f)) = stat(child) else { continue };
        if !SHELLS.contains(&comm.as_str()) {
            return Some(cmdline(child)).filter(|c| !c.is_empty()).map(|c| with_age(c, child));
        }
        let (pgrp, tpgid) = (*f.get(1)?, *f.get(4)?);
        if tpgid > 0 && tpgid != pgrp {
            let c = cmdline(tpgid as i32);
            let c = if c.is_empty() { stat(tpgid as i32).map(|s| s.0).unwrap_or_default() } else { c };
            return Some(with_age(c, tpgid as i32));
        }
    }
    None
}

fn with_age(c: String, pid: i32) -> String {
    match age(pid) {
        Some(a) => format!("running  {c}  ({a})"),
        None => format!("running  {c}"),
    }
}

/// Shutdown locks that block (not the "delay" ones every system holds).
pub async fn shutdown_locks() -> Vec<Item> {
    let Some(out) = crate::run(
        "busctl",
        &["--json=short", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "ListInhibitors"],
    )
    .await
    else {
        return vec![];
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&out) else { return vec![] };
    let rows = v.get("data").and_then(|d| d.get(0)).and_then(|d| d.as_array()).cloned().unwrap_or_default();
    rows.iter()
        .filter_map(|r| {
            let a = r.as_array()?;
            let (what, who, why, mode) = (a.first()?.as_str()?, a.get(1)?.as_str()?, a.get(2)?.as_str()?, a.get(3)?.as_str()?);
            (what.split(':').any(|w| w == "shutdown") && mode == "block").then(|| Item {
                id: 0,
                pid: a.get(5).and_then(|p| p.as_i64()).map(|p| p as i32),
                app: who.to_string(),
                detail: why.to_string(),
                kind: Kind::Lock,
            })
        })
        .collect()
}

/// Everything open now: one item per window, plus shutdown locks.
pub async fn scan() -> Vec<Item> {
    let mut out = vec![];
    if let Ok(mut c) = swayipc_async::Connection::new().await {
        if let Ok(tree) = c.get_tree().await {
            let mut wins = vec![];
            crate::sway::leaves(&tree, &mut wins, false);
            for (n, _) in wins {
                let title = n.name.clone().unwrap_or_default();
                let app_id = n.app_id.clone().or_else(|| n.window_properties.as_ref().and_then(|p| p.class.clone())).unwrap_or_default();
                let mut item = Item { id: n.id, pid: n.pid, app: crate::sway::label(&n), detail: title.clone(), kind: Kind::Other };
                if TERMINALS.contains(&app_id.as_str()) {
                    if let Some(job) = n.pid.and_then(terminal_job) {
                        item.kind = Kind::Busy;
                        item.detail = job;
                    }
                } else if unsaved_title(&title) {
                    item.kind = Kind::Unsaved;
                }
                out.push(item);
            }
        }
    }
    out.extend(shutdown_locks().await);
    out
}

/// Ask a window to close, as its × would (apps with unsaved work show their own dialog).
pub async fn close(id: i64) -> bool {
    crate::sway::command(format!("[con_id={id}] kill")).await
}

/// Bring a window forward (switching workspace).
pub async fn show(id: i64) -> bool {
    crate::sway::command(format!("[con_id={id}] focus")).await
}

/// An app that stopped answering.
pub fn force_quit(pid: i32) {
    if pid > 1 {
        crate::spawn("kill", &["-KILL", &pid.to_string()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modified_marks_in_titles() {
        for t in ["● main.rs - olaf - Visual Studio Code", "*notes.txt - Text Editor", "notes.txt *", "photo.xcf (modified) - GIMP", "main.rs [+] - VIM", "Untitled — Modified"] {
            assert!(unsaved_title(t), "{t}");
        }
        for t in ["main.rs - olaf - Visual Studio Code", "Mozilla Firefox", "olaf@fedora: ~", "2 * 3 = 6 - Calculator"] {
            assert!(!unsaved_title(t), "{t}");
        }
    }

    #[test]
    fn own_shell_is_not_a_job() {
        // this test's own process has no terminal job of its own children
        assert_eq!(terminal_job(std::process::id() as i32), None);
    }
}
