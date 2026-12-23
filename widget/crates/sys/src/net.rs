//! Networking through NetworkManager's nmcli.

#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    pub ssid: String,
    pub signal: u8,
    pub secure: bool,
    pub active: bool,
    pub known: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub wifi_enabled: bool,
    pub has_wifi: bool,
    pub wifi: Option<String>,
    pub wired: bool,
    pub signal: u8,
    pub networks: Vec<Network>,
    /// `networks` was read (a full read), so an empty list means "none in range"
    pub listed: bool,
}

/// split nmcli -t output on unescaped ':'
fn fields(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut esc) = (vec![], String::new(), false);
    for c in line.chars() {
        if esc { cur.push(c); esc = false; }
        else if c == '\\' { esc = true; }
        else if c == ':' { out.push(std::mem::take(&mut cur)); }
        else { cur.push(c); }
    }
    out.push(cur);
    out
}

/// Cheap: radio + device states (bar icon).
pub async fn read() -> State {
    let mut st = State::default();
    st.wifi_enabled = crate::run("nmcli", &["-t", "-f", "WIFI", "radio"]).await.map(|s| s.trim() == "enabled").unwrap_or(false);
    if let Some(s) = crate::run("nmcli", &["-t", "-f", "TYPE,STATE,CONNECTION", "device"]).await {
        for l in s.lines() {
            let f = fields(l);
            if f.len() < 3 { continue; }
            match (f[0].as_str(), f[1].as_str()) {
                ("wifi", state) => { st.has_wifi = true; if state == "connected" { st.wifi = Some(f[2].clone()); } }
                ("ethernet", "connected") => st.wired = true,
                _ => {}
            }
        }
    }
    if st.wifi.is_some() {
        if let Some(s) = crate::run("nmcli", &["-t", "-f", "IN-USE,SIGNAL", "device", "wifi", "list", "--rescan", "no"]).await {
            st.signal = s.lines().map(fields).find(|f| f.first().map(|x| x == "*").unwrap_or(false))
                .and_then(|f| f.get(1).and_then(|x| x.parse().ok())).unwrap_or(0);
        }
    }
    st
}

/// Full: also the list of visible networks (drop-down, settings).
/// `rescan`: wait for a fresh scan (a few seconds); else NetworkManager may scan if its list is old.
pub async fn read_full(rescan: bool) -> State {
    list(if rescan { "yes" } else { "auto" }).await
}

/// Instant: the list NetworkManager already has from its background scans, never
/// waiting for a new one. Shown at once while a fresh scan runs.
pub async fn read_cached() -> State {
    list("no").await
}

async fn list(r: &str) -> State {
    let mut st = read().await;
    if !st.wifi_enabled { return st; }
    st.listed = true;
    let known: Vec<String> = crate::run("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show"]).await
        .map(|s| s.lines().map(fields).filter(|f| f.get(1).map(|t| t.contains("wireless")).unwrap_or(false)).map(|f| f[0].clone()).collect())
        .unwrap_or_default();
    if let Some(s) = crate::run("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", r]).await {
        let mut nets: Vec<Network> = vec![];
        for f in s.lines().map(fields) {
            if f.len() < 4 || f[1].is_empty() { continue; }
            let n = Network { active: f[0] == "*", ssid: f[1].clone(), signal: f[2].parse().unwrap_or(0), secure: !f[3].is_empty() && f[3] != "--", known: known.contains(&f[1]) };
            match nets.iter_mut().find(|x| x.ssid == n.ssid) {
                Some(x) => { if n.signal > x.signal { x.signal = n.signal; } x.active |= n.active; }
                None => nets.push(n),
            }
        }
        nets.sort_by(|a, b| b.active.cmp(&a.active).then(b.known.cmp(&a.known)).then(b.signal.cmp(&a.signal)));
        st.networks = nets;
    }
    st
}

pub async fn set_wifi(on: bool) -> bool {
    crate::act("nmcli", &["radio", "wifi", if on { "on" } else { "off" }]).await
}

/// Known network: bring its profile up. New network: connect (with password if given).
pub async fn connect(ssid: String, password: Option<String>, known: bool) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    let mut c = tokio::process::Command::new("nmcli");
    c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    let password = password.filter(|p| !p.is_empty());
    if known {
        c.args(["connection", "up", "id", &ssid]).stdin(std::process::Stdio::null());
    } else if password.is_some() {
        // the password goes in on stdin (--ask), never in argv: argv is readable by every
        // local user through ps / /proc/<pid>/cmdline
        c.args(["--ask", "device", "wifi", "connect", &ssid]).stdin(std::process::Stdio::piped());
    } else {
        c.args(["device", "wifi", "connect", &ssid]).stdin(std::process::Stdio::null());
    }
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    if let (Some(p), Some(mut stdin)) = (password, child.stdin.take()) {
        let _ = stdin.write_all(format!("{p}\n").as_bytes()).await;
        // dropped here: EOF, so a wrong password fails instead of waiting for another try
    }
    let out = tokio::time::timeout(std::time::Duration::from_secs(45), child.wait_with_output()).await;
    match out {
        Ok(Ok(o)) if o.status.success() => Ok(()),
        Ok(Ok(o)) => Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| l.contains("Error")).unwrap_or("failed").replace("Error: ", "")),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("timed out".into()),
    }
}

pub fn bars(signal: u8) -> u8 {
    match signal { 0..=20 => 1, 21..=45 => 2, 46..=70 => 3, _ => 4 }
}

pub fn open_editor() {
    crate::spawn("nm-connection-editor", &[]);
}
