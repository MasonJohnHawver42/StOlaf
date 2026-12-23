//! Bluetooth through BlueZ's bluetoothctl.

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub mac: String,
    pub name: String,
    pub icon: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub adapter: bool,
    pub powered: bool,
    pub devices: Vec<Device>,
}

async fn info(mac: &str, name: &str, paired: bool) -> Device {
    let s = crate::run("bluetoothctl", &["info", mac]).await.unwrap_or_default();
    let val = |k: &str| s.lines().find_map(|l| l.trim().strip_prefix(k).map(|v| v.trim().to_string()));
    Device {
        mac: mac.into(),
        name: name.into(),
        icon: val("Icon:").unwrap_or_default(),
        paired: val("Paired:").map(|v| v == "yes").unwrap_or(paired),
        connected: val("Connected:").map(|v| v == "yes").unwrap_or(false),
        // "Battery Percentage: 0x50 (80)"
        battery: val("Battery Percentage:").and_then(|v| v.split('(').nth(1).and_then(|x| x.trim_end_matches(')').parse().ok())),
    }
}

fn list(s: &str) -> Vec<(String, String)> {
    s.lines().filter_map(|l| {
        let mut it = l.splitn(3, ' ');
        (it.next()? == "Device").then_some(())?;
        Some((it.next()?.to_string(), it.next().unwrap_or("").to_string()))
    }).collect()
}

/// Any Bluetooth controller at all? Checked first, so machines without one
/// (like the VM) never start bluetoothctl.
pub fn has_adapter() -> bool {
    std::fs::read_dir("/sys/class/bluetooth").map(|mut d| d.next().is_some()).unwrap_or(false)
}

pub async fn read(include_nearby: bool) -> State {
    if !has_adapter() { return State::default(); }
    let Some(show) = crate::run("bluetoothctl", &["show"]).await else { return State::default() };
    if show.trim().is_empty() || show.contains("No default controller") { return State::default(); }
    let powered = show.lines().any(|l| l.trim() == "Powered: yes");
    let mut devices = vec![];
    if powered {
        let paired = crate::run("bluetoothctl", &["devices", "Paired"]).await.map(|s| list(&s)).unwrap_or_default();
        for (mac, name) in &paired { devices.push(info(mac, name, true).await); }
        if include_nearby {
            let all = crate::run("bluetoothctl", &["devices"]).await.map(|s| list(&s)).unwrap_or_default();
            for (mac, name) in all.iter().filter(|(m, _)| !paired.iter().any(|(p, _)| p == m)) {
                if name.replace('-', ":") != *mac { devices.push(info(mac, name, false).await); }
            }
        }
    }
    State { adapter: true, powered, devices }
}

pub async fn set_power(on: bool) -> bool {
    crate::act("bluetoothctl", &["power", if on { "on" } else { "off" }]).await
}

pub async fn scan(secs: u32) -> bool {
    crate::act_for("bluetoothctl", &["--timeout", &secs.to_string(), "scan", "on"], secs as u64 + 5).await
}

pub async fn connect(mac: String, paired: bool) -> bool {
    if !paired {
        crate::act("bluetoothctl", &["pair", &mac]).await;
        crate::act("bluetoothctl", &["trust", &mac]).await;
    }
    crate::act("bluetoothctl", &["connect", &mac]).await
}

pub async fn disconnect(mac: String) -> bool {
    crate::act("bluetoothctl", &["disconnect", &mac]).await
}

pub async fn forget(mac: String) -> bool {
    crate::act("bluetoothctl", &["remove", &mac]).await
}

pub fn icon_for(d: &Device) -> &'static str {
    let i = d.icon.as_str();
    if i.contains("headset") || i.contains("headphone") { "headphones" }
    else if i.contains("mouse") { "mouse" }
    else if i.contains("keyboard") { "keyboard" }
    else if i.contains("audio") || i.contains("speaker") { "speaker" }
    else { "bt" }
}
