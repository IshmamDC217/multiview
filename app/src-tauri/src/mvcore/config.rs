//! Settings: defaults (same as mvkit/config.py), overlaid by multiview.local.json. Unknown keys
//! (wall, viewer...) are ignored here, so one file serves the Python CLI and the app.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::util::{hostname, slug};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Ports {
    pub rtsp: u16,
    pub api: u16,
    pub beacon: u16,
}

impl Default for Ports {
    fn default() -> Self {
        Ports { rtsp: 8554, api: 9997, beacon: 47800 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sender {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: String,
    pub encoder: String,
    pub capture: String,
    /// Monitor index (Windows/macOS) or output name (Wayland). Number or string in the JSON.
    pub display: Option<serde_json::Value>,
    pub capture_input: Option<Vec<String>>,
    pub capture_cmd: Option<String>,
    pub pipe_format: String,
    pub pre_filter: String,
}

impl Default for Sender {
    fn default() -> Self {
        Sender {
            width: 960,
            height: 540,
            fps: 30,
            bitrate: "3M".into(),
            encoder: "auto".into(),
            capture: "auto".into(),
            display: None,
            capture_input: None,
            capture_cmd: None,
            pipe_format: "nut".into(),
            pre_filter: String::new(),
        }
    }
}

impl Sender {
    pub fn display_str(&self) -> Option<String> {
        match &self.display {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(v) => Some(v.to_string()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Wall {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: String,
    pub encoder: String,
    /// Device names placed first, left to right, top to bottom.
    pub order: Vec<String>,
    pub labels: bool,
    pub max_tiles: usize,
}

impl Default for Wall {
    fn default() -> Self {
        Wall { width: 1920, height: 1080, fps: 30, bitrate: "8M".into(), encoder: "auto".into(), order: vec![], labels: true, max_tiles: 16 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub name: String,
    pub hub_host: String,
    pub ports: Ports,
    pub sender: Sender,
    pub wall: Wall,
}

impl Default for Config {
    fn default() -> Self {
        Config { name: String::new(), hub_host: "auto".into(), ports: Ports::default(), sender: Sender::default(), wall: Wall::default() }
    }
}

/// multiview.local.json in the current directory or up to two levels above (repo root when run from app/).
pub fn local_file() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors().take(3).map(|d| d.join("multiview.local.json")).find(|p| p.is_file())
}

/// (config, problems). Problems are human-readable; empty means valid.
pub fn load() -> (Config, Vec<String>) {
    let mut problems = Vec::new();
    let mut cfg = match local_file() {
        Some(path) => match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Config>(&t).map_err(|e| e.to_string())) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!("{} is not valid: {e}", path.display()));
                Config::default()
            }
        },
        None => Config::default(),
    };
    if cfg.name.is_empty() {
        cfg.name = slug(&hostname());
    }
    let n = &cfg.name;
    let valid = !n.is_empty()
        && n.len() <= 32
        && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !n.starts_with('-')
        && n != "wall";
    if !valid {
        problems.push(format!("name {n:?} must be lowercase letters, digits and dashes (max 32), not starting with '_' and not 'wall'"));
    }
    let s = &cfg.sender;
    for (k, v) in [("width", s.width), ("height", s.height)] {
        if v == 0 || v % 2 == 1 {
            problems.push(format!("sender.{k} must be a positive even integer, got {v}"));
        }
    }
    if s.fps == 0 {
        problems.push("sender.fps must be positive".into());
    }
    (cfg, problems)
}
