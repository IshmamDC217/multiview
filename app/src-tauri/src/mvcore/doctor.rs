//! Acceptance checks from docs/SPEC.md, same IDs as mvkit/doctor.py. Ported so far: common (C1 to C5) and
//! sender (S1 to S6). Hub and viewer checks follow as their parts move to Rust.

use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;

use super::config::{self, Config};
use super::encoders::Encoder;
use super::hub::Hub;
use super::{capture, discovery, encoders, media, mediamtx, util};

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

/// Common checks; returns the working encoder for the role's later checks.
pub fn common(role: &str, cfg: &Config, problems: &[String], out: &mut Vec<Check>) -> Option<Encoder> {
    out.push(check("C1", Status::Pass, format!("multiview app {}", env!("CARGO_PKG_VERSION")), std::env::consts::OS, ""));
    if problems.is_empty() {
        out.push(check("C2", Status::Pass, "configuration", format!("name={} hub_host={}", cfg.name, cfg.hub_host), ""));
    } else {
        out.push(check("C2", Status::Fail, "configuration", problems.join("\n"), "edit multiview.local.json"));
    }

    let (Some(ff), Some(_)) = (media::ffmpeg(), media::ffprobe()) else {
        out.push(check("C3", Status::Fail, "ffmpeg and ffprobe", "not found on PATH or in .multiview/bin", "install ffmpeg 6+ (see docs/platforms/)"));
        return None;
    };
    let (text, num) = media::version();
    match num {
        Some(v) if *v < (5, 0, 0) => {
            out.push(check("C3", Status::Fail, format!("ffmpeg {text}"), "version 5+ required (6+ recommended)", "upgrade ffmpeg"));
            return None;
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
        return None;
    }
    out.push(check("C4", Status::Pass, "ffmpeg has RTSP in/out, lavfi and xstack", "", ""));

    let (bitrate, fps, w, h) = encode_target(role);
    let (bitrate, encoder) = if role == "hub" { (bitrate.to_string(), "auto".to_string()) } else { (cfg.sender.bitrate.clone(), cfg.sender.encoder.clone()) };
    let (fps, w, h) = if role == "hub" { (fps, w, h) } else { (cfg.sender.fps, cfg.sender.width, cfg.sender.height) };
    match encoders::pick(&encoder, &bitrate, fps, w, h) {
        (Some(enc), _) if enc.hardware() => {
            out.push(check("C5", Status::Pass, format!("H.264 encoder {}", enc.name), "hardware", ""));
            Some(enc)
        }
        (Some(enc), notes) => {
            out.push(check(
                "C5",
                Status::Warn,
                format!("H.264 encoder {}", enc.name),
                "software only: works, but costs CPU",
                format!("install GPU drivers / an ffmpeg build with your GPU's encoder{}", if notes.is_empty() { String::new() } else { format!(" (tried: {})", notes.join("; ")) }),
            ));
            Some(enc)
        }
        (None, notes) => {
            out.push(check("C5", Status::Fail, "H.264 encoder", notes.join("\n"), "install an ffmpeg build with libx264 or a GPU encoder"));
            None
        }
    }
}

fn find_hub(cfg: &Config, id: &'static str, final_: bool, out: &mut Vec<Check>) -> Option<(String, u16)> {
    let skip = if final_ { Status::Fail } else { Status::Skip };
    let Some((host, port)) = discovery::resolve_hub(cfg, Duration::from_secs(6)) else {
        let how = if cfg.hub_host == "auto" { format!("no beacon heard on udp/{}", cfg.ports.beacon) } else { format!("{} did not resolve", cfg.hub_host) };
        out.push(check(id, skip, "hub address", how, "start the hub, or set hub_host in multiview.local.json (beacons do not cross subnets/VPNs)"));
        return None;
    };
    if !util::tcp_open(&host, port, Duration::from_secs(3)) {
        out.push(check(id, skip, format!("hub RTSP port {host}:{port}"), "not reachable", format!("check the hub is running and its firewall allows TCP {port}")));
        return None;
    }
    out.push(check(id, Status::Pass, "hub reachable", format!("rtsp://{host}:{port}"), ""));
    Some((host, port))
}

fn sender(cfg: &Config, enc: &Encoder, final_: bool, out: &mut Vec<Check>) {
    let recipes = capture::recipes(cfg);
    if recipes.is_empty() {
        out.push(check("S1", Status::Fail, "capture recipe for this platform", util::session_type(), "no built-in recipe: write sender.capture_input or sender.capture_cmd (docs/SPEC.md, Custom capture)"));
        return;
    }
    let usable: Vec<_> = recipes.iter().filter(|r| r.missing().is_empty()).collect();
    if usable.is_empty() {
        let need: Vec<String> = recipes.iter().map(|r| format!("{}: needs {}", r.id, r.missing().join(", "))).collect();
        out.push(check("S1", Status::Fail, "capture recipe for this platform", need.join("\n"), "install the missing tool"));
        return;
    }
    let scratch = util::state_dir().join("scratch");
    let mut errs = Vec::new();
    let mut chosen = None;
    for r in usable {
        let path = scratch.join(format!("doctor-{}.mkv", r.id));
        match capture::test_capture(cfg, r, enc, &path, 3.0) {
            Ok(p) if p.frames.unwrap_or(0) > 0 => {
                chosen = Some((r.clone(), p, path));
                break;
            }
            Ok(_) => errs.push(format!("{}: no frames", r.id)),
            Err(e) => errs.push(format!("{}: {e}", r.id)),
        }
    }
    let Some((recipe, info, path)) = chosen else {
        out.push(check("S1", Status::Fail, "screen capture", errs.join("\n"), "see docs/platforms/ for this OS; permissions are the usual cause"));
        return;
    };
    out.push(check("S1", Status::Pass, "screen capture", recipe.id.clone(), ""));

    let s = &cfg.sender;
    let expected = s.fps as u64 * 3;
    let frames = info.frames.unwrap_or(0);
    let good = (info.width, info.height) == (s.width, s.height) && frames as f64 >= expected as f64 * 0.8;
    out.push(check("S2", if good { Status::Pass } else { Status::Fail }, "capture keeps up in real time", format!("{frames}/{expected} frames at {}x{}", info.width, info.height), "lower sender.fps or sender size, or use a hardware encoder"));

    match media::luma_spread(&path.to_string_lossy()) {
        None => out.push(check("S3", Status::Warn, "captured picture has content", "could not analyse the recording", "")),
        Some(v) if v < 8 => out.push(check("S3", Status::Warn, "captured picture has content", "frame is one flat colour (blank, locked, or no permission?)", "if the screen really shows something, grant screen-capture permission; see docs/platforms/")),
        Some(v) => out.push(check("S3", Status::Pass, "captured picture has content", format!("luma spread {v}"), "")),
    }

    let skip = if final_ { Status::Fail } else { Status::Skip };
    let Some((host, port)) = find_hub(cfg, "S4", final_, out) else {
        out.push(check("S5", Status::Skip, "publish to hub and read back", "no hub", ""));
        out.push(check("S6", skip, "this device is live on the hub", "no hub", ""));
        return;
    };

    // S5: a short test stream under a private name, read back from the hub.
    let url = format!("rtsp://{host}:{port}/_doctor-{}", cfg.name);
    let got = match capture::Pipeline::spawn(cfg, &recipe, enc, &capture::rtsp_output(&url), Some(12.0), Stdio::null()) {
        Ok(mut p) => {
            std::thread::sleep(Duration::from_secs(4));
            let got = media::probe(&url, Some(3.0), Duration::from_secs(15));
            p.stop();
            got
        }
        Err(e) => Err(e.to_string()),
    };
    match got {
        Ok(p) if p.codec == "h264" && p.frames.unwrap_or(0) >= s.fps as u64 => {
            out.push(check("S5", Status::Pass, "publish to hub and read back", format!("{} {}x{}, {} frames", p.codec, p.width, p.height, p.frames.unwrap_or(0)), ""))
        }
        Ok(p) => out.push(check("S5", Status::Fail, "publish to hub and read back", format!("{} {}x{}, {} frames", p.codec, p.width, p.height, p.frames.unwrap_or(0)), "check firewalls between this device and the hub")),
        Err(e) => out.push(check("S5", Status::Fail, "publish to hub and read back", e, "check firewalls between this device and the hub; see the hub's .multiview/logs")),
    }

    // S6: the real sender (app or service) is publishing under this device's name.
    match media::probe(&format!("rtsp://{host}:{port}/{}", cfg.name), None, Duration::from_secs(12)) {
        Ok(p) => out.push(check("S6", Status::Pass, "this device is live on the hub", format!("/{} {}x{}", cfg.name, p.width, p.height), "")),
        Err(_) => out.push(check(
            "S6",
            if final_ { Status::Fail } else { Status::Warn },
            "this device is live on the hub",
            format!("nothing at /{}", cfg.name),
            "turn on sharing in the app, or install the sender as a login service (docs/SPEC.md R-AUTO)",
        )),
    }
}

fn wait_until(seconds: u64, mut cond: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < end {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

fn wait_wall(rtsp: u16, api: u16) -> Option<media::Probe> {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < end {
        if mediamtx::ready_names(api).is_some_and(|n| n.iter().any(|x| x == "wall")) {
            if let Ok(p) = media::probe(&format!("rtsp://127.0.0.1:{rtsp}/wall"), Some(3.0), Duration::from_secs(15)) {
                return Some(p);
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    None
}

/// H3 + H4: a throwaway hub on spare ports, fed by synthetic senders, must build and rebuild the wall.
fn selftest(cfg: &Config, out: &mut Vec<Check>) {
    let (rtsp, api) = (18554u16, 19997u16);
    let mut hub = Hub::new(cfg.clone(), Some(rtsp), Some(api), "selftest");
    if let Err(e) = hub.start(false) {
        out.push(check("H3", Status::Fail, "hub builds the wall from live devices", e, ""));
        return;
    }
    let Some(ff) = media::ffmpeg() else { return };
    let mut fakes: Vec<std::process::Child> = ["0x3b6ea5", "0xa53b6e", "0x6ea53b"]
        .iter()
        .enumerate()
        .filter_map(|(i, colour)| {
            std::process::Command::new(&ff)
                .args(["-hide_banner", "-loglevel", "error", "-re", "-f", "lavfi", "-i"])
                .arg(format!("testsrc2=size=640x360:rate=30,drawbox=c={colour}:t=fill:w=120:h=120"))
                .args(["-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-g", "30", "-bf", "0", "-pix_fmt", "yuv420p", "-f", "rtsp", "-rtsp_transport", "tcp"])
                .arg(format!("rtsp://127.0.0.1:{rtsp}/fake-{i}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        })
        .collect();
    let stop_fakes = |fakes: &mut Vec<std::process::Child>| {
        for f in fakes.iter_mut() {
            let _ = f.kill();
            let _ = f.wait();
        }
    };
    if !wait_until(15, || hub.live().is_some_and(|l| l.len() == 3)) {
        out.push(check("H3", Status::Fail, "hub builds the wall from live devices", format!("fake senders not ready: {:?}", hub.live()), "is libx264 in this ffmpeg build?"));
        stop_fakes(&mut fakes);
        return;
    }
    hub.step();
    let w = &cfg.wall;
    let got = wait_wall(rtsp, api);
    let ok = got.as_ref().is_some_and(|p| (p.width, p.height) == (w.width, w.height) && p.frames.unwrap_or(0) >= w.fps as u64);
    out.push(check(
        "H3",
        if ok { Status::Pass } else { Status::Fail },
        "hub builds the wall from live devices",
        got.as_ref().map(|p| format!("3 devices -> {} {}x{}, {} frames", p.codec, p.width, p.height, p.frames.unwrap_or(0))).unwrap_or("no wall stream".into()),
        "see .multiview/logs/compositor-selftest.log",
    ));
    if ok {
        // H4: a device drops out; the wall must re-lay out and keep streaming.
        let _ = fakes[0].kill();
        let _ = fakes[0].wait();
        let before = hub.restarts;
        let want = vec!["fake-1".to_string(), "fake-2".to_string()];
        let changed = wait_until(20, || {
            hub.step();
            hub.restarts > before && hub.current.as_ref() == Some(&want)
        });
        let got = if changed { wait_wall(rtsp, api) } else { None };
        out.push(check(
            "H4",
            if got.is_some() { Status::Pass } else { Status::Fail },
            "wall recovers when a device drops",
            format!("re-laid out to {:?}", hub.current.clone().unwrap_or_default()),
            "see .multiview/logs/compositor-selftest.log",
        ));
    }
    stop_fakes(&mut fakes);
    hub.stop();
}

fn hub_checks(cfg: &Config, final_: bool, out: &mut Vec<Check>) {
    let Some(bin) = mediamtx::binary() else {
        out.push(check("H1", Status::Fail, "MediaMTX installed", "not found", "python3 multiview.py install-hub (or put mediamtx in .multiview/bin)"));
        return;
    };
    let (text, num) = mediamtx::version(&bin);
    let ok = num.is_none_or(|v| v >= mediamtx::MIN_VERSION);
    out.push(check("H1", if ok { Status::Pass } else { Status::Fail }, format!("MediaMTX {text}"), bin.display().to_string(), "needs 1.22+: python3 multiview.py install-hub"));
    if !ok {
        return;
    }
    let (rtsp, api) = (cfg.ports.rtsp, cfg.ports.api);
    let running = mediamtx::paths(api).is_some();
    let free = |p: u16| std::net::TcpListener::bind(("0.0.0.0", p)).is_ok();
    if running {
        out.push(check("H2", Status::Pass, format!("ports {rtsp}/{api}"), "hub already running", ""));
    } else if free(rtsp) && free(api) {
        out.push(check("H2", Status::Pass, format!("ports {rtsp}/{api} free"), "", ""));
    } else {
        out.push(check("H2", Status::Fail, format!("ports {rtsp}/{api} free"), "in use by another program", "stop it, or change ports in multiview.local.json on every device"));
    }

    selftest(cfg, out);

    if cfg!(windows) {
        let r = util::run(std::process::Command::new("netsh").args(["advfirewall", "firewall", "show", "rule", "name=multiview-rtsp"]), Duration::from_secs(10));
        out.push(check("H5", if r.ok() { Status::Pass } else { Status::Fail }, "firewall allows inbound RTSP", "", format!("(admin) netsh advfirewall firewall add rule name=multiview-rtsp dir=in action=allow protocol=TCP localport={rtsp}")));
    } else {
        out.push(check("H5", Status::Pass, "firewall allows inbound RTSP", "not checked on this OS; see docs/platforms/", ""));
    }

    if running {
        match media::probe(&format!("rtsp://127.0.0.1:{rtsp}/wall"), Some(2.0), Duration::from_secs(12)) {
            Ok(p) => out.push(check("H6", Status::Pass, "hub service is serving /wall", format!("{}x{}", p.width, p.height), "")),
            Err(e) => out.push(check("H6", Status::Fail, "hub service is serving /wall", e, "check .multiview/logs/compositor-hub.log")),
        }
    } else {
        out.push(check("H6", if final_ { Status::Fail } else { Status::Warn }, "hub service is serving /wall", "hub not running", "start the hub in the app, or install it as a login service (docs/SPEC.md R-AUTO)"));
    }
}

pub fn run(role: &str, final_: bool) -> Vec<Check> {
    let (cfg, problems) = config::load();
    let mut out = Vec::new();
    if let Some(enc) = common(role, &cfg, &problems, &mut out) {
        match role {
            "sender" => sender(&cfg, &enc, final_, &mut out),
            "hub" => hub_checks(&cfg, final_, &mut out),
            _ => {}
        }
    }
    out
}

/// `multiview-app doctor --role <role> [--json]`: the spec's command-line contract, without opening a window.
pub fn cli(args: &[String]) -> i32 {
    let role = args.iter().position(|a| a == "--role").and_then(|i| args.get(i + 1)).map(String::as_str).unwrap_or("sender");
    let json = args.iter().any(|a| a == "--json");
    let final_ = args.iter().any(|a| a == "--final");
    let checks = run(role, final_);
    let code = if checks.iter().any(|c| c.status == Status::Fail) { 1 } else if checks.iter().any(|c| c.status == Status::Skip) { 2 } else { 0 };
    if json {
        println!("{}", serde_json::json!({ "role": role, "exit": code, "checks": checks }));
    } else {
        println!("multiview doctor  role={role}{}  (Rust core: common, sender and hub checks)", if final_ { " (final)" } else { "" });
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
