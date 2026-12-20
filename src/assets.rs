//! Serves the interface. Files in `ui\` and `locales\` next to untab.exe win;
//! the copies built into the executable are the fallback.

use std::{borrow::Cow, path::PathBuf};
use wry::http::{Request, Response};

macro_rules! built_in {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../", $path)) as &[u8])),*]
    };
}

const FILES: &[(&str, &[u8])] = built_in![
    "ui/home.html",
    "ui/home.css",
    "ui/home.js",
    "ui/titlebar.html",
    "ui/titlebar.css",
    "ui/titlebar.js",
    "ui/i18n.js",
    "ui/site.js",
    "locales/en.json",
];

/// Only names from `FILES` are ever read, so a request cannot leave the folder.
pub fn load(path: &str) -> Option<Cow<'static, [u8]>> {
    let (name, embedded) = FILES.iter().find(|(name, _)| *name == path)?;
    let on_disk = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .and_then(|dir| std::fs::read(dir.join(name)).ok());
    Some(on_disk.map_or(Cow::Borrowed(*embedded), Cow::Owned))
}

pub fn site_script() -> String {
    String::from_utf8_lossy(&load("ui/site.js").unwrap_or_default()).into_owned()
}

pub fn respond(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let mime = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    };
    let (status, body) = match load(path) {
        Some(body) => (200, body),
        None => (404, Cow::Borrowed(&b"not found"[..])),
    };
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'self'; img-src 'self' data:")
        .body(body)
        .unwrap()
}
