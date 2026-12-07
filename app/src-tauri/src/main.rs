// No console window behind the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `multiview-app doctor --role sender` runs the checks headless, as docs/SPEC.md expects.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("doctor") => std::process::exit(multiview_app_lib::mvcore::doctor::cli(&args[2..])),
        Some("send") => std::process::exit(multiview_app_lib::mvcore::sender::cli()),
        Some("hub") => std::process::exit(multiview_app_lib::mvcore::hub::cli()),
        // Debug helper: serve MJPEG previews on a free port until killed.
        Some("preview") => {
            let port = multiview_app_lib::mvcore::preview::serve().expect("preview server");
            println!("http://127.0.0.1:{port}/preview?src=<rtsp url>");
            loop {
                std::thread::park();
            }
        }
        _ => {}
    }
    multiview_app_lib::run()
}
