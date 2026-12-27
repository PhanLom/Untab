//! Finds new versions of Untab in its GitHub releases and installs them in the
//! background, while Untab and the apps stay open.

use crate::{
    config::{self, Settings},
    fetch, install, instance, log, shell,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

/// For people: the newest release with its notes.
pub const PAGE: &str = "https://github.com/PhanLom/Untab/releases/latest";
const LATEST: &str = "https://api.github.com/repos/PhanLom/Untab/releases/latest";
const FILES: &str = "https://github.com/PhanLom/Untab/releases/download/";
const SETUP: &str = "Untab-Setup.exe";
const MAX_SETUP: usize = 64 << 20;
/// Where the installer describes the installed version.
const INSTALLED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PhanLom.Untab";
const HOUR: Duration = Duration::from_secs(60 * 60);

/// What the manager should show about a new version, see `Step`.
static NEWS: Mutex<Option<(String, Step)>> = Mutex::new(None);
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
static RESTART: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    /// This copy was never installed, so people have to replace it themselves.
    Download,
    /// Automatic updates are off, or the last attempt failed.
    Available,
    Installing,
    /// Already on disk; this window still runs the version before it.
    Ready,
}

type Version = [u32; 3];

#[derive(Deserialize)]
struct Release {
    /// "Untab 0.2.5"
    name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// "sha256:..."
    #[serde(default)]
    digest: Option<String>,
}

fn parse_version(text: &str) -> Option<Version> {
    let numbers: Option<Vec<u32>> =
        text.split_whitespace().last()?.split('.').map(|part| part.parse().ok()).collect();
    numbers?.try_into().ok()
}

fn is_newer(release: &Release, than: &str) -> bool {
    parse_version(&release.name) > parse_version(than)
}

fn latest() -> io::Result<Release> {
    let response = fetch::get(LATEST, 1 << 20)?;
    Ok(serde_json::from_slice(&response.body)?)
}

/// Only the installer leaves this file next to the program.
fn is_installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

pub fn news() -> Value {
    match &*guard(&NEWS) {
        Some((version, step)) => json!({ "version": version, "step": step }),
        None => Value::Null,
    }
}

/// The version that the next start of Untab will have. This process may be
/// older: programs are replaced while they run.
fn installed() -> Option<(PathBuf, String)> {
    let folder = PathBuf::from(shell::read_registry(INSTALLED, "InstallLocation")?);
    let version = shell::read_registry(INSTALLED, "DisplayVersion")?;
    folder.join("uninstall.exe").exists().then(|| (folder.join("untab.exe"), version))
}

fn stamp() -> PathBuf {
    config::data_dir().join("last-update-check")
}

/// When GitHub last answered, in milliseconds for JavaScript.
pub fn last_check() -> Option<u64> {
    let time = fs::metadata(stamp()).and_then(|file| file.modified()).ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

/// Without a connection there is no stamp, so the next try is an hour away
/// and not a day.
pub fn is_due() -> bool {
    let changed = fs::metadata(stamp()).and_then(|file| file.modified()).ok();
    let recent = changed.and_then(|time| time.elapsed().ok()).is_some_and(|age| age < 20 * HOUR);
    Settings::load().updates && !recent
}

fn ask_github() -> io::Result<Release> {
    let release = latest()?;
    fs::create_dir_all(config::data_dir())?;
    fs::write(stamp(), "")?;
    Ok(release)
}

/// For the manager: looks for a new version and installs it, if that is
/// allowed. `changed` is called whenever there is something new to show.
pub fn look(changed: &dyn Fn()) -> io::Result<()> {
    let _guard = guard(&ONE_AT_A_TIME);
    let tell = |news: Option<(String, Step)>| {
        *guard(&NEWS) = news;
        changed();
    };
    let own = env!("CARGO_PKG_VERSION");
    let release = ask_github()?;
    if !is_newer(&release, own) {
        tell(None);
        return Ok(());
    }
    let Some(version) = parse_version(&release.name) else { return Ok(()) };
    let version = version.map(|part| part.to_string()).join(".");
    if !is_installed() {
        tell(Some((version, Step::Download)));
    } else if installed().is_some_and(|(_, installed)| !is_newer(&release, &installed)) {
        tell(Some((version, Step::Ready)));
    } else if !Settings::load().updates {
        tell(Some((version, Step::Available)));
    } else {
        tell(Some((version.clone(), Step::Installing)));
        let result = apply(&release);
        tell(Some((version, if result.is_ok() { Step::Ready } else { Step::Available })));
        return result;
    }
    Ok(())
}

/// For the button in the manager.
pub fn install() -> io::Result<()> {
    let _guard = guard(&ONE_AT_A_TIME);
    apply(&latest()?)
}

/// Keeps Untab up to date for people who only ever open their apps.
pub fn watch() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            if is_due() && installed().is_some() {
                if let Err(error) = ask_github().and_then(|release| apply(&release)) {
                    log::write(&format!("cannot update: {error}"));
                }
            }
            std::thread::sleep(HOUR);
        }
    });
}

