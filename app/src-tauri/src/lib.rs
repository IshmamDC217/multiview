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
async fn run_checks(role: String, final_: Option<bool>) -> Vec<mvcore::doctor::Check> {
    tauri::async_runtime::spawn_blocking(move || mvcore::doctor::run(&role, final_.unwrap_or(false))).await.unwrap_or_default()
}

#[tauri::command]
fn sender_status(svc: tauri::State<'_, mvcore::sender::Service>) -> mvcore::sender::Status {
    svc.status()
}

#[tauri::command]
fn sender_start(svc: tauri::State<'_, mvcore::sender::Service>) -> mvcore::sender::Status {
    svc.start();
    svc.status()
}

/// Joins the worker thread, which can take a moment while ffmpeg exits: keep it off the UI thread.
#[tauri::command]
async fn sender_stop(app: tauri::AppHandle) -> mvcore::sender::Status {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let svc = app.state::<mvcore::sender::Service>();
        svc.stop();
        svc.status()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
fn hub_status(svc: tauri::State<'_, mvcore::hub::Service>) -> mvcore::hub::Status {
    svc.status()
}

#[tauri::command]
fn hub_start(svc: tauri::State<'_, mvcore::hub::Service>) -> mvcore::hub::Status {
    svc.start();
    svc.status()
}

#[tauri::command]
async fn hub_stop(app: tauri::AppHandle) -> mvcore::hub::Status {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let svc = app.state::<mvcore::hub::Service>();
        svc.stop();
        svc.status()
    })
    .await
    .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(mvcore::sender::Service::default())
        .manage(mvcore::hub::Service::default())
        .invoke_handler(tauri::generate_handler![platform, run_checks, sender_status, sender_start, sender_stop, hub_status, hub_start, hub_stop])
        .build(tauri::generate_context!())
        .expect("error while building multiview")
        .run(|app, event| {
            // MediaMTX and ffmpeg are separate processes: stop them with the app, or they outlive it.
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                app.state::<mvcore::sender::Service>().stop();
                app.state::<mvcore::hub::Service>().stop();
            }
        });
}
