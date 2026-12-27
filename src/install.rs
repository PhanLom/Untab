//! Turns an app definition into a program Windows knows about, and back.

use crate::{
    config::{self, App, Engine},
    instance, log, shell,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

/// Only needed by builds that do not link the WebView2 loader statically.
const LOADER: &str = "WebView2Loader.dll";

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Identifies the running program, so app programs made by another build are
/// recognized and replaced.
pub static BUILD: LazyLock<String> = LazyLock::new(|| {
    let bytes = std::env::current_exe().and_then(fs::read).unwrap_or_default();
    let hash = bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    format!("{}-{hash:016x}", env!("CARGO_PKG_VERSION"))
});

pub fn trash() -> PathBuf {
    config::data_dir().join("trash")
}

/// Windows cannot delete a running program, but it can move it. The trash is
/// emptied the next time the manager starts.
fn discard(path: &Path) -> io::Result<()> {
    if !path.exists() || fs::remove_file(path).is_ok() {
        return Ok(());
    }
    fs::create_dir_all(trash())?;
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    fs::rename(path, trash().join(format!("{unique}-{}", std::process::id())))
}

/// `Name.lnk`, or `Name (2).lnk` if something else already has that name.
fn free_link(folder: &Path, name: &str, ours: &[PathBuf]) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => folder.join(format!("{name}.lnk")),
            n => folder.join(format!("{name} ({n}).lnk")),
        })
        .find(|link| ours.contains(link) || !link.exists())
        .unwrap()
}

fn install_shortcuts(app: &mut App) -> io::Result<()> {
    let name = config::file_name(&app.name);
    let mut folders = vec![shell::start_menu()?];
    if app.desktop {
        folders.push(shell::desktop()?);
    }
    let old = std::mem::take(&mut app.shortcuts);
    for folder in &folders {
        let link = free_link(folder, &name, &old);
        let (exe, icon) = (app.exe_path(), app.dir().join("icon.ico"));
        shell::create_shortcut(&link, &exe, &icon, &app.id, &config::host_of(&app.url))?;
        app.shortcuts.push(link);
    }
    for link in old.iter().filter(|link| !app.shortcuts.contains(link)) {
        let _ = fs::remove_file(link);
    }
    Ok(())
}

/// Creates or refreshes everything outside `app.json`. Safe to repeat, and
/// works while the app is running.
pub fn install(id: &str) -> io::Result<App> {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|error| error.into_inner());
    let mut app = App::load(id)?;
    let icon = app.dir().join("icon.ico");
    if !icon.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the app has no icon"));
    }
    let source = std::env::current_exe()?;

    let old_exe = (!app.exe.is_empty()).then(|| app.exe_path());
    app.exe = format!("{}.exe", config::file_name(&app.name));
    let target = app.exe_path();
    // Byte for byte the same program as untab.exe. A copy with its own icon
    // and name inside would be a file nobody has seen before, on every
    // computer: antivirus software distrusts those, and changing the file
    // breaks a signature. The icon comes from the shortcut and the window.
    if fs::read(&target).ok() != Some(fs::read(&source)?) {
        let fresh = app.dir().join(format!("new-{}.tmp", std::process::id()));
        fs::copy(&source, &fresh)?;
        discard(&target)?;
        fs::rename(&fresh, &target)?;
    }
    if let Some(old) = old_exe.filter(|old| *old != target) {
        discard(&old)?;
    }
    let loader = source.with_file_name(LOADER);
    if loader.exists() && !app.dir().join(LOADER).exists() {
        fs::copy(loader, app.dir().join(LOADER))?;
    }

    for (name, hint) in [
        ("custom.css", "/* Styles added to the site. Reopen the app to see changes. */\n"),
        ("custom.js", "// Runs on every page before the site's own scripts. Reopen the app to see changes.\n"),
    ] {
        if !app.dir().join(name).exists() {
            fs::write(app.dir().join(name), hint)?;
        }
    }

    install_shortcuts(&mut app)?;
    shell::register(id, &app.name, &target, &icon)?;
    shell::set_autostart(id, app.autostart.then_some(target.as_path()))?;
    shell::icons_changed();

    let (exe, shortcuts) = (app.exe, app.shortcuts);
    App::update(id, |app| {
        app.exe = exe;
        app.shortcuts = shortcuts;
        app.build = BUILD.clone();
    })
}