/// Open the installed version once this window has closed.
pub fn restart_after_close() {
    RESTART.store(true, Ordering::Relaxed);
}

/// Called after the window has closed.
pub fn finish() -> io::Result<()> {
    if !RESTART.load(Ordering::Relaxed) {
        return Ok(());
    }
    let exe = installed().map_or_else(std::env::current_exe, |(exe, _)| Ok(exe))?;
    // The old engine needs a moment to let go of its files.
    std::thread::sleep(Duration::from_millis(500));
    Command::new(exe).spawn().map(drop)
}

pub fn sha256(bytes: &[u8]) -> io::Result<String> {
    let mut hash = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) }
        .ok()
        .map_err(io::Error::from)?;
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The installer's address and expected hash. Anything unexpected is refused:
/// this file is going to be run.
fn setup_of(release: &Release) -> io::Result<(&str, &str)> {
    let asset = release.assets.iter().find(|asset| asset.name == SETUP);
    asset
        .filter(|asset| asset.browser_download_url.starts_with(FILES))
        .and_then(|asset| {
            let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
            (hash.len() == 64).then_some((asset.browser_download_url.as_str(), hash))
        })
        .ok_or_else(|| io::Error::other("the release has no installer that can be verified"))
}

/// Several apps and the manager may find the same version at the same time.
fn wait_for_turn() -> io::Result<instance::Lock> {
    let start = Instant::now();
    loop {
        if let Some(lock) = instance::lock("Update") {
            return Ok(lock);
        }
        if start.elapsed() > Duration::from_secs(90) {
            return Err(io::Error::other("another update is still running"));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Installs the release without closing anything: running programs are moved
/// aside, and whatever starts next is the new version.
fn apply(release: &Release) -> io::Result<()> {
    let is_done = || installed().is_some_and(|(_, version)| !is_newer(release, &version));
    let _lock = wait_for_turn()?;
    if is_done() {
        return Ok(());
    }
    let (url, expected) = setup_of(release)?;
    let bytes = fetch::get(url, MAX_SETUP)?.body;
    if !sha256(&bytes)?.eq_ignore_ascii_case(expected) {
        return Err(io::Error::other("the download is damaged"));
    }
    if shell::is_shutting_down() {
        return Err(io::Error::other("Windows is shutting down"));
    }
    fs::create_dir_all(install::trash())?;
    let setup = install::trash().join(format!("{}-{SETUP}", std::process::id()));
    fs::write(&setup, bytes)?;
    log::write(&format!("installing {}", release.name));
    let status = Command::new(&setup).arg("/S").status();
    let _ = fs::remove_file(&setup);
    if status?.success() && is_done() {
        log::write(&format!("installed {}", release.name));
        Ok(())
    } else {
        Err(io::Error::other("the installer could not replace Untab"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(name: &str, url: &str, digest: Value) -> Release {
        serde_json::from_value(json!({
            "name": name, "tag_name": "release-9",
            "assets": [
                { "name": "untab.exe", "browser_download_url": "x" },
                { "name": SETUP, "browser_download_url": url, "digest": digest },
            ],
        }))
        .unwrap()
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("Untab 0.2.10"), Some([0, 2, 10]));
        assert!(parse_version("Untab 0.2.10") > parse_version("0.2.9"));
        for bad in ["", "Untab", "Untab 0.2", "Untab 0.2.x", "0.2.3.4"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
        assert!(is_newer(&release("Untab 0.2.10", "", Value::Null), "0.2.9"));
        assert!(!is_newer(&release("Untab 0.2.9", "", Value::Null), "0.2.9"));
        assert!(!is_newer(&release("Something else", "", Value::Null), "0.2.9"));
    }

    #[test]
    fn only_verifiable_installers() {
        let hash = "a".repeat(64);
        let good = format!("{FILES}release-9/{SETUP}");
        let digest = json!(format!("sha256:{hash}"));
        assert_eq!(setup_of(&release("", &good, digest.clone())).unwrap(), (good.as_str(), hash.as_str()));
        assert!(setup_of(&release("", &good, Value::Null)).is_err());
        assert!(setup_of(&release("", &good, json!("sha256:12"))).is_err());
        assert!(setup_of(&release("", "https://example.com/Untab-Setup.exe", digest)).is_err());
        assert_eq!(
            sha256(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        );
    }
}
