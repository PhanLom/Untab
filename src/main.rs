#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("Untab targets Windows (WebView2).");

mod app;
mod assets;
mod config;
mod fetch;
mod frame;
mod icon;
mod install;
mod instance;
mod log;
mod manager;
mod shell;
mod site;
mod update;

use frame::Outcome;
use std::{path::Path, process::Command, time::{Duration, SystemTime, UNIX_EPOCH}};

/// Where the WebView2 Runtime can be downloaded from.
const RUNTIME: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// untab.exe is the manager. Its copy inside `apps\<id>` is that app.
fn app_id() -> Option<String> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let folder = exe.parent()?;
    let apps = config::apps_dir().canonicalize().ok()?;
    (folder.parent()? == apps).then(|| folder.file_name()?.to_str().map(String::from))?
}

fn uninstall(id: &str) -> std::io::Result<()> {
    let app = config::App::load(id)?;
    let t = assets::texts();
    let question = t["uninstall.question"].replace("{name}", &app.name);
    if shell::confirm(&app.name, &question) {
        // Windows will not delete the folder a program was started in.
        let _ = std::env::set_current_dir(std::env::temp_dir());
        install::remove(id)?;
    }
    Ok(())
}

fn remove_everything() {
    instance::send(manager::ID, instance::Request::Quit);
    for app in config::App::list() {
        if let Err(error) = install::remove(&app.id) {
            log::write(&format!("{}: {error}", app.id));
        }
    }
    let _ = std::fs::remove_dir_all(config::data_dir());
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| arguments.iter().any(|argument| argument == flag);
    let id = app_id();

    match (&id, arguments.first().map(String::as_str)) {
        (Some(id), _) if has("--uninstall") => return Ok(uninstall(id)?),
        // These are for the installer.
        (None, Some("--quit")) => {
            instance::send(manager::ID, instance::Request::Quit);
            return Ok(());
        }
        (None, Some("--refresh")) => {
            if !instance::is_running(manager::ID) {
                manager::refresh()?;
            }
            return Ok(());
        }
        (None, Some("--remove-everything")) => {
            remove_everything();
            return Ok(());
        }
        _ => {}
    }

    let window = id.as_deref().unwrap_or(manager::ID);
    let Some(lock) = instance::lock(window) else {
        instance::send(window, instance::Request::Show);
        return Ok(());
    };
    if wry::webview_version().is_err() {
        if shell::confirm("Untab", &assets::texts()["runtime.missing"]) {
            shell::open(&RUNTIME.into());
        }
        return Ok(());
    }
    let outcome = match id {
        Some(id) => app::run(config::App::load(&id)?, has("--background"))?,
        None => manager::run()?,
    };
    drop(lock);
    match outcome {
        Outcome::Restart { hidden } => restart(hidden)?,
        // Only ever does something in the manager.
        Outcome::Closed => update::finish(),
    }
    Ok(())
}

/// Replaces a process whose browser engine died. Gives up if that happened
/// moments ago as well, or it could go on forever.
fn restart(hidden: bool) -> Result<(), Box<dyn std::error::Error>> {
    const LAST: &str = "UNTAB_LAST_RESTART";
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let last: u64 = std::env::var(LAST).ok().and_then(|time| time.parse().ok()).unwrap_or(0);
    if now.saturating_sub(last) < 60 {
        return Err(assets::texts()["crash.engine"].clone().into());
    }
    // The dying engine needs a moment to let go of its files.
    std::thread::sleep(Duration::from_millis(700));
    log::write("restarting after an engine crash");
    Command::new(std::env::current_exe()?)
        .args(hidden.then_some("--background"))
        .env(LAST, now.to_string())
        .spawn()?;
    Ok(())
}

fn main() {
    log::install_panic_hook();
    if let Err(error) = run() {
        let exe = std::env::current_exe().unwrap_or_default();
        let name = exe.file_stem().unwrap_or(Path::new("Untab").as_os_str()).to_string_lossy();
        log::write(&format!("{name}: {error}"));
        shell::error_box(&format!("{name}: {error}"));
    }
}
