//! Clipboard history (plan/proposals/clipboard.md).
//!
//! `wl-paste --watch olafbar --clip-store` (started by `olafclipwatch` from the sway
//! config) runs `store()` once per new copy. Entries live in
//! `$XDG_RUNTIME_DIR/olaf/clipboard/`: memory only, so the history is gone after a
//! reboot, and only this user can read it. Each entry is two files:
//! `<id>.<ext>` (the data, as copied) and `<id>.meta` (`key=value` lines).
//! The id is the copy time in nanoseconds, zero-padded, so names sort oldest first.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Unpinned entries kept; older ones are removed when a new copy comes in.
pub const KEEP: usize = 200;
/// Bigger copies (pictures, mostly) are not kept.
pub const MAX_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Image,
    Files,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    /// mime type it was copied as (and is put back as)
    pub mime: String,
    /// the window that had focus when it was copied ("Firefox"), may be empty
    pub app: String,
    pub pinned: bool,
    pub at: SystemTime,
    pub data: PathBuf,
    pub bytes: u64,
    /// text: all of it (first 64 KiB); files: the paths, one per line; image: empty
    pub text: String,
    /// pictures: width, height
    pub dims: Option<(u32, u32)>,
}

impl Entry {
    /// One line for the list: the first line of text, "Picture 1920 × 1200", "3 files: a, b, …".
    pub fn title(&self) -> String {
        match self.kind {
            Kind::Text => {
                let line = self.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
                clip_chars(line, 90)
            }
            Kind::Image => match self.dims {
                Some((w, h)) => format!("Picture {w} × {h}"),
                None => "Picture".into(),
            },
            Kind::Files => {
                let names: Vec<&str> = self.text.lines().map(|l| l.rsplit('/').next().unwrap_or(l)).collect();
                let n = names.len();
                let shown = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                let more = if n > 3 { ", …" } else { "" };
                if n == 1 { shown } else { format!("{n} files: {shown}{more}") }
            }
        }
    }

    /// What the search looks through: text, file names, the app, the type.
    pub fn matches(&self, q: &str) -> bool {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let kind = match self.kind {
            Kind::Text => "text",
            Kind::Image => "picture image",
            Kind::Files => "files",
        };
        [self.text.as_str(), self.app.as_str(), self.mime.as_str(), kind].iter().any(|s| s.to_lowercase().contains(&q))
    }
}

fn clip_chars(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

/// `$XDG_RUNTIME_DIR/olaf/clipboard` (never a disk folder: no runtime dir, no history).
pub fn dir() -> Option<PathBuf> {
    let rt = std::env::var_os("XDG_RUNTIME_DIR").filter(|s| !s.is_empty())?;
    Some(PathBuf::from(rt).join("olaf").join("clipboard"))
}

fn ext_for(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "text/uri-list" => "uris",
        _ => "txt",
    }
}

/// The type to keep out of what the source offers: a picture, then files, then plain text.
pub fn pick_type(offered: &[&str]) -> Option<&'static str> {
    const ORDER: [(&str, &str); 7] = [
        ("image/png", "image/png"),
        ("image/jpeg", "image/jpeg"),
        ("text/uri-list", "text/uri-list"),
        ("text/plain;charset=utf-8", "text/plain;charset=utf-8"),
        ("UTF8_STRING", "UTF8_STRING"),
        ("text/plain", "text/plain"),
        ("STRING", "STRING"),
    ];
    ORDER.iter().find(|(want, _)| offered.contains(want)).map(|(_, t)| *t)
}

/// Password managers (KeePassXC, Bitwarden, browsers) mark secrets with this type.
pub fn is_secret(offered: &[&str]) -> bool {
    offered.iter().any(|t| *t == "x-kde-passwordManagerHint")
}

/// FNV-1a: tells a re-copy of an old entry from a new one.
fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf29ce484222325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x100000001b3))
}

/// Width and height from a PNG or JPEG header.
pub fn image_dims(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() >= 24 && b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
        return Some((w, h));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            // SOF0..SOF15 except DHT (C4), JPG (C8), DAC (CC)
            if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                return Some((w, h));
            }
            i += 2 + len;
        }
    }
    None
}

