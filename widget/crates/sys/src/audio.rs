//! Audio through PipeWire's wpctl.

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: u32,
    pub name: String,
    pub default: bool,
    /// something is plugged in (false: an HDMI/DisplayPort output with no screen, an
    /// unplugged headphone jack). Shown greyed out, not hidden.
    pub available: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub volume: u8,
    pub muted: bool,
    pub sinks: Vec<Device>,
    pub sources: Vec<Device>,
    pub mic_volume: u8,
}

fn parse_volume(s: &str) -> (u8, bool) {
    // "Volume: 0.40" or "Volume: 0.40 [MUTED]"
    let v = s.split_whitespace().nth(1).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
    ((v * 100.0).round().clamp(0.0, 150.0) as u8, s.contains("MUTED"))
}

fn parse_status(s: &str) -> (Vec<Device>, Vec<Device>) {
    let (mut sinks, mut sources) = (vec![], vec![]);
    let mut in_audio = false;
    let mut section = "";
    for line in s.lines() {
        if !line.starts_with(' ') && !line.starts_with('│') && !line.starts_with('├') && !line.starts_with('└') {
            in_audio = line.trim() == "Audio";
            continue;
        }
        if !in_audio {
            continue;
        }
        let t = line.trim_start_matches(|c: char| c == ' ' || c == '│' || c == '├' || c == '└' || c == '─');
        if t.ends_with(':') {
            section = if t.starts_with("Sinks") { "sinks" } else if t.starts_with("Sources") { "sources" } else { "" };
            continue;
        }
        if section.is_empty() {
            continue;
        }
        let default = t.starts_with('*');
        let t = t.trim_start_matches('*').trim();
        let Some((id, rest)) = t.split_once('.') else { continue };
        let Ok(id) = id.trim().parse::<u32>() else { continue };
        let name = rest.split(" [").next().unwrap_or(rest).trim().to_string();
        let d = Device { id, name, default, available: true };
        if section == "sinks" { sinks.push(d) } else { sources.push(d) }
    }
    (sinks, sources)
}

pub async fn read() -> State {
    let (volume, muted) = crate::run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).await.map(|s| parse_volume(&s)).unwrap_or((0, true));
    let mic_volume = crate::run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"]).await.map(|s| parse_volume(&s).0).unwrap_or(0);
    let (mut sinks, mut sources) = crate::run("wpctl", &["status", "--nick"]).await.or(crate::run("wpctl", &["status"]).await).map(|s| parse_status(&s)).unwrap_or_default();
    for (kind, list) in [("sinks", &mut sinks), ("sources", &mut sources)] {
        if let Some(js) = crate::run("pactl", &["-f", "json", "list", kind]).await {
            let gone = unplugged(&js);
            for d in list.iter_mut() {
                d.available = !gone.contains(&d.name);
            }
        }
    }
    State { volume, muted, sinks, sources, mic_volume }
}

/// Names (node nick and description, as wpctl may show either) of devices whose active
/// port says nothing is plugged in.
fn unplugged(js: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(js) else { return vec![] };
    let mut out = vec![];
    for d in v.as_array().into_iter().flatten() {
        let active = d.get("active_port").and_then(|a| a.as_str()).unwrap_or("");
        let port = d.get("ports").and_then(|p| p.as_array()).and_then(|ps| ps.iter().find(|p| p.get("name").and_then(|n| n.as_str()) == Some(active)));
        let off = port.and_then(|p| p.get("availability")).and_then(|a| a.as_str()) == Some("not available");
        if off {
            for k in [d.get("properties").and_then(|p| p.get("node.nick")), d.get("description")].into_iter().flatten() {
                if let Some(n) = k.as_str() {
                    out.push(n.to_string());
                }
            }
        }
    }
    out
}

pub async fn set_volume(pct: u8) -> bool {
    let v = format!("{:.2}", pct.min(100) as f32 / 100.0);
    crate::act("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]).await;
    crate::act("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &v]).await
}

pub async fn set_mic_volume(pct: u8) -> bool {
    let v = format!("{:.2}", pct.min(100) as f32 / 100.0);
    crate::act("wpctl", &["set-volume", "@DEFAULT_AUDIO_SOURCE@", &v]).await
}

pub async fn toggle_mute() -> bool {
    crate::act("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]).await
}

pub async fn set_default(id: u32) -> bool {
    crate::act("wpctl", &["set-default", &id.to_string()]).await
}

pub fn icon_for(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("head") || n.contains("buds") || n.contains("wh-") { "headphones" }
    else if n.contains("hdmi") || n.contains("displayport") || n.contains("monitor") { "monitor" }
    else { "speaker" }
}

#[cfg(test)]
mod tests {
    #[test]
    fn status() {
        let s = "PipeWire 'pipewire-0' [1.4.0]\nAudio\n ├─ Devices:\n │      42. Built-in Audio [alsa]\n │\n ├─ Sinks:\n │  *   46. Built-in Audio Analog Stereo        [vol: 0.40]\n │      50. HDMI Out [vol: 1.00]\n │\n ├─ Sources:\n │  *   47. Built-in Mic [vol: 1.00]\n └─ Streams:\nVideo\n ├─ Sinks:\n │  *   90. cam\n";
        let (si, so) = super::parse_status(s);
        assert_eq!(si.len(), 2);
        assert!(si[0].default && si[0].id == 46 && si[0].name == "Built-in Audio Analog Stereo");
        assert_eq!(so.len(), 1);
        assert_eq!(super::parse_volume("Volume: 0.40 [MUTED]"), (40, true));
        let js = r#"[{"description":"HDMI Out","active_port":"hdmi-output-0","ports":[{"name":"hdmi-output-0","availability":"not available"}],"properties":{"node.nick":"HDMI 1"}},
                     {"description":"Speakers","active_port":"analog-output","ports":[{"name":"analog-output","availability":"availability unknown"}],"properties":{}}]"#;
        assert_eq!(super::unplugged(js), vec!["HDMI 1".to_string(), "HDMI Out".to_string()]);
    }
}
