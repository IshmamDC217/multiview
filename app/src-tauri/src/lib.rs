use serde::Serialize;

pub mod mvcore;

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
    Platform { os, default_skin, hostname: mvcore::util::hostname() }
}

/// The spec's checks for a role. They spawn ffmpeg test encodes, so run off the UI thread.
#[tauri::command]
async fn run_checks(role: String) -> Vec<mvcore::doctor::Check> {
    tauri::async_runtime::spawn_blocking(move || mvcore::doctor::run(&role)).await.unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![platform, run_checks])
        .run(tauri::generate_context!())
        .expect("error while running multiview");
}
