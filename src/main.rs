#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("Untab targets Windows (WebView2).");

mod assets;
mod config;
mod log;
mod platform;
mod window;

fn main() {
    log::install_panic_hook();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [] => window::Mode::Home,
        [flag, id] if flag == "--app" => match config::App::load(id) {
            Ok(app) => window::Mode::Site(app),
            Err(error) => return platform::error_box(&format!("Cannot open \"{id}\": {error}")),
        },
        _ => return platform::error_box("Usage: untab.exe [--app <id>]"),
    };

    if let Err(error) = window::run(mode) {
        log::write(&format!("fatal: {error}"));
        platform::error_box(&format!("Untab could not start: {error}"));
    }
}
