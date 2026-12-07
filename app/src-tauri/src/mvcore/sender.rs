//! Sender: capture this screen and publish it to the hub, reconnecting until stopped (port of mvkit/sender.py).
//! Runs on a background thread; the app reads `status()` and calls `start()` / `stop()`.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::capture::{self, Recipe};
use super::config::{self, Config};
use super::discovery;
use super::encoders::{self, Encoder};
use super::util::{state_dir, tail_file};

/// First recipe + encoder pair that produces real frames on this device.
pub fn choose(cfg: &Config) -> (Option<Recipe>, Option<Encoder>, Vec<String>) {
    let s = &cfg.sender;
    let (enc, mut notes) = encoders::pick(&s.encoder, &s.bitrate, s.fps, s.width, s.height);
    let Some(enc) = enc else {
        notes.insert(0, "no working H.264 encoder".into());
        return (None, None, notes);
    };
    let scratch = state_dir().join("scratch");
    for r in capture::recipes(cfg) {
        let miss = r.missing();
        if !miss.is_empty() {
            notes.push(format!("{}: missing {}", r.id, miss.join(", ")));
            continue;
        }
        match capture::test_capture(cfg, &r, &enc, &scratch.join(format!("choose-{}.mkv", r.id)), 1.5) {
            Ok(p) if p.frames.unwrap_or(0) > 0 => return (Some(r), Some(enc), notes),
            Ok(_) => notes.push(format!("{}: no frames", r.id)),
            Err(e) => notes.push(format!("{}: {e}", r.id)),
        }
    }
    if notes.is_empty() {
        notes.push("no capture recipe for this platform; see docs/SPEC.md (Custom capture)".into());
    }
    (None, Some(enc), notes)
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Status {
    /// stopped | starting | searching | live | retrying | error
    pub state: String,
    pub name: String,
    pub url: Option<String>,
    pub recipe: Option<String>,
    pub encoder: Option<String>,
    pub message: String,
    /// Unix seconds when `state` last changed.
    pub since: u64,
    /// True when it is the login service that is sharing, not this app.
    pub external: bool,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Default)]
pub struct Service {
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Service {
    pub fn status(&self) -> Status {
        let mut s = self.status.lock().unwrap().clone();
        if s.state.is_empty() {
            s.state = "stopped".into();
        }
        if s.name.is_empty() {
            s.name = config::load().0.name; // show the stream name before sharing starts
        }
        s
    }

    pub fn running(&self) -> bool {
        self.worker.lock().unwrap().as_ref().is_some_and(|h| !h.is_finished())
    }

    pub fn start(&self) {
        if self.running() {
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
        s.state = "stopped".into();
        s.url = None;
        s.message.clear();
        s.since = now();
    }
}

fn set(status: &Mutex<Status>, state: &str, message: impl Into<String>) {
    let mut s = status.lock().unwrap();
    if s.state != state {
        s.since = now();
    }
    s.state = state.into();
    s.message = message.into();
}

/// Sleep in small steps so a stop request is noticed quickly. Returns true if stopped.
fn nap(stop: &AtomicBool, total: Duration) -> bool {
    let end = Instant::now() + total;
    while Instant::now() < end {
        if stop.load(Ordering::SeqCst) {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    stop.load(Ordering::SeqCst)
}

fn work(status: Arc<Mutex<Status>>, stop: Arc<AtomicBool>) {
    let (cfg, problems) = config::load();
    status.lock().unwrap().name = cfg.name.clone();
    if !problems.is_empty() {
        return set(&status, "error", problems.join("; "));
    }
    set(&status, "starting", "testing screen capture and encoder");
    let (recipe, enc, notes) = choose(&cfg);
    let (Some(recipe), Some(enc)) = (recipe, enc) else {
        return set(&status, "error", format!("cannot capture this screen: {}", notes.join("; ")));
    };
    {
        let mut s = status.lock().unwrap();
        s.recipe = Some(recipe.id.clone());
        s.encoder = Some(enc.name.clone());
    }
    let log = state_dir().join("logs").join("sender-app.log");
    let mut backoff = Duration::from_secs(2);
    while !stop.load(Ordering::SeqCst) {
        set(&status, "searching", if cfg.hub_host == "auto" { "listening for the hub's beacon" } else { "connecting" });
        let Some((host, port)) = discovery::resolve_hub(&cfg, Duration::from_secs(3)) else {
            if nap(&stop, backoff) {
                break;
            }
            continue;
        };
        let url = format!("rtsp://{host}:{port}/{}", cfg.name);
        status.lock().unwrap().url = Some(url.clone());
        let errfile = match std::fs::File::create(&log) {
            Ok(f) => Stdio::from(f),
            Err(_) => Stdio::null(),
        };
        let started = Instant::now();
        let mut p = match capture::Pipeline::spawn(&cfg, &recipe, &enc, &capture::rtsp_output(&url), None, errfile) {
            Ok(p) => p,
            Err(e) => return set(&status, "error", e.to_string()),
        };
        set(&status, "live", "");
        let code = loop {
            if stop.load(Ordering::SeqCst) {
                p.stop();
                return;
            }
            if let Some(c) = p.try_wait() {
                break c;
            }
            thread::sleep(Duration::from_millis(200));
        };
        // Fast failures (hub down) back off; a long healthy run resets the delay.
        backoff = if started.elapsed() > Duration::from_secs(30) { Duration::from_secs(2) } else { (backoff * 2).min(Duration::from_secs(30)) };
        let tail = tail_file(&log, 1);
        set(&status, "retrying", format!("stream ended (ffmpeg {code}){}", if tail.is_empty() { String::new() } else { format!(": {tail}") }));
        if nap(&stop, backoff) {
            break;
        }
    }
}

/// `multiview-app send`: run the sender in the foreground, printing state changes.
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
        let line = format!("{} {}{}", s.state, s.url.clone().unwrap_or_default(), if s.message.is_empty() { String::new() } else { format!(" ({})", s.message) });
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
