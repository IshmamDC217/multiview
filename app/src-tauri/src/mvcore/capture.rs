//! Screen capture recipes per platform, and the capture -> encode -> publish pipeline (port of mvkit/capture.py).
//!
//! A recipe either gives ffmpeg input args (ffmpeg grabs the screen) or a producer command writing video to
//! stdout, piped into ffmpeg. After capture every platform is the same: letterbox to the sender size, pin the
//! frame rate, encode H.264, publish.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::config::Config;
use super::encoders::Encoder;
use super::media;
use super::util::{find_tool, run, session_type};

#[derive(Clone, Debug, Serialize)]
pub enum Producer {
    Argv(Vec<String>),
    Shell(String),
}

#[derive(Clone, Debug, Serialize)]
pub struct Recipe {
    pub id: String,
    pub desc: String,
    pub input_args: Vec<String>,
    pub producer: Option<Producer>,
    pub pipe_format: String,
    pub pre_filter: String,
    pub needs: Vec<String>,
}

impl Recipe {
    fn ffmpeg_input(id: &str, desc: &str, args: &[&str], pre_filter: &str) -> Recipe {
        Recipe {
            id: id.into(),
            desc: desc.into(),
            input_args: args.iter().map(|s| s.to_string()).collect(),
            producer: None,
            pipe_format: "nut".into(),
            pre_filter: pre_filter.into(),
            needs: vec![],
        }
    }

    pub fn missing(&self) -> Vec<String> {
        self.needs.iter().filter(|t| find_tool(t).is_none()).cloned().collect()
    }
}

fn hypr_focused_output() -> Option<String> {
    let h = find_tool("hyprctl")?;
    let r = run(Command::new(h).args(["monitors", "-j"]), Duration::from_secs(5));
    let mons: Vec<serde_json::Value> = serde_json::from_slice(&r.stdout).ok()?;
    let pick = mons.iter().find(|m| m["focused"].as_bool() == Some(true)).or(mons.first())?;
    pick["name"].as_str().map(String::from)
}

/// Candidate recipes for this device, best first. Custom config wins outright.
pub fn recipes(cfg: &Config) -> Vec<Recipe> {
    let s = &cfg.sender;
    let (fps, w, h) = (s.fps, s.width, s.height);
    let disp = s.display_str();

    if let Some(args) = &s.capture_input {
        return vec![Recipe {
            id: "custom-input".into(),
            desc: "ffmpeg input args from multiview.local.json".into(),
            input_args: args.clone(),
            producer: None,
            pipe_format: "nut".into(),
            pre_filter: s.pre_filter.clone(),
            needs: vec![],
        }];
    }
    if let Some(cmd) = &s.capture_cmd {
        let cmd = cmd.replace("{fps}", &fps.to_string()).replace("{width}", &w.to_string()).replace("{height}", &h.to_string());
        return vec![Recipe {
            id: "custom-pipe".into(),
            desc: "capture_cmd from multiview.local.json".into(),
            input_args: vec![],
            producer: Some(Producer::Shell(cmd)),
            pipe_format: if s.pipe_format.is_empty() { "nut".into() } else { s.pipe_format.clone() },
            pre_filter: s.pre_filter.clone(),
            needs: vec![],
        }];
    }

    let fps_s = fps.to_string();
    let mut out = Vec::new();
    match std::env::consts::OS {
        "windows" => {
            let idx = disp.clone().unwrap_or_else(|| "0".into());
            let dda = format!("ddagrab=output_idx={idx}:framerate={fps}:draw_mouse=1");
            out.push(Recipe::ffmpeg_input("windows-ddagrab", "DXGI desktop duplication (GPU, ffmpeg 6+)", &["-f", "lavfi", "-i", &dda], "hwdownload,format=bgra"));
            out.push(Recipe::ffmpeg_input("windows-gdigrab", "GDI screen grab (slower fallback)", &["-f", "gdigrab", "-framerate", &fps_s, "-draw_mouse", "1", "-i", "desktop"], ""));
        }
        "macos" => {
            let screen = format!("Capture screen {}:none", disp.clone().unwrap_or_else(|| "0".into()));
            out.push(Recipe::ffmpeg_input("macos-avfoundation", "AVFoundation screen capture (needs Screen Recording permission)", &["-f", "avfoundation", "-capture_cursor", "1", "-framerate", &fps_s, "-i", &screen], ""));
        }
        _ => {
            match session_type() {
                "wayland" => {
                    let mut argv: Vec<String> = vec!["wf-recorder".into(), "-y".into()];
                    if let Some(o) = disp.clone().or_else(hypr_focused_output) {
                        argv.extend(["-o".into(), o]);
                    }
                    argv.extend(
                        ["-r", &fps_s, "-D", "-F", &format!("scale={w}:{h}:force_original_aspect_ratio=decrease"), "-c", "rawvideo", "-x", "bgr0", "-m", "nut", "-f", "/dev/stdout"]
                            .iter()
                            .map(|s| s.to_string()),
                    );
                    out.push(Recipe {
                        id: "wlroots-wf-recorder".into(),
                        desc: "wlr-screencopy via wf-recorder (Hyprland, Sway, river...)".into(),
                        input_args: vec![],
                        producer: Some(Producer::Argv(argv)),
                        pipe_format: "nut".into(),
                        pre_filter: String::new(),
                        needs: vec!["wf-recorder".into()],
                    });
                }
                "x11" => {
                    let d = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
                    out.push(Recipe::ffmpeg_input("x11grab", "X11 screen grab", &["-f", "x11grab", "-framerate", &fps_s, "-draw_mouse", "1", "-i", &d], ""));
                }
                _ => {}
            }
        }
    }
    if s.capture != "auto" {
        out.retain(|r| r.id == s.capture);
    }
    out
}