fn meta_path(data: &Path) -> PathBuf {
    data.with_extension("meta")
}

fn read_meta(p: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect()
}

fn write_meta(p: &Path, kv: &[(String, String)]) -> std::io::Result<()> {
    let s: String = kv.iter().map(|(k, v)| format!("{k}={}\n", v.replace('\n', " "))).collect();
    let tmp = p.with_extension("meta.tmp");
    std::fs::write(&tmp, s)?;
    std::fs::rename(tmp, p)
}

fn get<'a>(kv: &'a [(String, String)], k: &str) -> Option<&'a str> {
    kv.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

fn set(kv: &mut Vec<(String, String)>, k: &str, v: String) {
    match kv.iter_mut().find(|(a, _)| a == k) {
        Some(e) => e.1 = v,
        None => kv.push((k.to_string(), v)),
    }
}

fn new_id() -> String {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("{n:020}")
}

fn at_of(id: &str) -> SystemTime {
    id.parse::<u128>().ok().map(|n| UNIX_EPOCH + Duration::from_nanos(n as u64)).unwrap_or(UNIX_EPOCH)
}

/// Every entry in `d`: pinned first, then newest first.
pub fn list_in(d: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(d) else { return vec![] };
    let mut v = vec![];
    for e in rd.flatten() {
        let path = e.path();
        let Some(ext) = path.extension().and_then(|x| x.to_str()) else { continue };
        if !matches!(ext, "txt" | "png" | "jpg" | "uris") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|x| x.to_str()).map(str::to_string) else { continue };
        let kv = read_meta(&meta_path(&path));
        let mime = get(&kv, "mime").unwrap_or("text/plain").to_string();
        let kind = match ext {
            "png" | "jpg" => Kind::Image,
            "uris" => Kind::Files,
            _ => Kind::Text,
        };
        let bytes = e.metadata().map(|m| m.len()).unwrap_or(0);
        let (text, dims) = match kind {
            Kind::Image => (String::new(), get(&kv, "dims").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))),
            Kind::Text => (read_head(&path, 64 * 1024), None),
            Kind::Files => (uris_to_paths(&read_head(&path, 64 * 1024)), None),
        };
        v.push(Entry {
            at: at_of(&id),
            id,
            kind,
            mime,
            app: get(&kv, "app").unwrap_or("").to_string(),
            pinned: get(&kv, "pinned") == Some("1"),
            data: path,
            bytes,
            text,
            dims,
        });
    }
    v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.id.cmp(&a.id)));
    v
}

/// Data file, pinned, meta of every entry, newest first: only the small .meta files are read.
fn index_in(d: &Path) -> Vec<(PathBuf, bool, Vec<(String, String)>)> {
    let Ok(rd) = std::fs::read_dir(d) else { return vec![] };
    let mut v: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| matches!(p.extension().and_then(|x| x.to_str()), Some("txt" | "png" | "jpg" | "uris")))
        .map(|p| {
            let kv = read_meta(&meta_path(&p));
            (p, get(&kv, "pinned") == Some("1"), kv)
        })
        .collect();
    v.sort_by(|a, b| b.0.file_name().cmp(&a.0.file_name()));
    v
}

pub fn list() -> Vec<Entry> {
    dir().map(|d| list_in(&d)).unwrap_or_default()
}

