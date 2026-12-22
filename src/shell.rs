//! Shortcuts, registry entries and other Windows shell integration.

use std::{io, path::{Path, PathBuf}};
use windows::{
    core::{w, Interface, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, PROPERTYKEY, WIN32_ERROR},
        Globalization::{GetUserDefaultGeoName, GetUserDefaultUILanguage},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile,
                StructuredStorage::PROPVARIANT, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            Registry::{
                RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER,
                REG_DWORD, REG_SZ, RRF_RT_REG_SZ,
            },
        },
        UI::{
            Shell::{
                FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW,
                PropertiesSystem::IPropertyStore, SHChangeNotify, SHGetKnownFolderPath,
                SetCurrentProcessExplicitAppUserModelID, ShellExecuteW, ShellLink,
                KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
            },
            WindowsAndMessaging::{
                GetSystemMetrics, MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONERROR,
                MB_ICONQUESTION, MB_OK, MB_YESNO, SM_SHUTTINGDOWN, SW_SHOWNORMAL,
            },
        },
    },
};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// System.AppUserModel.ID
const APP_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};

/// What Windows groups taskbar buttons by. Shortcut and window must agree,
/// or a pinned app gets a second button when it runs.
pub fn identity(id: &str) -> String {
    format!("PhanLom.Untab.{id}")
}

pub fn set_process_identity(id: &str) {
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(identity(id))) };
}

pub fn error_box(message: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("Untab"), MB_OK | MB_ICONERROR);
    }
}

pub fn confirm(title: &str, message: &str) -> bool {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from(title),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}

/// The language to start in. English where Windows is in English; Ukrainian
/// where Windows is in Ukrainian, or in a language Untab lacks but in Ukraine.
pub fn language() -> &'static str {
    const ENGLISH: u16 = 0x09;
    const UKRAINIAN: u16 = 0x22;
    let mut region = [0u16; 16];
    // The low ten bits are the language, the rest is its variety.
    let language = unsafe {
        GetUserDefaultGeoName(&mut region);
        GetUserDefaultUILanguage()
    } & 0x3FF;
    let in_ukraine = region.starts_with(&['U' as u16, 'A' as u16, 0]);
    if language == UKRAINIAN || (in_ukraine && language != ENGLISH) { "uk" } else { "en" }
}

/// Opens a folder in Explorer or a web address in the default browser.
pub fn open(target: &HSTRING) {
    unsafe {
        ShellExecuteW(None, w!("open"), target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let folder = path.to_string().map(PathBuf::from).map_err(io::Error::other);
        CoTaskMemFree(Some(path.0.cast()));
        folder
    }
}

pub fn desktop() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_Desktop)
}

pub fn start_menu() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_Programs)
}

pub fn create_shortcut(
    link: &Path,
    target: &Path,
    icon: &Path,
    id: &str,
    description: &str,
) -> io::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.SetPath(&HSTRING::from(target))?;
        shortcut.SetIconLocation(&HSTRING::from(icon), 0)?;
        shortcut.SetDescription(&HSTRING::from(description))?;
        if let Some(folder) = target.parent() {
            shortcut.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        let properties: IPropertyStore = shortcut.cast()?;
        properties.SetValue(&APP_ID, &PROPVARIANT::from(identity(id).as_str()))?;
        properties.Commit()?;
        shortcut.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)?;
    }
    Ok(())
}

/// Makes Explorer pick up new icons without a restart.
pub fn icons_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

fn check(result: WIN32_ERROR) -> io::Result<()> {
    if result == ERROR_SUCCESS || result == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result.0 as i32))
    }
}

/// A text value of the current user. Longer ones than a path are ignored.
pub fn read_registry(key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let length = text.iter().position(|unit| *unit == 0)?;
    (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..length]))
}

pub fn is_shutting_down() -> bool {
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

fn set_text(key: &str, name: &str, value: &str) -> io::Result<()> {
    let value = HSTRING::from(value);
    let size = (value.len() as u32 + 1) * 2;
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size,
        )
    })
}

fn set_number(key: &str, name: &str, value: u32) -> io::Result<()> {
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_DWORD.0,
            Some((&raw const value).cast()),
            4,
        )
    })
}

/// Adds the app to Settings > Apps > Installed apps.
pub fn register(id: &str, name: &str, exe: &Path, icon: &Path) -> io::Result<()> {
    let key = format!(r"{UNINSTALL}\{}", identity(id));
    let path = exe.display();
    let folder = exe.parent().unwrap_or(exe).display();
    set_text(&key, "DisplayName", name)?;
    set_text(&key, "DisplayIcon", &icon.display().to_string())?;
    set_text(&key, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    set_text(&key, "Publisher", "Untab")?;
    set_text(&key, "InstallLocation", &folder.to_string())?;
    set_text(&key, "UninstallString", &format!("\"{path}\" --uninstall"))?;
    set_number(&key, "NoModify", 1)?;
    set_number(&key, "NoRepair", 1)
}

pub fn unregister(id: &str) -> io::Result<()> {
    let key = format!(r"{UNINSTALL}\{}", identity(id));
    check(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) })
}

/// Starts the app when the user signs in, or stops doing so.
pub fn set_autostart(id: &str, exe: Option<&Path>) -> io::Result<()> {
    match exe {
        Some(exe) => set_text(RUN, &identity(id), &format!("\"{}\" --background", exe.display())),
        None => check(unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(identity(id)))
        }),
    }
}
