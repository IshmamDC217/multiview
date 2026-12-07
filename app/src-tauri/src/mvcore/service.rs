//! The login services from docs/platforms (R-AUTO): a hub or sender that the OS started at login, outside
//! this app. The app shows them as running and its stop controls stop them, until the next login.
//!
//! Names follow the docs: Task Scheduler `multiview-<role>` on Windows, systemd user unit
//! `multiview-<role>` on Linux, launchd agent `dev.multiview.<role>` on macOS. Roles: "hub", "send".

use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::util::run;

const ROLES: [&str; 2] = ["hub", "send"];
/// Asking the service manager costs a process spawn, and the UI polls every second: remember the answer.
const TTL: Duration = Duration::from_secs(5);
static CACHE: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);

fn uid() -> String {
    run(Command::new("id").arg("-u"), Duration::from_secs(5)).out().trim().to_string()
}

/// Roles whose login service is running right now.
fn query() -> Vec<String> {
    let wait = Duration::from_secs(15);
    let mut on = Vec::new();
    match std::env::consts::OS {
        "windows" => {
            // The State enum prints in English whatever the display language; schtasks' text does not.
            let script = "Get-ScheduledTask -TaskName 'multiview-*' -ErrorAction SilentlyContinue | Where-Object State -eq 'Running' | ForEach-Object TaskName";
            let out = run(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]), wait).out();
            for role in ROLES {
                if out.lines().any(|l| l.trim().eq_ignore_ascii_case(&format!("multiview-{role}"))) {
                    on.push(role.to_string());
                }
            }
        }
        "macos" => {
            let uid = uid();
            for role in ROLES {
                let out = run(Command::new("launchctl").args(["print", &format!("gui/{uid}/dev.multiview.{role}")]), wait).out();
                if out.contains("state = running") {
                    on.push(role.to_string());
                }
            }
        }
        _ => {
            // One line per unit, in the order asked: active, inactive, failed, ...
            let out = run(Command::new("systemctl").args(["--user", "is-active", "multiview-hub", "multiview-send"]), wait).out();
            for (role, line) in ROLES.iter().zip(out.lines()) {
                if line.trim() == "active" {
                    on.push(role.to_string());
                }
            }
        }
    }
    on
}

pub fn running(role: &str) -> bool {
    let mut cache = CACHE.lock().unwrap();
    if !cache.as_ref().is_some_and(|(at, _)| at.elapsed() < TTL) {
        *cache = Some((Instant::now(), query()));
    }
    cache.as_ref().is_some_and(|(_, on)| on.iter().any(|r| r == role))
}

/// Stop the login service for this session. It is not uninstalled: it starts again at the next login.
pub fn stop(role: &str) -> Result<(), String> {
    let wait = Duration::from_secs(20);
    let r = match std::env::consts::OS {
        "windows" => run(Command::new("schtasks").args(["/End", "/TN", &format!("multiview-{role}")]), wait),
        "macos" => run(Command::new("launchctl").args(["bootout", &format!("gui/{}/dev.multiview.{role}", uid())]), wait),
        _ => run(Command::new("systemctl").args(["--user", "stop", &format!("multiview-{role}")]), wait),
    };
    if !r.ok() {
        return Err(format!("could not stop the login service: {}", r.err_tail(2)));
    }
    // The service manager can report "running" for a moment after a stop: trust the stop for one TTL.
    let mut cache = CACHE.lock().unwrap();
    let mut on = cache.take().map(|(_, on)| on).unwrap_or_default();
    on.retain(|r| r != role);
    *cache = Some((Instant::now(), on));
    Ok(())
}