fn read_head(p: &Path, n: usize) -> String {
    let mut buf = vec![];
    if let Ok(f) = std::fs::File::open(p) {
        let _ = f.take(n as u64).read_to_end(&mut buf);
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// `file:///home/a/b%20c.txt` lines -> `/home/a/b c.txt` lines (comments dropped).
fn uris_to_paths(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| percent_decode(l.strip_prefix("file://").unwrap_or(l)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(x) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Save one copy into `d`. A copy identical to an entry already there moves that entry
/// to the top (keeping its pin) instead of adding a second one. Returns the entry's id.
pub fn save_in(d: &Path, mime: &str, data: &[u8], app: &str) -> std::io::Result<Option<String>> {
    if data.is_empty() || data.len() > MAX_BYTES {
        return Ok(None);
    }
    let is_text = !mime.starts_with("image/");
    if is_text && String::from_utf8_lossy(data).trim().is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(d)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
    }
    let h = format!("{:016x}", hash(data));
    let id = new_id();
    let ext = ext_for(mime);
    // copied again: move the old entry up
    for (data, _, kv) in index_in(d) {
        if get(&kv, "hash") == Some(h.as_str()) && get(&kv, "mime") == Some(mime) {
            let to = d.join(format!("{id}.{ext}"));
            std::fs::rename(&data, &to)?;
            std::fs::rename(meta_path(&data), meta_path(&to))?;
            return Ok(Some(id));
        }
    }
    let to = d.join(format!("{id}.{ext}"));
    let tmp = d.join(format!(".{id}.tmp"));
    std::fs::write(&tmp, data)?;
    let mut kv = vec![("mime".to_string(), mime.to_string()), ("app".to_string(), app.to_string()), ("hash".to_string(), h)];
    if let Some((w, hh)) = (!is_text).then(|| image_dims(data)).flatten() {
        kv.push(("dims".into(), format!("{w}x{hh}")));
    }
    write_meta(&meta_path(&to), &kv)?;
    std::fs::rename(tmp, &to)?;
    prune_in(d);
    Ok(Some(id))
}

/// Keep the newest `KEEP` unpinned entries.
fn prune_in(d: &Path) {
    for (data, _, _) in index_in(d).into_iter().filter(|(_, pinned, _)| !pinned).skip(KEEP) {
        remove_files(&data);
    }
}

fn remove_files(data: &Path) {
    let _ = std::fs::remove_file(data);
    let _ = std::fs::remove_file(meta_path(data));
}

fn find(id: &str) -> Option<Entry> {
    list().into_iter().find(|e| e.id == id)
}

pub fn remove(id: &str) {
    if let Some(e) = find(id) {
        remove_files(&e.data);
    }
}

pub fn set_pinned(id: &str, on: bool) {
    if let Some(e) = find(id) {
        let mp = meta_path(&e.data);
        let mut kv = read_meta(&mp);
        set(&mut kv, "pinned", if on { "1" } else { "0" }.into());
        let _ = write_meta(&mp, &kv);
    }
}

/// Forget everything (Settings' button, `olafctl clipboard clear`).
pub fn clear() {
    if let Some(d) = dir() {
        for (data, _, _) in index_in(&d) {
            remove_files(&data);
        }
    }
}

/// Put an entry back on the clipboard. wl-copy keeps serving it in the background;
/// the watcher then sees the copy and moves the entry to the top.
pub async fn copy(id: String) -> bool {
    let Some(e) = find(&id) else { return false };
    let Ok(f) = std::fs::File::open(&e.data) else { return false };
    let child = tokio::process::Command::new("wl-copy")
        .args(["--type", &e.mime])
        .stdin(std::process::Stdio::from(f))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    matches!(tokio::time::timeout(Duration::from_secs(5), child).await, Ok(Ok(s)) if s.success())
}

/// The name of the focused window's app, from sway's tree ("" when unknown).
fn focused_app() -> String {
    let Ok(out) = std::process::Command::new("swaymsg").args(["-t", "get_tree", "-r"]).stderr(std::process::Stdio::null()).output() else { return String::new() };
    let Ok(tree) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else { return String::new() };
    fn walk(n: &serde_json::Value) -> Option<String> {
        if n["focused"].as_bool() == Some(true) && matches!(n["type"].as_str(), Some("con" | "floating_con")) {
            let id = n["app_id"].as_str().or_else(|| n["window_properties"]["class"].as_str()).unwrap_or("");
            return Some(crate::sway::app_name(id));
        }
        for k in ["nodes", "floating_nodes"] {
            for c in n[k].as_array().into_iter().flatten() {
                if let Some(s) = walk(c) {
                    return Some(s);
                }
            }
        }
        None
    }
    walk(&tree).unwrap_or_default()
}

fn wl_paste(args: &[&str]) -> Option<Vec<u8>> {
    let out = std::process::Command::new("wl-paste").args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// One run per copy, from `wl-paste --watch olafbar --clip-store`. Never keeps secrets
/// (CLIPBOARD_STATE=sensitive or the password-manager hint) or copies made while locked.
pub fn store() {
    // wl-paste hands us the content on stdin: take it so it never blocks
    let mut sink = vec![];
    let _ = std::io::stdin().take(MAX_BYTES as u64 + 1).read_to_end(&mut sink);
    if matches!(std::env::var("CLIPBOARD_STATE").as_deref(), Ok("sensitive" | "nil" | "clear")) {
        return;
    }
    let locked = std::process::Command::new("/usr/bin/pgrep").args(["-x", "swaylock"]).stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    if locked {
        return;
    }
    let Some(types) = wl_paste(&["--list-types"]) else { return };
    let types = String::from_utf8_lossy(&types).into_owned();
    let offered: Vec<&str> = types.lines().map(str::trim).collect();
    if is_secret(&offered) {
        return;
    }
    let Some(mime) = pick_type(&offered) else { return };
    let Some(data) = wl_paste(&["--no-newline", "--type", mime]) else { return };
    let Some(d) = dir() else { return };
    // text types are all kept as UTF-8 text
    let keep = if mime.starts_with("image/") || mime == "text/uri-list" { mime } else { "text/plain;charset=utf-8" };
    let _ = save_in(&d, keep, &data, &focused_app());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("olafclip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn keeps_dedupes_pins_and_prunes() {
        let d = tmp("a");
        save_in(&d, "text/plain;charset=utf-8", b"hello\nworld", "Editor").unwrap();
        save_in(&d, "text/plain;charset=utf-8", b"second", "Terminal").unwrap();
        // blank and empty copies are skipped
        assert!(save_in(&d, "text/plain;charset=utf-8", b"  \n", "x").unwrap().is_none());
        let v = list_in(&d);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].title(), "second");
        assert_eq!(v[1].title(), "hello");
        assert_eq!(v[1].app, "Editor");
        // copying "hello" again moves it up, no second entry
        save_in(&d, "text/plain;charset=utf-8", b"hello\nworld", "Other").unwrap();
        let v = list_in(&d);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].title(), "hello");
        assert_eq!(v[0].app, "Editor");
        // a picture, with its size from the header
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(1920u32.to_be_bytes());
        png.extend(1200u32.to_be_bytes());
        save_in(&d, "image/png", &png, "Screenshot").unwrap();
        let v = list_in(&d);
        assert_eq!(v[0].kind, Kind::Image);
        assert_eq!(v[0].title(), "Picture 1920 × 1200");
        assert!(v[0].matches("picture") && v[0].matches("screenshot"));
        assert!(!v[0].matches("hello"));
        // files
        save_in(&d, "text/uri-list", b"file:///home/a/My%20notes.txt\r\nfile:///home/a/plan.md\r\n", "Files").unwrap();
        let v = list_in(&d);
        assert_eq!(v[0].title(), "2 files: My notes.txt, plan.md");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn prune_keeps_pinned() {
        let d = tmp("b");
        save_in(&d, "text/plain;charset=utf-8", b"pin me", "").unwrap();
        let id = list_in(&d)[0].id.clone();
        let mp = meta_path(&list_in(&d)[0].data);
        let mut kv = read_meta(&mp);
        set(&mut kv, "pinned", "1".into());
        write_meta(&mp, &kv).unwrap();
        for i in 0..(KEEP + 5) {
            save_in(&d, "text/plain;charset=utf-8", format!("entry {i}").as_bytes(), "").unwrap();
        }
        let v = list_in(&d);
        assert_eq!(v.len(), KEEP + 1);
        assert_eq!(v[0].id, id);
        assert!(v[0].pinned);
        assert_eq!(v[1].title(), format!("entry {}", KEEP + 4));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn picks_types_and_spots_secrets() {
        assert_eq!(pick_type(&["text/html", "image/png", "text/plain"]), Some("image/png"));
        assert_eq!(pick_type(&["UTF8_STRING", "text/plain;charset=utf-8"]), Some("text/plain;charset=utf-8"));
        assert_eq!(pick_type(&["application/x-thing"]), None);
        assert!(is_secret(&["text/plain", "x-kde-passwordManagerHint"]));
        assert_eq!(image_dims(&[0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 100, 0, 200, 3, 0, 0, 0]), Some((200, 100)));
    }
}
