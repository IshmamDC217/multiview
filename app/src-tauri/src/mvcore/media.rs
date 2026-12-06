//! ffmpeg discovery: where it is, which version, and what this build supports. Results are cached.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use super::util::{find_tool, run};

pub fn ffmpeg() -> Option<PathBuf> {
    find_tool("ffmpeg")
}

pub fn ffprobe() -> Option<PathBuf> {
    find_tool("ffprobe")
}

fn listing(arg: &str) -> String {
    match ffmpeg() {
        Some(f) => run(Command::new(f).args(["-hide_banner", arg]), Duration::from_secs(10)).out(),
        None => String::new(),
    }
}

/// ("7.1.1-1ubuntu4.2", Some((7, 1, 1))). Git builds have no number.
pub fn version() -> &'static (String, Option<(u32, u32, u32)>) {
    static V: OnceLock<(String, Option<(u32, u32, u32)>)> = OnceLock::new();
    V.get_or_init(|| {
        let out = listing("-version");
        let text = out
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().skip_while(|w| *w != "version").nth(1))
            .unwrap_or("unknown")
            .to_string();
        let digits = text.trim_start_matches('n');
        let mut parts = digits.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse::<u32>().ok());
        let num = if digits.starts_with(|c: char| c.is_ascii_digit()) {
            match (parts.next().flatten(), parts.next().flatten()) {
                (Some(a), Some(b)) => Some((a, b, parts.next().flatten().unwrap_or(0))),
                _ => None,
            }
        } else {
            None
        };
        (text, num)
    })
}

/// Format name -> "D", "E" or "DE", from `ffmpeg -formats` (devices included).
pub fn formats() -> &'static HashMap<String, String> {
    static F: OnceLock<HashMap<String, String>> = OnceLock::new();
    F.get_or_init(|| {
        let mut res: HashMap<String, String> = HashMap::new();
        for line in listing("-formats").lines() {
            let b = line.as_bytes();
            if b.len() < 5 || !(b[1] == b'D' || b[1] == b' ') || !(b[2] == b'E' || b[2] == b' ') {
                continue;
            }
            let flags: String = [b[1], b[2]].iter().filter(|c| **c != b' ').map(|c| *c as char).collect();
            if flags.is_empty() {
                continue;
            }
            if let Some(names) = line[4..].split_whitespace().next() {
                for name in names.split(',') {
                    let entry = res.entry(name.to_string()).or_default();
                    for f in flags.chars() {
                        if !entry.contains(f) {
                            entry.push(f);
                        }
                    }
                }
            }
        }
        res
    })
}

fn second_column(text: &str, keep: impl Fn(&[&str]) -> bool) -> HashSet<String> {
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|p| p.len() > 1 && keep(p))
        .map(|p| p[1].to_string())
        .collect()
}

pub fn encoders() -> &'static HashSet<String> {
    static E: OnceLock<HashSet<String>> = OnceLock::new();
    E.get_or_init(|| second_column(&listing("-encoders"), |p| p[0].starts_with('V') && p[0].len() == 6))
}

pub fn filters() -> &'static HashSet<String> {
    static F: OnceLock<HashSet<String>> = OnceLock::new();
    F.get_or_init(|| second_column(&listing("-filters"), |p| p.len() > 2 && p[2].contains("->")))
}

pub fn supports(format: &str, need: &str) -> bool {
    formats().get(format).map(|f| need.chars().all(|c| f.contains(c))).unwrap_or(false)
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Probe {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub frames: Option<u64>,
}

/// First video stream of a file or URL; with `seconds`, decode that long and count frames.
pub fn probe(src: &str, seconds: Option<f32>, timeout: Duration) -> Result<Probe, String> {
    let fp = ffprobe().ok_or("ffprobe not found")?;
    let mut cmd = Command::new(fp);
    cmd.args(["-v", "error"]);
    if src.starts_with("rtsp://") {
        cmd.args(["-rtsp_transport", "tcp", "-timeout", "5000000"]);
    }
    if let Some(s) = seconds {
        cmd.args(["-read_intervals", &format!("%+{s}"), "-count_frames"]);
    }
    cmd.args(["-select_streams", "v:0", "-show_entries", "stream=codec_name,width,height,nb_read_frames", "-of", "json", src]);
    let r = run(&mut cmd, timeout);
    if !r.ok() {
        let e = r.err_tail(2);
        return Err(if e.is_empty() { format!("ffprobe exited {}", r.code) } else { e });
    }
    let v: serde_json::Value = serde_json::from_slice(&r.stdout).map_err(|_| "ffprobe returned invalid JSON")?;
    let s = v["streams"].get(0).ok_or("no video stream")?;
    Ok(Probe {
        codec: s["codec_name"].as_str().unwrap_or("").into(),
        width: s["width"].as_u64().unwrap_or(0) as u32,
        height: s["height"].as_u64().unwrap_or(0) as u32,
        frames: s["nb_read_frames"].as_str().and_then(|f| f.parse().ok()),
    })
}

/// Brightest minus darkest pixel of a 64x36 grey thumbnail of the last second. ~0 = a blank frame.
pub fn luma_spread(path: &str) -> Option<u8> {
    let ff = ffmpeg()?;
    let r = run(
        Command::new(ff).args(["-hide_banner", "-loglevel", "error", "-sseof", "-1", "-i", path, "-vf", "scale=64:36,format=gray", "-frames:v", "1", "-f", "rawvideo", "-"]),
        Duration::from_secs(20),
    );
    if !r.ok() || r.stdout.is_empty() {
        return None;
    }
    Some(r.stdout.iter().max()? - r.stdout.iter().min()?)
}
