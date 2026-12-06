//! LAN hub discovery: the hub broadcasts a small UDP beacon (mvkit/discovery.py), senders listen for it.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use super::config::Config;

pub const MAGIC: &str = "multiview/1";

/// (ip, rtsp port, hub hostname) of the first hub heard within `timeout`.
pub fn discover(port: u16, timeout: Duration) -> Option<(String, u16, String)> {
    let sock = UdpSocket::bind(("0.0.0.0", port)).ok()?;
    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 2048];
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        sock.set_read_timeout(Some(left.max(Duration::from_millis(1)))).ok()?;
        let (n, addr) = sock.recv_from(&mut buf).ok()?;
        let Ok(msg) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else { continue };
        if msg["app"].as_str() == Some(MAGIC) {
            let rtsp = msg["rtsp"].as_u64().unwrap_or(8554) as u16;
            return Some((addr.ip().to_string(), rtsp, msg["host"].as_str().unwrap_or("").to_string()));
        }
    }
}

/// The configured hub, or one found by beacon when hub_host is "auto".
pub fn resolve_hub(cfg: &Config, timeout: Duration) -> Option<(String, u16)> {
    if !cfg.hub_host.is_empty() && cfg.hub_host != "auto" {
        return Some((cfg.hub_host.clone(), cfg.ports.rtsp));
    }
    discover(cfg.ports.beacon, timeout).map(|(ip, port, _)| (ip, port))
}
