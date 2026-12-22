//! Finds new versions of Untab in its GitHub releases and installs them.

use crate::{
    config::{self, Settings},
    fetch, install, instance, log, manager, shell,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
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

/// The manager found a new version, which goes in when its window closes.
static WAITING: AtomicBool = AtomicBool::new(false);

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

/// What the manager should show, if there is a new version.
pub fn check() -> io::Result<Option<Value>> {
    let release = latest()?;
    if !is_newer(&release, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let Some(version) = parse_version(&release.name) else { return Ok(None) };
    let version = version.map(|part| part.to_string()).join(".");
    log::write(&format!("update available: {version}"));
    WAITING.store(true, Ordering::Relaxed);
    Ok(Some(json!({ "type": "update", "version": version, "install": is_installed() })))
}

/// Somebody else is installing Untab right now.
pub fn forget() {
    WAITING.store(false, Ordering::Relaxed);
}

/// Called after the manager's window has closed.
pub fn finish() {
    if WAITING.load(Ordering::Relaxed) && is_installed() {
        report(install_quietly());
    }
}

/// Keeps Untab up to date for people who only ever open their apps.
pub fn watch() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            report(daily_check());
            std::thread::sleep(HOUR);
        }
    });
}

fn report(result: io::Result<()>) {
    if let Err(error) = result {
        log::write(&format!("cannot update: {error}"));
    }
}

fn is_recent(stamp: &Path) -> bool {
    let changed = fs::metadata(stamp).and_then(|file| file.modified()).ok();
    changed.and_then(|time| time.elapsed().ok()).is_some_and(|age| age < 20 * HOUR)
}

fn daily_check() -> io::Result<()> {
    let stamp = config::data_dir().join("last-update-check");
    if !Settings::load().updates || instance::is_running(manager::ID) || is_recent(&stamp) {
        return Ok(());
    }
    // An app may be older than the installed Untab until it is started again,
    // so its own version says nothing.
    let installed = shell::read_registry(INSTALLED, "InstallLocation")
        .filter(|folder| Path::new(folder).join("uninstall.exe").exists())
        .and_then(|_| shell::read_registry(INSTALLED, "DisplayVersion"));
    let Some(installed) = installed else { return Ok(()) };
    // Several apps may start together; one of them is enough.
    let Some(_lock) = instance::lock("UpdateCheck") else { return Ok(()) };
    if is_recent(&stamp) {
        return Ok(());
    }
    fs::write(&stamp, "")?;
    if is_newer(&latest()?, &installed) { install_quietly() } else { Ok(()) }
}

/// Installs without opening Untab, but never while somebody is using it or
/// while Windows is shutting down and could stop the installer halfway.
fn install_quietly() -> io::Result<()> {
    if !Settings::load().updates {
        return Ok(());
    }
    let setup = download()?;
    if instance::is_running(manager::ID) || shell::is_shutting_down() {
        return Ok(());
    }
    Command::new(setup).arg("/S").spawn().map(drop)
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

/// Fetches the installer and makes sure it is the published one.
fn download() -> io::Result<PathBuf> {
    let release = latest()?;
    let (url, expected) = setup_of(&release)?;
    let setup = fetch::get(url, MAX_SETUP)?.body;
    if !sha256(&setup)?.eq_ignore_ascii_case(expected) {
        return Err(io::Error::other("the download is damaged"));
    }
    // The trash is emptied the next time the manager starts.
    fs::create_dir_all(install::trash())?;
    let path = install::trash().join(format!("{}-{SETUP}", std::process::id()));
    fs::write(&path, setup)?;
    log::write(&format!("installing {}", release.name));
    Ok(path)
}

/// Starts the installer. It closes this manager, replaces the program and
/// opens it again; apps keep running.
pub fn install() -> io::Result<()> {
    Command::new(download()?).args(["/S", "/RELAUNCH"]).spawn().map(drop)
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
