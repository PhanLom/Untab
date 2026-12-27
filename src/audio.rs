//! Shows an app under its own name in the Windows volume mixer.
//!
//! Sites play sound from a process of the browser engine, so Windows would
//! list every app as "Microsoft Edge WebView2". WebView2 has no setting for
//! that, but any program may name an audio session.

use crate::log;
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, Thread},
    time::Duration,
};
use webview2_com::{
    IsDocumentPlayingAudioChangedEventHandler, Microsoft::Web::WebView2::Win32::ICoreWebView2_8,
};
use windows::{
    core::{Interface, Result, BOOL, HSTRING},
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
            MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
        },
    },
};
use wry::{WebView, WebViewExtWindows};

struct Shared {
    name: Mutex<String>,
    playing: AtomicBool,
}

pub struct MixerName {
    shared: Arc<Shared>,
    worker: Thread,
}

impl MixerName {
    pub fn new(webview: &WebView, name: &str, icon: &Path) -> Result<MixerName> {
        let webview: ICoreWebView2_8 = webview.webview().cast()?;
        let mut browser = 0;
        unsafe { webview.BrowserProcessId(&mut browser)? };
        let shared =
            Arc::new(Shared { name: Mutex::new(name.into()), playing: AtomicBool::new(false) });
        let worker = {
            let (shared, icon) = (shared.clone(), HSTRING::from(icon));
            thread::spawn(move || work(&shared, browser, &icon)).thread().clone()
        };
        let mixer = MixerName { shared: shared.clone(), worker: worker.clone() };
        let changed = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(
            move |webview, _| {
                let mut playing = BOOL::default();
                if let Some(webview) = webview {
                    let webview: ICoreWebView2_8 = webview.cast()?;
                    unsafe { webview.IsDocumentPlayingAudio(&mut playing)? };
                }
                shared.playing.store(playing.as_bool(), Ordering::Relaxed);
                worker.unpark();
                Ok(())
            },
        ));
        let mut token = 0;
        unsafe { webview.add_IsDocumentPlayingAudioChanged(&changed, &mut token)? };
        Ok(mixer)
    }

    pub fn rename(&self, name: &str) {
        *self.shared.name.lock().unwrap_or_else(|error| error.into_inner()) = name.into();
        self.worker.unpark();
    }
}

/// Sleeps until the site makes a sound. The session appears a moment later,
/// and a new one does when another output device is chosen.
fn work(shared: &Shared, browser: u32, icon: &HSTRING) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut reported = false;
    loop {
        thread::park();
        for round in 0.. {
            if !shared.playing.load(Ordering::Relaxed) {
                break;
            }
            let name = shared.name.lock().unwrap_or_else(|error| error.into_inner()).clone();
            // Apps with a shared engine also share the session. The one that
            // started to play last gives it its name; later rounds must not
            // take it back.
            if let Err(error) = name_sessions(browser, &name.into(), icon, round < 3) {
                if !std::mem::replace(&mut reported, true) {
                    log::write(&format!("cannot name the sound: {error}"));
                }
            }
            let pause = [200, 800, 3000].get(round).copied().unwrap_or(10_000);
            thread::park_timeout(Duration::from_millis(pause));
        }
    }
}

fn name_sessions(browser: u32, name: &HSTRING, icon: &HSTRING, replace: bool) -> Result<()> {
    let parents = parents()?;
    let is_ours = |process| process == browser || parents.get(&process) == Some(&browser);
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for index in 0..devices.GetCount()? {
            let manager: IAudioSessionManager2 = devices.Item(index)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                if !session.GetProcessId().is_ok_and(is_ours) {
                    continue;
                }
                let current = session.GetDisplayName()?;
                let (is_empty, is_same) =
                    (current.as_wide().is_empty(), current.as_wide() == &name[..]);
                CoTaskMemFree(Some(current.as_ptr().cast()));
                if is_empty || (replace && !is_same) {
                    session.SetDisplayName(name, std::ptr::null())?;
                    session.SetIconPath(icon, std::ptr::null())?;
                }
            }
        }
    }
    Ok(())
}

/// The parent of every running process.
fn parents() -> Result<HashMap<u32, u32>> {
    let mut parents = HashMap::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = Process32FirstW(snapshot, &mut entry);
        while found.is_ok() {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            found = Process32NextW(snapshot, &mut entry);
        }
        let _ = CloseHandle(snapshot);
    }
    Ok(parents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_parents() {
        let mut child = std::process::Command::new("cmd").args(["/c", "pause"])
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null())
            .spawn().unwrap();
        assert_eq!(parents().unwrap().get(&child.id()), Some(&std::process::id()));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    /// Plays silence and names it. Skipped without a sound device, like in CI.
    #[test]
    fn names_a_session() {
        use windows::Win32::Media::Audio::{
            eConsole, IAudioClient, AUDCLNT_SHAREMODE_SHARED,
        };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let Ok(device) = devices.GetDefaultAudioEndpoint(eRender, eConsole) else {
                println!("no sound device");
                return;
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None).unwrap();
            client.Start().unwrap();

            let name_of_ours = || {
                let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None).unwrap();
                let sessions = manager.GetSessionEnumerator().unwrap();
                (0..sessions.GetCount().unwrap())
                    .map(|i| sessions.GetSession(i).unwrap().cast::<IAudioSessionControl2>().unwrap())
                    .find(|session| session.GetProcessId() == Ok(std::process::id()))
                    .map(|session| session.GetDisplayName().unwrap().to_string().unwrap())
            };
            let name = |text: &str, replace| {
                let icon = HSTRING::from(r"C:\icon.ico");
                name_sessions(std::process::id(), &text.into(), &icon, replace).unwrap();
                name_of_ours()
            };
            assert_eq!(name("First", false).as_deref(), Some("First"));
            assert_eq!(name("Second", false).as_deref(), Some("First"));
            assert_eq!(name("Second", true).as_deref(), Some("Second"));
        }
    }
}
