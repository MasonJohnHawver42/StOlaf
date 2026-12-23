//! olafctl: the olaf desktop from a terminal or a script.
//!
//! Every command does what the matching button does: panels open in olafbar,
//! themes go through olafsettings (so sway's colours follow), power actions ask
//! on the power card first. See `olafctl --help` and `man olafctl`.

use std::process::ExitCode;
use sys::clip;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
olafctl - control the olaf desktop

Usage: olafctl <command> [arguments]

Themes
  theme list              every theme (built in and your own); * marks the one in use
  theme get               the name of the theme in use
  theme set <name|file>   use a theme by name, or a .toml file (copied to your themes)
  theme path [name]       the file a theme is read from
  theme reload            restyle the bar and sway from the theme file again

Clipboard history (Super+V)
  clipboard list          entries, newest first (pinned on top)
  clipboard clear         forget every entry

Panels
  open <panel>            open a bar panel: launcher, keys, clipboard, layout,
                          workspaces, overview, themes, shot, control, wifi,
                          bluetooth, sound, battery
  settings [page]         open Settings (layouts, wifi, bluetooth, sound, power,
                          display, appearance, guide)

Layouts
  layout get              the focused workspace's layout
  layout set <id>         tile, bstack, columns, rows, monocle, grid, dwindle, ...

Session (each asks on the power card first; nothing happens at once)
  logout | reboot | poweroff

Other
  version                 versions of olafctl and the running image
  -h, --help              this help
  -V, --version           olafctl's version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    match rt.block_on(run(&a)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("olafctl: {e}");
            ExitCode::from(if e.starts_with("usage") { 2 } else { 1 })
        }
    }
}

