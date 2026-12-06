// No console window behind the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `multiview-app doctor --role sender` runs the checks headless, as docs/SPEC.md expects.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("doctor") {
        std::process::exit(multiview_app_lib::mvcore::doctor::cli(&args[2..]));
    }
    multiview_app_lib::run()
}
