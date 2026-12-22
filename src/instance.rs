//! Finds and talks to a running app, so that a second start shows the window
//! that is already there.

use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, WPARAM},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW,
            RegisterWindowMessageW, MSG,
        },
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Show = 1,
    Quit = 2,
    /// The manager changed the settings on disk.
    Reload = 3,
}

pub fn window_class(id: &str) -> String {
    format!("Untab.{id}")
}

fn message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("PhanLom.Untab.Request")) }
}

fn window(id: &str) -> Option<HWND> {
    unsafe { FindWindowW(&HSTRING::from(window_class(id)), PCWSTR::null()).ok() }
        .filter(|window| !window.is_invalid())
}

pub fn is_running(id: &str) -> bool {
    window(id).is_some()
}

/// Returns `false` if the app is not running.
pub fn send(id: &str, request: Request) -> bool {
    let Some(window) = window(id) else { return false };
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let _ = AllowSetForegroundWindow(process);
        PostMessageW(Some(window), message(), WPARAM(request as usize), LPARAM(0)).is_ok()
    }
}

/// Recognizes a request in the event loop's raw messages.
pub fn decode(raw: *const std::ffi::c_void) -> Option<Request> {
    let raw = unsafe { &*raw.cast::<MSG>() };
    if raw.message != message() {
        return None;
    }
    [Request::Show, Request::Quit, Request::Reload]
        .into_iter()
        .find(|request| *request as usize == raw.wParam.0)
}

/// Released when dropped, so that a restarted app can take it over.
pub struct Lock(HANDLE);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `None` when another process already runs this app.
pub fn lock(id: &str) -> Option<Lock> {
    unsafe {
        let name = HSTRING::from(format!(r"Local\{}", window_class(id)));
        let handle = CreateMutexW(None, false, &name).ok()?;
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let lock = Lock(handle);
        (!exists).then_some(lock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_instance() {
        let first = lock("test");
        assert!(first.is_some());
        assert!(lock("test").is_none());
        assert!(lock("test-2").is_some());
        drop(first);
        assert!(lock("test").is_some());
        assert!(!is_running("test") && !send("test", Request::Show));
    }
}
