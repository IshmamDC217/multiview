//! The hub (port of mvkit/hub.py): MediaMTX receives every device's stream, a compositor ffmpeg tiles the
//! live ones into `wall`, and a UDP beacon lets senders find it. The compositor restarts whenever the set
//! of live devices changes, so the grid always fits who is connected.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::UdpSocket;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::config::{self, Config};
use super::encoders::{self, Encoder};
use super::{discovery, media, mediamtx, util};

const BG: &str = "0x05060c";
const EMPTY: &str = "0x0b0f17";

/// Columns x rows for n tiles: 1, 2x1, 2x2, 3x2, 3x3, 4x3, 4x4.
pub fn grid(n: usize) -> (usize, usize) {
    let n = n.max(1);
    let cols = (n as f64).sqrt().ceil() as usize;
    (cols, n.div_ceil(cols))
}

/// Devices only (no `wall`, no `_test` paths), preferred names first, then alphabetical, capped.
pub fn order(names: &[String], preferred: &[String], max_tiles: usize) -> Vec<String> {
    let devices: Vec<&String> = names.iter().filter(|n| n.as_str() != "wall" && !n.starts_with('_')).collect();
    let mut out: Vec<String> = preferred.iter().filter(|p| devices.contains(p)).cloned().collect();
    let mut rest: Vec<String> = devices.into_iter().filter(|n| !out.contains(n)).cloned().collect();
    rest.sort();
    out.extend(rest);
    out.truncate(max_tiles);
    out
}

pub fn labels_supported() -> bool {
    let Some(ff) = media::ffmpeg() else { return false };
    media::filters().contains("drawtext")
        && util::run(
            Command::new(ff).args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=s=64x64", "-frames:v", "1", "-vf", "drawtext=text=x:fontsize=12", "-f", "null", "-"]),
            Duration::from_secs(15),
        )
        .ok()
}

pub fn compositor_args(cfg: &Config, names: &[String], enc: &Encoder, rtsp_port: u16, labels: bool) -> Vec<String> {
    let w = &cfg.wall;
    let (big_w, big_h, fps) = (w.width as usize, w.height as usize, w.fps);
    let (cols, rows) = grid(names.len());
    let (tw, th) = ((big_w / cols) & !1, (big_h / rows) & !1);

    let mut args: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "warning".into()];
    args.extend(enc.global_args.iter().cloned());
    for name in names {
        args.extend(
            ["-rtsp_transport", "tcp", "-timeout", "5000000", "-fflags", "nobuffer", "-flags", "low_delay", "-i"].iter().map(|s| s.to_string()),
        );
        args.push(format!("rtsp://127.0.0.1:{rtsp_port}/{name}"));
    }
    let label = |text: &str, size: usize| {
        if labels {
            format!(",drawtext=text='{text}':x=14:y=h-th-12:fontsize={size}:fontcolor=white@0.85:box=1:boxcolor=black@0.45:boxborderw=6")
        } else {
            String::new()
        }
    };
    let mut parts = Vec::new();
    let mut tiles = Vec::new();
    for (i, name) in names.iter().enumerate() {
        parts.push(format!(
            "[{i}:v]scale={tw}:{th}:force_original_aspect_ratio=decrease,pad={tw}:{th}:(ow-iw)/2:(oh-ih)/2:color={BG},setsar=1,fps={fps}{}[t{i}]",
            label(name, (th / 24).max(14))
        ));
        tiles.push(format!("[t{i}]"));
    }
    for j in names.len()..cols * rows {
        let waiting = if names.is_empty() { label("waiting for devices", (th / 20).max(16)) } else { String::new() };
        parts.push(format!("color=c={EMPTY}:s={tw}x{th}:r={fps}{waiting}[e{j}]"));
        tiles.push(format!("[e{j}]"));
    }
    if tiles.len() == 1 {
        parts.push(format!("{}null[wall]", tiles[0]));
    } else {
        let layout: Vec<String> = (0..tiles.len()).map(|k| format!("{}_{}", (k % cols) * tw, (k / cols) * th)).collect();
        parts.push(format!("{}xstack=inputs={}:layout={}:fill={BG}[wall]", tiles.concat(), tiles.len(), layout.join("|")));
    }
    parts.push(format!("[wall]{}[out]", if enc.filter_tail.is_empty() { "null" } else { &enc.filter_tail }));

    args.extend(["-filter_complex".to_string(), parts.join(";"), "-map".into(), "[out]".into(), "-an".into()]);
    args.extend(enc.args.iter().cloned());
    args.extend(["-f", "rtsp", "-rtsp_transport", "tcp"].iter().map(|s| s.to_string()));
    args.push(format!("rtsp://127.0.0.1:{rtsp_port}/wall"));
    args
}