fn wait_until_closed(id: &str) -> io::Result<()> {
    let start = Instant::now();
    instance::send(id, instance::Request::Quit);
    while instance::is_running(id) {
        if start.elapsed() > Duration::from_secs(10) {
            return Err(io::Error::other("the app is still running"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// The browser process lets go of its files a moment after the window closes.
fn delete_folder(path: &Path) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match fs::remove_dir_all(path) {
            Err(error) if path.exists() => {
                if start.elapsed() > Duration::from_secs(8) {
                    return Err(error);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            _ => return Ok(()),
        }
    }
}

/// Removes the app with its logins. May run from inside the app's own program.
pub fn remove(id: &str) -> io::Result<()> {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|error| error.into_inner());
    let app = App::load(id)?;
    wait_until_closed(id)?;
    for link in &app.shortcuts {
        let _ = fs::remove_file(link);
    }
    shell::set_autostart(id, None)?;
    shell::unregister(id)?;

    // Without its definition the folder no longer counts as an app; if files
    // are still in use below, `clean_up` finishes the job later.
    fs::remove_file(app.dir().join("app.json"))?;
    if !app.exe.is_empty() {
        let _ = discard(&app.exe_path());
    }
    let _ = discard(&app.dir().join(LOADER));
    if let Err(error) = delete_folder(&app.dir()) {
        log::write(&format!("{id}: some files are still in use: {error}"));
    }
    if app.engine == Engine::Shared {
        let _ = delete_folder(&config::shared_profiles().join("EBWebView").join(id));
    }
    Ok(())
}

/// Finishes interrupted removals. Called when the manager starts.
pub fn clean_up() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|error| error.into_inner());
    let _ = fs::remove_dir_all(trash());
    // Programs that were still running when an update replaced them.
    let folder = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    for entry in folder.and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("untab-") && name.ends_with(".old") {
            let _ = fs::remove_file(entry.path());
        }
    }
    for entry in fs::read_dir(config::apps_dir()).into_iter().flatten().flatten() {
        if !entry.path().join("app.json").exists() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    let profiles = config::shared_profiles().join("EBWebView");
    for entry in fs::read_dir(profiles).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("app") && !config::apps_dir().join(&name).exists() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Close, Draft, Links};

    /// Touches the real Start menu, desktop and registry of the current user,
    /// and cleans up after itself: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn install_rename_remove() {
        let root = std::env::temp_dir().join(format!("untab-test-{}", std::process::id()));
        std::env::set_var("LOCALAPPDATA", &root);
        let mut draft = Draft {
            name: "Untab тест: 1".into(),
            url: "example.com".into(),
            engine: Engine::Shared,
            close: Close::Tray,
            links: Links::Here,
            desktop: true,
            autostart: true,
        };
        let app = App::create(&draft).unwrap();
        let id = app.id.clone();
        assert!(install(&id).is_err(), "an icon is required");
        fs::write(app.dir().join("icon.ico"), crate::icon::tests::sample().ico()).unwrap();

        // Somebody else's shortcut with the same name must survive.
        let foreign = shell::start_menu().unwrap().join("Untab тест 1.lnk");
        fs::write(&foreign, "not ours").unwrap();

        let app = install(&id).unwrap();
        let first_exe = app.exe_path();
        assert_eq!(app.exe, "Untab тест 1.exe");
        let program = fs::read(std::env::current_exe().unwrap()).unwrap();
        assert!(fs::read(&first_exe).unwrap() == program, "the copy must stay unmodified");
        assert_eq!(app.shortcuts.len(), 2);
        assert!(app.shortcuts[0].ends_with("Untab тест 1 (2).lnk"));
        assert!(app.shortcuts.iter().all(|link| link.exists()));
        assert_eq!(app.build, *BUILD);
        if let Some(copy) = std::env::var_os("UNTAB_TEST_OUTPUT") {
            fs::copy(&app.shortcuts[0], Path::new(&copy).join("shortcut.lnk")).unwrap();
        }
        // Repeating changes nothing.
        assert_eq!(install(&id).unwrap().shortcuts, app.shortcuts);

        draft.name = "Renamed".into();
        draft.desktop = false;
        App::update(&id, |app| app.apply(&draft).unwrap()).unwrap();
        // The program is replaced even while something has it open for reading.
        let renamed = install(&id).unwrap();
        assert!(!first_exe.exists() && renamed.exe_path().exists());
        assert_eq!(renamed.shortcuts.len(), 1);
        assert!(app.shortcuts.iter().all(|link| !link.exists()));

        remove(&id).unwrap();
        assert!(!app.dir().exists() && !renamed.shortcuts[0].exists());
        assert!(foreign.exists());
        fs::remove_file(foreign).unwrap();
        clean_up();
        fs::remove_dir_all(root).unwrap();
    }
}
