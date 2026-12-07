//! Live previews for the UI: a tiny HTTP server on 127.0.0.1 that turns any RTSP stream into MJPEG
//! (multipart JPEG), which every webview shows in a plain <img>. WebRTC would be leaner, but Linux
//! WebKitGTK builds usually ship without it; this works the same on every OS.
//!
//!   GET /preview?src=rtsp%3A%2F%2Fhost%3A8554%2Flinux&w=480   ->  multipart/x-mixed-replace JPEG stream
//!
//! One ffmpeg per open preview; it is killed as soon as the <img> goes away (the socket write fails).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::thread;

use super::media;

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn respond(mut s: TcpStream, status: &str, body: &str) {
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

fn handle(stream: TcpStream) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    // Drain the request headers.
    let mut h = String::new();
    while reader.read_line(&mut h).map(|n| n > 2).unwrap_or(false) {
        h.clear();
    }
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/preview" {
        return respond(stream, "404 Not Found", "not found");
    }
    // Only RTSP sources: ffmpeg would happily read local files or devices otherwise.
    let Some(src) = query_param(query, "src").filter(|s| s.starts_with("rtsp://")) else {
        return respond(stream, "400 Bad Request", "src must be an rtsp:// URL");
    };
    let width: u32 = query_param(query, "w").and_then(|w| w.parse().ok()).filter(|w| (64..=1920).contains(w)).unwrap_or(480);
    let Some(ff) = media::ffmpeg() else {
        return respond(stream, "503 Service Unavailable", "ffmpeg not found");
    };
    let mut cmd = Command::new(ff);
    super::util::dies_with_parent(&mut cmd);
    cmd.args(["-hide_banner", "-loglevel", "error", "-rtsp_transport", "tcp", "-timeout", "5000000", "-fflags", "nobuffer", "-flags", "low_delay"])
        // Short probe: the stream is known H.264, no need for ffmpeg's default ~5 s of analysis.
        .args(["-analyzeduration", "500000", "-probesize", "500000", "-i", &src])
        .args(["-an", "-vf", &format!("fps=12,scale={width}:-2"), "-q:v", "6", "-f", "mpjpeg", "-boundary_tag", "frame", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = cmd.spawn() else {
        return respond(stream, "503 Service Unavailable", "could not start ffmpeg");
    };
    let mut out = stream;
    let header = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace;boundary=frame\r\nCache-Control: no-cache, no-store\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
    if out.write_all(header.as_bytes()).is_ok() {
        if let Some(mut pipe) = child.stdout.take() {
            let mut buf = [0u8; 64 * 1024];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break, // stream ended (device left, hub stopped)
                    Ok(n) => {
                        if out.write_all(&buf[..n]).is_err() {
                            break; // the <img> went away
                        }
                    }
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Start the server on a free localhost port; returns the port.
pub fn serve() -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            thread::spawn(move || handle(conn));
        }
    });
    Ok(port)
}
