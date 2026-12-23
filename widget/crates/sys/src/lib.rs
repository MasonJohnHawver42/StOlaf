//! System backends. Each module: a snapshot struct, an async `read()`, and actions.
//! Sway uses its IPC socket directly; the rest wrap the standard tools that are
//! guaranteed to be in the image (wpctl, nmcli, bluetoothctl, brightnessctl,
//! powerprofilesctl) and can be swapped for native D-Bus clients module by module.

pub mod apps;
pub mod audio;
pub mod bt;
pub mod calc;
pub mod clip;
pub mod net;
pub mod power;
pub mod session;
pub mod sway;

use std::time::Duration;

/// Run a command, return stdout on success. Reads give up (and the child is
/// killed) after 4 s: a tool that hangs (bluetoothctl without an adapter waits
/// forever) must never pile up behind the 2-4 s polls.
pub async fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let child = tokio::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(4), child).await.ok()?.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Run a command for its effect; true on success. Killed after 20 s.
pub async fn act(cmd: &str, args: &[&str]) -> bool {
    act_for(cmd, args, 20).await
}

/// `act` with its own time limit in seconds.
pub async fn act_for(cmd: &str, args: &[&str], secs: u64) -> bool {
    let child = tokio::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .status();
    matches!(tokio::time::timeout(Duration::from_secs(secs), child).await, Ok(Ok(s)) if s.success())
}

/// Fire and forget (detached), e.g. opening another app.
pub fn spawn(cmd: &str, args: &[&str]) {
    let _ = std::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// `a | b` without a shell: a's output goes straight into b. With `wait`, true when both
/// succeed (killed after 20 s); without, both are left running (swappy stays open).
pub async fn pipe(a: &str, a_args: &[&str], b: &str, b_args: &[&str], wait: bool) -> bool {
    use std::process::{Command, Stdio};
    let Ok(mut first) = Command::new(a).args(a_args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return false };
    let Some(out) = first.stdout.take() else { return false };
    let Ok(mut second) = Command::new(b).args(b_args).stdin(Stdio::from(out)).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        let _ = first.kill();
        let _ = first.wait();
        return false;
    };
    if !wait {
        // reap them in the background so they never linger as zombies
        std::thread::spawn(move || {
            let _ = first.wait();
            let _ = second.wait();
        });
        return true;
    }
    let both = tokio::task::spawn_blocking(move || {
        let a = first.wait().is_ok_and(|s| s.success());
        let b = second.wait().is_ok_and(|s| s.success());
        a && b
    });
    matches!(tokio::time::timeout(std::time::Duration::from_secs(20), both).await, Ok(Ok(true)))
}

pub fn runtime_dir() -> std::path::PathBuf {
    // never /tmp (world-writable): the user's own runtime dir, which logind creates mode 700
    std::env::var_os("XDG_RUNTIME_DIR").map(Into::into).unwrap_or_else(|| {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0);
        format!("/run/user/{uid}").into()
    })
}

/// $HOME (or / when it's unset).
pub fn home_dir() -> std::path::PathBuf {
    std::env::var_os("HOME").map(Into::into).unwrap_or_else(|| "/".into())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn pipe_connects_two_programs() {
        assert!(super::pipe("echo", &["hi"], "grep", &["-q", "hi"], true).await);
        // the second program's failure counts
        assert!(!super::pipe("echo", &["hi"], "grep", &["-q", "nope"], true).await);
        assert!(!super::pipe("olafnosuchprogram", &[], "cat", &[], true).await);
    }
}
