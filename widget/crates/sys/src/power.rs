//! Battery (sysfs), power profile (power-profiles D-Bus API via busctl), brightness, session.

use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Battery {
    pub present: bool,
    pub pct: u8,
    pub charging: bool,
    pub full: bool,
    /// minutes to empty (discharging) or to full (charging)
    pub minutes: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub battery: Battery,
    pub profile: Option<String>,
    pub brightness: Option<u8>,
}

fn rd(p: &Path, f: &str) -> Option<String> {
    std::fs::read_to_string(p.join(f)).ok().map(|s| s.trim().to_string())
}
fn num(p: &Path, f: &str) -> Option<f64> {
    rd(p, f)?.parse().ok()
}

pub fn battery() -> Battery {
    let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") else { return Battery::default() };
    for e in dir.flatten() {
        let p = e.path();
        if rd(&p, "type").as_deref() != Some("Battery") || rd(&p, "scope").as_deref() == Some("Device") {
            continue;
        }
        let status = rd(&p, "status").unwrap_or_default();
        let pct = num(&p, "capacity").unwrap_or(0.0) as u8;
        let charging = status == "Charging";
        let (now, full, rate) = match (num(&p, "energy_now"), num(&p, "energy_full"), num(&p, "power_now")) {
            (Some(n), Some(f), Some(r)) => (n, f, r),
            _ => (num(&p, "charge_now").unwrap_or(0.0), num(&p, "charge_full").unwrap_or(0.0), num(&p, "current_now").unwrap_or(0.0)),
        };
        let minutes = (rate > 0.0).then(|| (if charging { (full - now) / rate } else { now / rate } * 60.0) as u32);
        return Battery { present: true, pct, charging, full: status == "Full", minutes };
    }
    Battery::default()
}

const PPD: [&str; 3] = ["net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles"];

pub async fn profile() -> Option<String> {
    // -> s "balanced"
    let s = crate::run("busctl", &["get-property", PPD[0], PPD[1], PPD[2], "ActiveProfile"]).await?;
    s.split('"').nth(1).map(String::from)
}

pub async fn set_profile(p: String) -> bool {
    crate::act("busctl", &["set-property", PPD[0], PPD[1], PPD[2], "ActiveProfile", "s", &p]).await
}

pub async fn brightness() -> Option<u8> {
    // intel_backlight,backlight,12000,50%,24000
    let s = crate::run("brightnessctl", &["-m", "-c", "backlight", "info"]).await?;
    s.lines().next()?.split(',').nth(3)?.trim_end_matches('%').parse().ok()
}

pub async fn set_brightness(pct: u8) -> bool {
    crate::act("brightnessctl", &["-q", "-c", "backlight", "set", &format!("{}%", pct.clamp(1, 100))]).await
}

pub async fn read() -> State {
    State { battery: battery(), profile: profile().await, brightness: brightness().await }
}

pub fn lock() {
    // absolute: a swaylock earlier on PATH (~/.local/bin) must never stand in for the real one
    crate::spawn("/usr/bin/swaylock", &["-f", "-c", "1e1e2e"]);
}
pub async fn logout() -> bool {
    crate::sway::command("exit".into()).await
}
pub fn reboot() {
    crate::spawn("systemctl", &["reboot"]);
}
pub fn poweroff() {
    crate::spawn("systemctl", &["poweroff"]);
}
pub fn suspend() {
    crate::spawn("systemctl", &["suspend"]);
}

pub fn fmt_minutes(m: u32) -> String {
    if m >= 60 { format!("{} h {} min", m / 60, m % 60) } else { format!("{m} min") }
}
