use serde::Serialize;

#[derive(Serialize)]
struct Platform {
    /// "windows", "macos", "linux", or whatever Rust calls the OS ("freebsd", ...).
    os: &'static str,
    /// The look this OS gets by default. Anything that is not Windows or macOS gets the Linux look.
    default_skin: &'static str,
    hostname: String,
}

#[tauri::command]
fn platform() -> Platform {
    let os = std::env::consts::OS;
    let default_skin = match os {
        "windows" => "glass",
        "macos" => "daylight",
        _ => "control",
    };
    let hostname = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .unwrap_or_else(|| "this-device".into());
    Platform { os, default_skin, hostname }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![platform])
        .run(tauri::generate_context!())
        .expect("error while running multiview");
}
