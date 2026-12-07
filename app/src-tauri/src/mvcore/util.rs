//! Process and filesystem helpers shared by the core. Standard library only.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Folders searched before PATH for ffmpeg / mediamtx: `.multiview/bin` under the current directory
/// (the repo, where the Python CLI puts things) and under the home directory (installed app).
fn local_bins() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        for base in cwd.ancestors().take(3) {
            dirs.push(base.join(".multiview").join("bin"));
        }
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        dirs.push(PathBuf::from(home).join(".multiview").join("bin"));
    }
    dirs
}

pub fn find_tool(name: &str) -> Option<PathBuf> {
    let file = exe(name);
    let path_dirs = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    local_bins().into_iter().chain(path_dirs).map(|d| d.join(&file)).find(|p| p.is_file())
}

pub struct Ran {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Ran {
    pub fn ok(&self) -> bool {
        self.code == 0
    }
    pub fn out(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    /// Last few non-empty lines of stderr, for error details.
    pub fn err_tail(&self, lines: usize) -> String {
        let all: Vec<&str> = self.stderr.lines().filter(|l| !l.trim().is_empty()).collect();
        all[all.len().saturating_sub(lines)..].join("\n")
    }
}

/// Run to completion with a timeout. Both pipes are drained on threads so a chatty child can't block.
/// Timeout gives code 124, a missing program 127, like a shell.
pub fn run(cmd: &mut Command, timeout: Duration) -> Ran {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes from the GUI app
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Ran { code: 127, stdout: Vec::new(), stderr: e.to_string() },
    };
    let mut out_pipe = child.stdout.take().expect("piped stdout");
    let mut err_pipe = child.stderr.take().expect("piped stderr");
    let out_t = thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out_pipe.read_to_end(&mut b);
        b
    });
    let err_t = thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(1),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break 124;
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(_) => break 1,
        }
    };
    Ran { code, stdout: out_t.join().unwrap_or_default(), stderr: err_t.join().unwrap_or_default() }
}

pub fn hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "device".into())
}

/// Lowercase a-z0-9 and dashes, max 32: the stream-name rule from docs/SPEC.md.
pub fn slug(text: &str) -> String {
    let mut s = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let s: String = s.trim_matches('-').chars().take(32).collect();
    if s.is_empty() { "device".into() } else { s }
}

/// The `.multiview` folder for scratch files and logs: the repo's if we're inside it, else ~/.multiview.
pub fn state_dir() -> PathBuf {
    let found = std::env::current_dir()
        .ok()
        .and_then(|cwd| cwd.ancestors().take(3).map(|d| d.join(".multiview")).find(|p| p.is_dir()));
    let dir = found.unwrap_or_else(|| {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
        PathBuf::from(home).join(".multiview")
    });
    let _ = std::fs::create_dir_all(dir.join("scratch"));
    let _ = std::fs::create_dir_all(dir.join("logs"));
    dir
}

/// "wayland", "x11" or "" (not Linux, or no display).
pub fn session_type() -> &'static str {
    if std::env::consts::OS != "linux" {
        return "";
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        "wayland"
    } else if std::env::var_os("DISPLAY").is_some() {
        "x11"
    } else {
        ""
    }
}

pub fn tcp_open(host: &str, port: u16, timeout: Duration) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    match (host, port).to_socket_addrs() {
        Ok(addrs) => addrs.into_iter().any(|a| TcpStream::connect_timeout(&a, timeout).is_ok()),
        Err(_) => false,
    }
}

pub fn tail_file(path: &std::path::Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Make a long-running child die if the thread that spawned it goes away (app killed, crash, dev reload),
/// instead of lingering and holding ports. Linux only for now (PR_SET_PDEATHSIG); elsewhere the app's
/// normal shutdown path stops children. Our spawning threads live exactly as long as their children.
pub fn dies_with_parent(cmd: &mut Command) -> &mut Command {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: prctl is async-signal-safe and touches nothing but the child's own death signal.
        unsafe {
            cmd.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    cmd
}
