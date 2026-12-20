//! Windows and WebView2 calls that wry does not wrap.

use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, ContainsFullScreenElementChangedEventHandler,
};
use windows::{
    core::{w, BOOL, HSTRING},
    Win32::UI::{
        Shell::SetCurrentProcessExplicitAppUserModelID,
        WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
    },
};
use wry::{WebView, WebViewExtWindows};

pub fn error_box(message: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("Untab"), MB_OK | MB_ICONERROR);
    }
}

/// Gives every app its own taskbar button instead of one shared group.
pub fn set_taskbar_identity(id: &str) {
    let _ = unsafe {
        SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(format!("PhanLom.Untab.{id}")))
    };
}

/// Runs a script on behalf of a real click in the title bar. Plain script
/// injection has no user activation, and sites need it to open the USB and
/// serial device pickers.
pub fn run_as_user(webview: &WebView, script: &str) -> windows::core::Result<()> {
    let parameters =
        serde_json::json!({ "expression": script, "userGesture": true }).to_string();
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|result, _| {
        if let Err(error) = result {
            crate::log::write(&format!("title bar click failed: {error}"));
        }
        Ok(())
    }));
    unsafe {
        webview.webview().CallDevToolsProtocolMethod(
            w!("Runtime.evaluate"),
            &HSTRING::from(parameters),
            &done,
        )
    }
}

/// Reports when the site enters or leaves fullscreen (a video, for example).
pub fn on_fullscreen(
    webview: &WebView,
    callback: impl Fn(bool) + 'static,
) -> windows::core::Result<()> {
    let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
        if let Some(sender) = sender {
            let mut fullscreen = BOOL::default();
            unsafe { sender.ContainsFullScreenElement(&mut fullscreen)? };
            callback(fullscreen.as_bool());
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe { webview.webview().add_ContainsFullScreenElementChanged(&handler, &mut token) }
}

/// Keeps browser popups (device pickers, menus) attached to a moved window.
pub fn window_moved(webview: &WebView) {
    let _ = unsafe { webview.controller().NotifyParentWindowPositionChanged() };
}
