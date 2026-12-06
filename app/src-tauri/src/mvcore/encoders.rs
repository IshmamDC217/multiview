//! H.264 encoder choice: hardware first, libx264 last, each candidate proven by a real one-second encode.
//! Same candidates and arguments as mvkit/encoders.py.

use std::collections::HashMap;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;

use super::media;
use super::util::run;

#[derive(Clone, Debug, Serialize)]
pub struct Encoder {
    pub name: String,
    pub global_args: Vec<String>,
    pub filter_tail: String,
    pub args: Vec<String>,
}

impl Encoder {
    pub fn hardware(&self) -> bool {
        self.name != "libx264"
    }
}

pub fn candidates() -> &'static [&'static str] {
    match std::env::consts::OS {
        "windows" => &["h264_nvenc", "h264_qsv", "h264_amf", "h264_mf", "libx264"],
        "macos" => &["h264_videotoolbox", "libx264"],
        _ => &["h264_vaapi", "h264_nvenc", "h264_qsv", "libx264"],
    }
}

fn vaapi_device() -> String {
    let mut nodes: Vec<String> = std::fs::read_dir("/dev/dri")
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path().to_string_lossy().into_owned())
                .filter(|p| p.contains("renderD"))
                .collect()
        })
        .unwrap_or_default();
    nodes.sort();
    nodes.into_iter().next().unwrap_or_else(|| "/dev/dri/renderD128".into())
}

fn strings(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

pub fn build(name: &str, bitrate: &str, fps: u32) -> Encoder {
    // Low latency everywhere: no B-frames, a keyframe every 2 s, capped rate.
    let gop = (fps * 2).to_string();
    let common = strings(&["-b:v", bitrate, "-maxrate", bitrate, "-bufsize", bitrate, "-g", &gop, "-bf", "0"]);
    let (global, tail, own): (Vec<String>, &str, Vec<&str>) = match name {
        "libx264" => (vec![], "format=yuv420p", vec!["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency"]),
        "h264_vaapi" => (vec!["-vaapi_device".into(), vaapi_device()], "format=nv12,hwupload", vec!["-c:v", name]),
        "h264_nvenc" => (vec![], "format=yuv420p", vec!["-c:v", name, "-preset", "p4", "-tune", "ll"]),
        "h264_qsv" => (vec![], "format=nv12", vec!["-c:v", name, "-preset", "veryfast"]),
        "h264_amf" => (vec![], "format=nv12", vec!["-c:v", name, "-usage", "lowlatency"]),
        "h264_mf" => (vec![], "format=nv12", vec!["-c:v", name, "-hw_encoding", "1"]),
        "h264_videotoolbox" => (vec![], "format=nv12", vec!["-c:v", name, "-realtime", "1"]),
        _ => (vec![], "format=yuv420p", vec!["-c:v", name]),
    };
    let mut args = strings(&own);
    args.extend(common);
    Encoder { name: name.into(), global_args: global, filter_tail: tail.into(), args }
}

/// One second of test pattern through the encoder. Ok, or the tail of ffmpeg's complaint.
pub fn test(enc: &Encoder, width: u32, height: u32, fps: u32) -> Result<(), String> {
    let ff = media::ffmpeg().ok_or("ffmpeg not found")?;
    let mut cmd = Command::new(ff);
    cmd.args(["-hide_banner", "-loglevel", "error"])
        .args(&enc.global_args)
        .args(["-f", "lavfi", "-i", &format!("testsrc2=size={width}x{height}:rate={fps}"), "-t", "1", "-vf"])
        .arg(if enc.filter_tail.is_empty() { "null" } else { &enc.filter_tail })
        .args(&enc.args)
        .args(["-f", "null", "-"]);
    let r = run(&mut cmd, Duration::from_secs(30));
    if r.ok() { Ok(()) } else { Err(r.err_tail(3)) }
}

/// First encoder that really works; cached per (preference, size, rate) because a test takes ~1 s each.
pub fn pick(preference: &str, bitrate: &str, fps: u32, width: u32, height: u32) -> (Option<Encoder>, Vec<String>) {
    static CACHE: OnceLock<Mutex<HashMap<String, (Option<Encoder>, Vec<String>)>>> = OnceLock::new();
    let key = format!("{preference}|{bitrate}|{fps}|{width}x{height}");
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap().get(&key) {
        return hit.clone();
    }
    let names: Vec<&str> = if preference == "auto" { candidates().to_vec() } else { vec![preference] };
    let available = media::encoders();
    let mut notes = Vec::new();
    let mut found = None;
    for name in names {
        if !available.contains(name) {
            if preference != "auto" {
                notes.push(format!("{name}: not in this ffmpeg build"));
            }
            continue;
        }
        let enc = build(name, bitrate, fps);
        match test(&enc, width, height, fps) {
            Ok(()) => {
                found = Some(enc);
                break;
            }
            Err(e) => notes.push(format!("{name}: {}", if e.is_empty() { "test encode failed".into() } else { e })),
        }
    }
    let result = (found, notes);
    cache.lock().unwrap().insert(key, result.clone());
    result
}
