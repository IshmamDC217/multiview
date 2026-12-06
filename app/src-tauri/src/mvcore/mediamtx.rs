//! MediaMTX, the hub's RTSP server (port of mvkit/mediamtx.py, minus the installer for now:
//! `python3 multiview.py install-hub` or a manual download into .multiview/bin).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::util::{find_tool, run};

/// 1.22 is the version these settings are tested with (rtspTransports and moq are not known by old ones).
pub const MIN_VERSION: (u32, u32, u32) = (1, 22, 0);

pub fn binary() -> Option<PathBuf> {
    find_tool("mediamtx")
}

pub fn version(bin: &Path) -> (String, Option<(u32, u32, u32)>) {
    let r = run(Command::new(bin).arg("--version"), Duration::from_secs(10));
    let text = format!("{}{}", r.out(), r.stderr).trim().to_string();
    let nums: Vec<u32> = text
        .trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .take(3)
        .filter_map(|p| p.parse().ok())
        .collect();
    let num = if nums.len() == 3 { Some((nums[0], nums[1], nums[2])) } else { None };
    (if text.is_empty() { "unknown".into() } else { text }, num)
}

/// Minimal config: RTSP over TCP for the LAN, API on localhost only, everything else off. TCP-only RTSP
/// and no MoQ mean no fixed UDP 8000/8001 or TCP 8892 listeners, so a second instance (the doctor's
/// self-test) can run beside the real hub, and MoQ's self-signed certificate is never generated.
pub fn write_config(path: &Path, rtsp_port: u16, api_port: u16) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(
        path,
        format!(
            "logLevel: info\nrtsp: yes\nrtspAddress: :{rtsp_port}\nrtspTransports: [tcp]\nrtmp: no\nhls: no\nwebrtc: no\nsrt: no\nmoq: no\n\
             api: yes\napiAddress: 127.0.0.1:{api_port}\npaths:\n  all_others:\n"
        ),
    )
}

/// Tiny HTTP/1.0 GET (the API is plain HTTP on localhost; no client library needed). Body on 200.
pub fn http_get(host: &str, port: u16, path: &str, timeout: Duration) -> Option<String> {
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut s = TcpStream::connect_timeout(&addr, timeout).ok()?;
    s.set_read_timeout(Some(timeout)).ok()?;
    s.write_all(format!("GET {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut resp = String::new();
    s.read_to_string(&mut resp).ok()?;
    let (head, body) = resp.split_once("\r\n\r\n")?;
    head.lines().next()?.contains(" 200 ").then(|| body.to_string())
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PathInfo {
    pub name: String,
    pub ready: bool,
    /// Clients currently reading this path (viewers of /wall, the compositor for device paths).
    pub readers: usize,
}

/// Paths from the API, or None when MediaMTX is not answering.
pub fn paths(api_port: u16) -> Option<Vec<PathInfo>> {
    let body = http_get("127.0.0.1", api_port, "/v3/paths/list", Duration::from_secs(3))?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    Some(
        v["items"]
            .as_array()?
            .iter()
            .map(|p| PathInfo {
                name: p["name"].as_str().unwrap_or("").into(),
                ready: p["ready"].as_bool().unwrap_or(false),
                readers: p["readers"].as_array().map(|r| r.len()).unwrap_or(0),
            })
            .collect(),
    )
}

pub fn ready_names(api_port: u16) -> Option<Vec<String>> {
    Some(paths(api_port)?.into_iter().filter(|p| p.ready).map(|p| p.name).collect())
}
