//! Acceptance checks from docs/SPEC.md, same IDs as mvkit/doctor.py. This slice ports the common
//! checks (C1 to C5); sender, hub and viewer checks follow as their parts move to Rust.

use serde::Serialize;

use super::{encoders, media, util};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Status {
    Pass,
    Warn,
    Fail,
    Skip,
}

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub status: Status,
    pub title: String,
    pub detail: String,
    pub fix: String,
}

fn check(id: &'static str, status: Status, title: impl Into<String>, detail: impl Into<String>, fix: impl Into<String>) -> Check {
    Check { id, status, title: title.into(), detail: detail.into(), fix: fix.into() }
}

/// Sender defaults from mvkit/config.py; the hub encodes the 1080p wall instead.
fn encode_target(role: &str) -> (&'static str, u32, u32, u32) {
    if role == "hub" { ("8M", 30, 1920, 1080) } else { ("3M", 30, 960, 540) }
}

pub fn common(role: &str) -> Vec<Check> {
    let mut out = Vec::new();
    out.push(check("C1", Status::Pass, format!("multiview app {}", env!("CARGO_PKG_VERSION")), std::env::consts::OS, ""));
    out.push(check("C2", Status::Pass, "configuration", format!("name={}", util::slug(&util::hostname())), ""));

    let (Some(ff), Some(_)) = (media::ffmpeg(), media::ffprobe()) else {
        out.push(check("C3", Status::Fail, "ffmpeg and ffprobe", "not found on PATH or in .multiview/bin", "install ffmpeg 6+ (see docs/platforms/)"));
        return out;
    };
    let (text, num) = media::version();
    match num {
        Some(v) if *v < (5, 0, 0) => {
            out.push(check("C3", Status::Fail, format!("ffmpeg {text}"), "version 5+ required (6+ recommended)", "upgrade ffmpeg"));
            return out;
        }
        Some(_) => out.push(check("C3", Status::Pass, format!("ffmpeg {text}"), ff.display().to_string(), "")),
        None => out.push(check("C3", Status::Warn, format!("ffmpeg {text}"), ff.display().to_string(), "could not read a version number; fine for git builds")),
    }

    let mut missing = Vec::new();
    if !media::supports("rtsp", "DE") {
        missing.push("rtsp in/out");
    }
    if !media::supports("lavfi", "D") {
        missing.push("lavfi");
    }
    if !media::filters().contains("xstack") {
        missing.push("xstack filter");
    }
    if !missing.is_empty() {
        out.push(check("C4", Status::Fail, "ffmpeg has RTSP in/out, lavfi and xstack", format!("missing: {}", missing.join(", ")), "use a full ffmpeg build"));
        return out;
    }
    out.push(check("C4", Status::Pass, "ffmpeg has RTSP in/out, lavfi and xstack", "", ""));

    let (bitrate, fps, w, h) = encode_target(role);
    match encoders::pick("auto", bitrate, fps, w, h) {
        (Some(enc), _) if enc.hardware() => out.push(check("C5", Status::Pass, format!("H.264 encoder {}", enc.name), "hardware", "")),
        (Some(enc), notes) => out.push(check(
            "C5",
            Status::Warn,
            format!("H.264 encoder {}", enc.name),
            "software only: works, but costs CPU",
            format!("install GPU drivers / an ffmpeg build with your GPU's encoder{}", if notes.is_empty() { String::new() } else { format!(" (tried: {})", notes.join("; ")) }),
        )),
        (None, notes) => out.push(check("C5", Status::Fail, "H.264 encoder", notes.join("\n"), "install an ffmpeg build with libx264 or a GPU encoder")),
    }
    out
}

pub fn run(role: &str) -> Vec<Check> {
    common(role)
}

/// `multiview-app doctor --role <role> [--json]`: the spec's command-line contract, without opening a window.
pub fn cli(args: &[String]) -> i32 {
    let role = args.iter().position(|a| a == "--role").and_then(|i| args.get(i + 1)).map(String::as_str).unwrap_or("sender");
    let json = args.iter().any(|a| a == "--json");
    let checks = run(role);
    let code = if checks.iter().any(|c| c.status == Status::Fail) { 1 } else if checks.iter().any(|c| c.status == Status::Skip) { 2 } else { 0 };
    if json {
        println!("{}", serde_json::json!({ "role": role, "exit": code, "checks": checks }));
    } else {
        println!("multiview doctor  role={role}  (Rust core: common checks only so far)");
        for c in &checks {
            let status = format!("{:?}", c.status).to_uppercase();
            let detail = if c.detail.is_empty() { String::new() } else { format!("  ({})", c.detail) };
            println!("  {status:4}  {:4} {}{detail}", c.id, c.title);
            if c.status != Status::Pass && !c.fix.is_empty() {
                println!("              fix: {}", c.fix);
            }
        }
        println!("Result: {}", ["READY", "NOT READY", "LOCAL READY (hub checks skipped)"][code as usize]);
    }
    code
}
