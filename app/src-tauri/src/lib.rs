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

/// The app's own sender, or the login service (docs/platforms, R-AUTO) when that is what is sharing.
fn sender_view(svc: &mvcore::sender::Service) -> mvcore::sender::Status {
    let own = svc.status();
    if svc.running() || !mvcore::service::running("send") {
        return own;
    }
    mvcore::sender::Status {
        state: "live".into(),
        name: mvcore::config::load().0.name,
        message: "started at login".into(),
        external: true,
        ..Default::default()
    }
}

/// The app's own hub, or the login service's: its tiles come from the same MediaMTX API.
fn hub_view(svc: &mvcore::hub::Service) -> mvcore::hub::Status {
    let own = svc.status();
    if own.state == "starting" || own.state == "live" || !mvcore::service::running("hub") {
        return own;
    }
    let (cfg, _) = mvcore::config::load();
    let paths = mvcore::mediamtx::paths(cfg.ports.api).unwrap_or_default();
    let ready: Vec<String> = paths.iter().filter(|p| p.ready).map(|p| p.name.clone()).collect();
    mvcore::hub::Status {
        state: "live".into(),
        message: "started at login".into(),
        tiles: mvcore::hub::order(&ready, &cfg.wall.order, cfg.wall.max_tiles),
        address: mvcore::hub::lan_ip(),
        rtsp_port: cfg.ports.rtsp,
        watching: paths.iter().find(|p| p.name == "wall").map(|p| p.readers).unwrap_or(0),
        external: true,
        ..Default::default()
    }
}

// These ask the OS service manager or join a worker thread, which can take a moment: off the UI thread.

#[tauri::command]
async fn sender_status(app: tauri::AppHandle) -> mvcore::sender::Status {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || sender_view(&app.state::<mvcore::sender::Service>())).await.unwrap_or_default()
}

#[tauri::command]
fn sender_start(svc: tauri::State<'_, mvcore::sender::Service>) -> mvcore::sender::Status {
    svc.start();
    svc.status()
}

/// Stops sharing whoever started it: this app, or the login service (until the next login).
#[tauri::command]
async fn sender_stop(app: tauri::AppHandle) -> mvcore::sender::Status {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let svc = app.state::<mvcore::sender::Service>();
        svc.stop();
        if mvcore::service::running("send") {
            if let Err(e) = mvcore::service::stop("send") {
                return mvcore::sender::Status { state: "error".into(), message: e, ..svc.status() };
            }
        }
        sender_view(&svc)
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
async fn hub_status(app: tauri::AppHandle) -> mvcore::hub::Status {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || hub_view(&app.state::<mvcore::hub::Service>())).await.unwrap_or_default()
}

#[tauri::command]
fn hub_start(svc: tauri::State<'_, mvcore::hub::Service>) -> mvcore::hub::Status {
    svc.start();
    svc.status()
}

/// Stops the hub whoever started it: this app, or the login service (until the next login).
#[tauri::command]
async fn hub_stop(app: tauri::AppHandle) -> mvcore::hub::Status {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let svc = app.state::<mvcore::hub::Service>();
        svc.stop();
        if mvcore::service::running("hub") {
            if let Err(e) = mvcore::service::stop("hub") {
                return mvcore::hub::Status { state: "error".into(), message: e, ..svc.status() };
            }
        }
        hub_view(&svc)
    })
    .await
    .unwrap_or_default()
}

/// Port of the local MJPEG preview server (0 if it could not start).
struct PreviewPort(u16);

#[tauri::command]
fn preview_port(port: tauri::State<'_, PreviewPort>) -> u16 {
    port.0
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(mvcore::sender::Service::default())
        .manage(mvcore::hub::Service::default())
        .manage(PreviewPort(mvcore::preview::serve().unwrap_or(0)))
        .invoke_handler(tauri::generate_handler![platform, run_checks, sender_status, sender_start, sender_stop, hub_status, hub_start, hub_stop, preview_port])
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