async fn run(a: &[&str]) -> Result<(), String> {
    match a {
        [] | ["-h" | "--help" | "help", ..] => {
            print!("{HELP}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("olafctl {VERSION}");
            Ok(())
        }
        ["version"] => {
            println!("olafctl {VERSION}");
            if let Some(v) = os_release("IMAGE_VERSION").or_else(|| os_release("VERSION")) {
                println!("system  {} {v}", os_release("NAME").unwrap_or_else(|| "Linux".into()));
            }
            if let Some(img) = booted_image().await {
                println!("image   {img}");
            }
            Ok(())
        }
        ["theme", rest @ ..] => theme(rest).await,
        ["clipboard", rest @ ..] => clipboard(rest),
        ["open", panel] => {
            const PANELS: [&str; 13] = ["launcher", "keys", "clipboard", "layout", "workspaces", "overview", "themes", "shot", "control", "wifi", "bluetooth", "sound", "battery"];
            if !PANELS.contains(panel) {
                return Err(format!("usage: olafctl open <{}>", PANELS.join("|")));
            }
            poke(panel).await
        }
        ["settings"] => spawn("olafsettings", &[]),
        ["settings", page] => spawn("olafsettings", &["--page", page]),
        ["layout", "get"] => {
            let s = sys::sway::read().await.ok_or("sway is not running")?;
            println!("{}", s.layout);
            Ok(())
        }
        ["layout", "set", id] => {
            if !ui::layout::LAYOUTS.iter().any(|l| l.id == *id) {
                let ids: Vec<&str> = ui::layout::LAYOUTS.iter().map(|l| l.id).collect();
                return Err(format!("usage: olafctl layout set <{}>", ids.join("|")));
            }
            sys::sway::set_layout(id.to_string()).await.then_some(()).ok_or_else(|| "olaflayout failed".into())
        }
        [act @ ("logout" | "reboot" | "poweroff")] => poke(act).await,
        _ => Err(format!("usage: unknown command '{}' (olafctl --help lists them)", a.join(" "))),
    }
}

async fn theme(a: &[&str]) -> Result<(), String> {
    use ui::assets;
    match a {
        ["list"] => {
            let now = assets::selected_theme_name();
            let mut seen = vec![];
            for f in assets::appearance_files() {
                let Some(name) = f.file_stem().and_then(|s| s.to_str()).map(str::to_string) else { continue };
                if seen.contains(&name) {
                    continue;
                }
                let mark = if name == now { "*" } else { " " };
                let whose = if assets::is_shipped(&f) { "built in" } else { "yours" };
                println!("{mark} {name:<20} {whose}");
                seen.push(name);
            }
            Ok(())
        }
        ["get"] => {
            println!("{}", assets::selected_theme_name());
            Ok(())
        }
        ["path"] => path_of(&assets::selected_theme_name()),
        ["path", name] => path_of(name),
        ["set", what] => {
            let file = if what.ends_with(".toml") || what.contains('/') {
                let p = std::path::PathBuf::from(what);
                if !p.is_file() {
                    return Err(format!("no such file: {what}"));
                }
                p
            } else {
                assets::theme_file(what).ok_or_else(|| format!("no theme called '{what}' (olafctl theme list)"))?
            };
            // absolute (olafsettings may run elsewhere), but not resolved: theme folders are compared by real path
            let file = std::path::absolute(&file).map_err(|e| e.to_string())?;
            // the same path Settings' Apply takes: remember it, write sway's colours, tell the bar
            let ok = sys::act("olafsettings", &["--apply-file", &file.to_string_lossy()]).await;
            ok.then_some(()).ok_or_else(|| "olafsettings --apply-file failed".into())
        }
        ["reload"] => {
            let ok = sys::act("olafsettings", &["--apply-theme"]).await;
            let _ = sys::sway::tick("olafbar:reload".into()).await;
            ok.then_some(()).ok_or_else(|| "olafsettings --apply-theme failed".into())
        }
        _ => Err("usage: olafctl theme <list|get|set NAME|FILE|path [NAME]|reload>".into()),
    }
}

fn path_of(name: &str) -> Result<(), String> {
    let f = ui::assets::theme_file(name).ok_or_else(|| format!("no theme called '{name}'"))?;
    println!("{}", f.display());
    Ok(())
}

fn clipboard(a: &[&str]) -> Result<(), String> {
    match a {
        ["list"] => {
            for e in clip::list() {
                let pin = if e.pinned { "📌" } else { "  " };
                let from = if e.app.is_empty() { String::new() } else { format!("  ({})", e.app) };
                println!("{pin} {}{from}", e.title());
            }
            Ok(())
        }
        ["clear"] => {
            clip::clear();
            Ok(())
        }
        _ => Err("usage: olafctl clipboard <list|clear>".into()),
    }
}

/// Ask olafbar (through a sway tick, like the key bindings do).
async fn poke(cmd: &str) -> Result<(), String> {
    if sys::sway::tick(format!("olafbar:{cmd}")).await { Ok(()) } else { Err("could not reach sway (is SWAYSOCK set?)".into()) }
}

fn spawn(cmd: &str, args: &[&str]) -> Result<(), String> {
    std::process::Command::new(cmd).args(args).spawn().map(|_| ()).map_err(|e| format!("{cmd}: {e}"))
}

fn os_release(key: &str) -> Option<String> {
    let s = std::fs::read_to_string("/etc/os-release").or_else(|_| std::fs::read_to_string("/usr/lib/os-release")).ok()?;
    s.lines().find_map(|l| l.strip_prefix(&format!("{key}=")).map(|v| v.trim_matches('"').to_string()))
}

/// The image the system booted from, e.g. docker.io/mjh0x333/olafcitrissurfer:0.0.3 (bootc systems only).
async fn booted_image() -> Option<String> {
    let out = sys::run("bootc", &["status", "--format", "json"]).await?;
    let key = "\"image\":\"";
    // tiny scan instead of a JSON dependency: status.booted.image.image.image
    let at = out.find("\"booted\"")?;
    let rest = &out[at..];
    let i = rest.find(key)? + key.len();
    rest[i..].split('"').next().map(str::to_string)
}