fn beacon_loop(stop: Arc<AtomicBool>, port: u16, rtsp_port: u16) {
    let msg = serde_json::json!({ "app": discovery::MAGIC, "host": util::hostname(), "rtsp": rtsp_port }).to_string();
    let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else { return };
    let _ = sock.set_broadcast(true);
    while !stop.load(Ordering::SeqCst) {
        let _ = sock.send_to(msg.as_bytes(), ("255.255.255.255", port));
        for _ in 0..20 {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn kill(child: &mut Option<Child>) {
    if let Some(c) = child.as_mut() {
        let _ = c.kill();
        let _ = c.wait();
    }
    *child = None;
}

/// One hub instance. The service runs the real one; the doctor runs a throwaway one on spare ports.
pub struct Hub {
    pub cfg: Config,
    pub rtsp: u16,
    pub api: u16,
    pub tag: String,
    pub enc: Option<Encoder>,
    pub labels: bool,
    pub current: Option<Vec<String>>,
    pub restarts: u32,
    mtx: Option<Child>,
    comp: Option<Child>,
    stop: Arc<AtomicBool>,
}

impl Hub {
    pub fn new(cfg: Config, rtsp: Option<u16>, api: Option<u16>, tag: &str) -> Hub {
        let (r, a) = (rtsp.unwrap_or(cfg.ports.rtsp), api.unwrap_or(cfg.ports.api));
        Hub { cfg, rtsp: r, api: a, tag: tag.into(), enc: None, labels: false, current: None, restarts: 0, mtx: None, comp: None, stop: Arc::new(AtomicBool::new(false)) }
    }

    pub fn start(&mut self, beacon: bool) -> Result<(), String> {
        let bin = mediamtx::binary().ok_or("MediaMTX not found: run `python3 multiview.py install-hub` or put mediamtx in .multiview/bin")?;
        let w = &self.cfg.wall;
        let (enc, notes) = encoders::pick(&w.encoder, &w.bitrate, w.fps, w.width, w.height);
        self.enc = Some(enc.ok_or_else(|| format!("no working H.264 encoder: {}", notes.join("; ")))?);
        self.labels = w.labels && labels_supported();
        let state = util::state_dir();
        let conf = state.join(format!("mediamtx-{}.yml", self.tag));
        mediamtx::write_config(&conf, self.rtsp, self.api).map_err(|e| e.to_string())?;
        let log = File::create(state.join("logs").join(format!("mediamtx-{}.log", self.tag))).map_err(|e| e.to_string())?;
        let log2 = log.try_clone().map_err(|e| e.to_string())?;
        // cwd = .multiview: MediaMTX writes files next to itself (a self-signed auto.crt/auto.key).
        let child = util::dies_with_parent(&mut Command::new(bin)).arg(&conf).current_dir(&state).stdin(Stdio::null()).stdout(log).stderr(log2).spawn().map_err(|e| e.to_string())?;
        self.mtx = Some(child);
        let deadline = Instant::now() + Duration::from_secs(15);
        while mediamtx::paths(self.api).is_none() {
            let exited = self.mtx.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))));
            if exited || Instant::now() > deadline {
                self.stop();
                return Err(format!("MediaMTX did not start; see .multiview/logs/mediamtx-{}.log (port {} in use?)", self.tag, self.rtsp));
            }
            thread::sleep(Duration::from_millis(300));
        }
        if beacon {
            let (stop, port, rtsp) = (self.stop.clone(), self.cfg.ports.beacon, self.rtsp);
            thread::spawn(move || beacon_loop(stop, port, rtsp));
        }
        Ok(())
    }

    pub fn mediamtx_alive(&mut self) -> bool {
        self.mtx.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    pub fn live(&self) -> Option<Vec<String>> {
        let names = mediamtx::ready_names(self.api)?;
        Some(order(&names, &self.cfg.wall.order, self.cfg.wall.max_tiles))
    }

    /// One supervision tick: (re)start the compositor if the live set changed or it died. True if restarted.
    pub fn step(&mut self) -> bool {
        let Some(names) = self.live() else { return false };
        let dead = self.comp.as_mut().is_none_or(|c| !matches!(c.try_wait(), Ok(None)));
        if !dead && self.current.as_ref() == Some(&names) {
            return false;
        }
        kill(&mut self.comp);
        let enc = self.enc.clone().expect("started");
        let args = compositor_args(&self.cfg, &names, &enc, self.rtsp, self.labels);
        let logpath = util::state_dir().join("logs").join(format!("compositor-{}.log", self.tag));
        let mut log = OpenOptions::new().create(true).append(true).open(&logpath).ok();
        if let Some(l) = log.as_mut() {
            let _ = writeln!(l, "\n--- tiles={names:?}");
        }
        let stderr = log.map(Stdio::from).unwrap_or_else(Stdio::null);
        if let Some(ff) = media::ffmpeg() {
            self.comp = util::dies_with_parent(&mut Command::new(ff)).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).spawn().ok();
        }
        self.current = Some(names);
        self.restarts += 1;
        true
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        kill(&mut self.comp);
        kill(&mut self.mtx);
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---- service for the app ------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize)]
pub struct Status {
    /// stopped | starting | live | error
    pub state: String,
    pub message: String,
    pub encoder: Option<String>,
    pub labels: bool,
    /// Devices currently on the wall, in tile order.
    pub tiles: Vec<String>,
    pub address: String,
    pub rtsp_port: u16,
    pub restarts: u32,
    /// Clients playing /wall right now (TVs, viewers).
    pub watching: usize,
    /// True when it is the login service that runs the hub, not this app.
    pub external: bool,
}