pub fn normalize_filter(cfg: &Config, recipe: &Recipe, enc: &Encoder) -> String {
    let s = &cfg.sender;
    let (w, h, fps) = (s.width, s.height, s.fps);
    let norm = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,fps={fps}");
    [recipe.pre_filter.as_str(), norm.as_str(), enc.filter_tail.as_str()].iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(",")
}

pub fn rtsp_output(url: &str) -> Vec<String> {
    ["-f", "rtsp", "-rtsp_transport", "tcp", url].iter().map(|s| s.to_string()).collect()
}

/// Producer (optional) piped into ffmpeg.
pub struct Pipeline {
    producer: Option<Child>,
    ffmpeg: Child,
}

fn quiet(cmd: &mut Command) -> &mut Command {
    super::util::dies_with_parent(cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

impl Pipeline {
    pub fn spawn(cfg: &Config, recipe: &Recipe, enc: &Encoder, output: &[String], seconds: Option<f32>, stderr: Stdio) -> std::io::Result<Pipeline> {
        let ff = media::ffmpeg().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "ffmpeg not found"))?;
        let mut producer = match &recipe.producer {
            None => None,
            Some(p) => {
                let mut cmd = match p {
                    Producer::Argv(argv) => {
                        let mut c = Command::new(&argv[0]);
                        c.args(&argv[1..]);
                        c
                    }
                    Producer::Shell(line) if cfg!(windows) => {
                        let mut c = Command::new("cmd");
                        c.args(["/C", line]);
                        c
                    }
                    Producer::Shell(line) => {
                        let mut c = Command::new("sh");
                        c.args(["-c", line]);
                        c
                    }
                };
                Some(quiet(&mut cmd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?)
            }
        };
        let mut cmd = Command::new(ff);
        cmd.args(["-hide_banner", "-loglevel", "warning"]).args(&enc.global_args);
        let stdin = match producer.as_mut() {
            Some(p) => {
                cmd.args(["-f", &recipe.pipe_format, "-i", "pipe:0"]);
                Stdio::from(p.stdout.take().expect("piped producer stdout"))
            }
            None => {
                cmd.args(&recipe.input_args);
                Stdio::null()
            }
        };
        cmd.args(["-an", "-vf", &normalize_filter(cfg, recipe, enc)]).args(&enc.args);
        if let Some(s) = seconds {
            cmd.args(["-t", &s.to_string()]);
        }
        cmd.args(output);
        let ffmpeg = match quiet(&mut cmd).stdin(stdin).stdout(Stdio::null()).stderr(stderr).spawn() {
            Ok(c) => c,
            Err(e) => {
                if let Some(mut p) = producer {
                    let _ = p.kill();
                    let _ = p.wait();
                }
                return Err(e);
            }
        };
        Ok(Pipeline { producer, ffmpeg })
    }

    /// ffmpeg's exit code once it has finished; the producer is stopped with it.
    pub fn try_wait(&mut self) -> Option<i32> {
        match self.ffmpeg.try_wait() {
            Ok(Some(st)) => {
                self.stop_producer();
                Some(st.code().unwrap_or(1))
            }
            Ok(None) => None,
            Err(_) => Some(1),
        }
    }

    pub fn wait_timeout(&mut self, timeout: Duration) -> Option<i32> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(c) = self.try_wait() {
                return Some(c);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }

    fn stop_producer(&mut self) {
        if let Some(p) = self.producer.as_mut() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }

    pub fn stop(&mut self) {
        let _ = self.ffmpeg.kill();
        let _ = self.ffmpeg.wait();
        self.stop_producer();
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        if matches!(self.ffmpeg.try_wait(), Ok(None)) {
            self.stop();
        }
    }
}

/// Record `seconds` through the real pipeline into a local file and probe it.
pub fn test_capture(cfg: &Config, recipe: &Recipe, enc: &Encoder, path: &Path, seconds: f32) -> Result<media::Probe, String> {
    let _ = std::fs::remove_file(path);
    let errlog = path.with_extension("log");
    let errfile = std::fs::File::create(&errlog).map_err(|e| e.to_string())?;
    let out = vec!["-y".to_string(), path.to_string_lossy().into_owned()];
    let mut p = Pipeline::spawn(cfg, recipe, enc, &out, Some(seconds), Stdio::from(errfile)).map_err(|e| e.to_string())?;
    let Some(code) = p.wait_timeout(Duration::from_secs_f32(seconds + 20.0)) else {
        p.stop();
        return Err("capture did not finish in time (producer stalled?)".into());
    };
    if code != 0 || !path.exists() {
        let tail = super::util::tail_file(&errlog, 1);
        return Err(if tail.is_empty() { format!("ffmpeg exited {code}") } else { tail });
    }
    media::probe(&path.to_string_lossy(), Some(seconds + 5.0), Duration::from_secs(25))
}