/// This machine's LAN address: the source address the OS would use to reach the internet. A UDP
/// "connect" sends nothing; it only picks a route.
pub fn lan_ip() -> String {
    UdpSocket::bind(("0.0.0.0", 0))
        .and_then(|s| s.connect(("8.8.8.8", 80)).map(|_| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

#[derive(Default)]
pub struct Service {
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Service {
    pub fn status(&self) -> Status {
        let s = self.status.lock().unwrap().clone();
        if s.state.is_empty() { Status { state: "stopped".into(), ..s } } else { s }
    }

    pub fn start(&self) {
        if self.worker.lock().unwrap().as_ref().is_some_and(|h| !h.is_finished()) {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        let (status, stop) = (self.status.clone(), self.stop.clone());
        *self.worker.lock().unwrap() = Some(thread::spawn(move || work(status, stop)));
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.worker.lock().unwrap().take() {
            let _ = h.join();
        }
        let mut s = self.status.lock().unwrap();
        *s = Status { state: "stopped".into(), ..Status::default() };
    }
}

fn work(status: Arc<Mutex<Status>>, stop: Arc<AtomicBool>) {
    let set = |state: &str, msg: String| {
        let mut s = status.lock().unwrap();
        s.state = state.into();
        s.message = msg;
    };
    let (cfg, problems) = config::load();
    if !problems.is_empty() {
        return set("error", problems.join("; "));
    }
    set("starting", "starting MediaMTX".into());
    let mut hub = Hub::new(cfg, None, None, "hub");
    if let Err(e) = hub.start(true) {
        return set("error", e);
    }
    {
        let mut s = status.lock().unwrap();
        s.encoder = hub.enc.as_ref().map(|e| e.name.clone());
        s.labels = hub.labels;
        s.address = lan_ip();
        s.rtsp_port = hub.rtsp;
        s.state = "live".into();
        s.message.clear();
    }
    while !stop.load(Ordering::SeqCst) {
        if !hub.mediamtx_alive() {
            return set("error", "MediaMTX exited; see .multiview/logs/mediamtx-hub.log".into());
        }
        let restarted = hub.step();
        let watching = mediamtx::paths(hub.api).and_then(|ps| ps.into_iter().find(|p| p.name == "wall")).map(|p| p.readers).unwrap_or(0);
        {
            let mut s = status.lock().unwrap();
            s.tiles = hub.current.clone().unwrap_or_default();
            s.restarts = hub.restarts;
            s.watching = watching;
        }
        // A fresh compositor needs a moment to open its inputs; don't thrash.
        let pause = if restarted { 40 } else { 20 };
        for _ in 0..pause {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    hub.stop();
}

/// `multiview-app hub`: run the hub in the foreground, printing wall changes.
pub fn cli() -> i32 {
    let svc = Arc::new(Service::default());
    // Ctrl+C or a service manager's stop: shut down MediaMTX / ffmpeg first, or they outlive us.
    let on_signal = svc.clone();
    let _ = ctrlc::set_handler(move || {
        on_signal.stop();
        std::process::exit(0);
    });
    svc.start();
    let mut last = String::new();
    loop {
        let s = svc.status();
        let line = match s.state.as_str() {
            "live" => format!("live at rtsp://{}:{}/wall  tiles: {}", s.address, s.rtsp_port, if s.tiles.is_empty() { "none yet".into() } else { s.tiles.join(", ") }),
            _ => format!("{} {}", s.state, s.message),
        };
        if line != last {
            println!("[multiview] {line}");
            last = line;
        }
        if s.state == "error" {
            return 1;
        }
        thread::sleep(Duration::from_millis(500));
    }
}
