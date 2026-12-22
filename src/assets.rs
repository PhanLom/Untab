//! Serves the interface. A file of the same name in `%LOCALAPPDATA%\Untab`
//! replaces the one built into the program.

use crate::{
    config::{self, App, Settings},
    log, shell,
    update::sha256,
};
use serde_json::{json, Value};
use std::{borrow::Cow, collections::BTreeMap, fs, io};
use wry::http::{Request, Response};

macro_rules! built_in {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../", $path)) as &[u8])),*]
    };
}

const FILES: &[(&str, &[u8])] = built_in![
    "ui/base.css",
    "ui/base.js",
    "ui/manager.html",
    "ui/manager.css",
    "ui/manager.js",
    "ui/titlebar.html",
    "ui/titlebar.css",
    "ui/titlebar.js",
    "ui/site.js",
    "locales/en.json",
    "locales/uk.json",
];

/// Only names from `FILES` are ever read, so a request cannot leave the folder.
fn load(path: &str) -> Option<Cow<'static, [u8]>> {
    let (name, embedded) = FILES.iter().find(|(name, _)| *name == path)?;
    Some(fs::read(config::data_dir().join(name)).map_or(Cow::Borrowed(*embedded), Cow::Owned))
}

/// Copies `ui` or `locales` to disk for editing; existing files are kept.
pub fn export(folder: &str) -> io::Result<()> {
    let mut originals = originals();
    for (name, bytes) in FILES.iter().filter(|(name, _)| name.starts_with(folder)) {
        let path = config::data_dir().join(name);
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
            originals.insert(name.to_string(), sha256(bytes)?);
        }
    }
    save_originals(&originals)
}

/// What the files on disk looked like before anybody edited them.
fn originals() -> Texts {
    let text = fs::read(config::data_dir().join("originals.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

fn save_originals(originals: &Texts) -> io::Result<()> {
    fs::write(config::data_dir().join("originals.json"), serde_json::to_vec_pretty(originals)?)
}

/// Copies on disk replace the built-in files, so after an update they would
/// keep showing the old interface. Unedited ones follow the program. Edited
/// ones stay until their original changes; then they move to
/// `old\<version>`, because half of an old interface may not work at all.
pub fn follow_program() -> io::Result<()> {
    let mut originals = originals();
    let before = originals.clone();
    let folder = config::data_dir().join("old").join(env!("CARGO_PKG_VERSION"));
    let mut moved = false;
    for (name, bytes) in FILES {
        let path = config::data_dir().join(name);
        let Ok(current) = fs::read(&path) else {
            originals.remove(*name);
            continue;
        };
        let (current, built_in) = (sha256(&current)?, sha256(bytes)?);
        let original = originals.get(*name);
        if current == built_in {
            originals.insert(name.to_string(), built_in);
        } else if original == Some(&current) {
            fs::write(&path, bytes)?;
            originals.insert(name.to_string(), built_in);
        } else if original != Some(&built_in) && (original.is_none() || name.starts_with("ui/")) {
            // Edited translations are merged with the built-in texts anyway.
            let target = folder.join(name);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::rename(&path, target)?;
            originals.remove(*name);
            moved = true;
            log::write(&format!("{name} was made for another version and is now in {}", folder.display()));
        }
    }
    if originals != before {
        save_originals(&originals)?;
    }
    if moved {
        Settings { set_aside: Some(env!("CARGO_PKG_VERSION").into()), ..Settings::load() }.save()?;
    }
    Ok(())
}

/// Goes back to the built-in interface. Added languages are kept.
pub fn reset() {
    for (name, _) in FILES {
        let _ = fs::remove_file(config::data_dir().join(name));
    }
    let _ = fs::remove_file(config::data_dir().join("originals.json"));
}

pub fn is_customized() -> bool {
    FILES.iter().any(|(name, _)| config::data_dir().join(name).exists())
}

pub fn site_script() -> String {
    String::from_utf8_lossy(&load("ui/site.js").unwrap_or_default()).into_owned()
}

type Texts = BTreeMap<String, String>;

fn built_in_texts(language: &str) -> Texts {
    let name = format!("locales/{language}.json");
    let file = FILES.iter().find(|(path, _)| *path == name);
    file.and_then(|(_, bytes)| serde_json::from_slice(bytes).ok()).unwrap_or_default()
}

pub fn language() -> String {
    Settings::load().language.unwrap_or_else(|| shell::language().into())
}

/// Every language, with the name it calls itself.
pub fn languages() -> Vec<Value> {
    let mut found = BTreeMap::from(["en", "uk"].map(|code| {
        (code.to_string(), built_in_texts(code)["language"].clone())
    }));
    for entry in fs::read_dir(config::data_dir().join("locales")).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let Some(code) = file.strip_suffix(".json") else { continue };
        let texts = fs::read_to_string(entry.path())
            .ok()
            .and_then(|text| serde_json::from_str::<Texts>(&text).ok());
        if let Some(texts) = texts {
            let name = texts.get("language").cloned().unwrap_or_else(|| code.to_string());
            found.insert(code.to_string(), name);
        }
    }
    found.into_iter().map(|(code, name)| json!({ "code": code, "name": name })).collect()
}

/// Texts in the chosen language. Whatever it lacks stays in English.
pub fn texts() -> Texts {
    let mut texts = built_in_texts("en");
    let language = language();
    texts.extend(built_in_texts(&language));
    if language.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        let path = config::data_dir().join("locales").join(format!("{language}.json"));
        let chosen = fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Texts>(&text).ok());
        texts.extend(chosen.unwrap_or_default());
    }
    texts
}

fn app_icon(path: &str) -> Option<Cow<'static, [u8]>> {
    let id = path.strip_prefix("icons/")?.strip_suffix(".png")?;
    fs::read(App::load(id).ok()?.dir().join("icon.png")).ok().map(Cow::Owned)
}

pub fn respond(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let mime = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    };
    let body = match path {
        "texts.json" => serde_json::to_vec(&texts()).ok().map(Cow::Owned),
        _ => load(path).or_else(|| app_icon(path)),
    };
    let status = if body.is_some() { 200 } else { 404 };
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header(
            "Content-Security-Policy",
            "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'",
        )
        .body(body.unwrap_or_default())
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key used in the interface but missing from en.json would show up raw.
    #[test]
    fn every_text_exists() {
        let texts: Texts = serde_json::from_slice(load("locales/en.json").unwrap().as_ref()).unwrap();
        let mut checked = 0;
        for (name, bytes) in FILES.iter().filter(|(name, _)| name.ends_with(".html") || name.ends_with(".js")) {
            let source = std::str::from_utf8(bytes).unwrap();
            for marker in ["data-text=\"", "data-label=\"", "data-hint=\"", "t('"] {
                for (at, _) in source.match_indices(marker) {
                    // Skips calls that merely end in "t", like closest('a').
                    if source[..at].ends_with(|c: char| c.is_alphanumeric()) {
                        continue;
                    }
                    let key = source[at + marker.len()..].split(['"', '\'']).next().unwrap();
                    assert!(texts.contains_key(key), "{name}: {key}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 40, "{checked}");
    }

    /// Uses a data folder of its own, so it must not run next to other tests:
    /// `cargo test -- --ignored --test-threads=1`.
    #[test]
    #[ignore]
    fn copies_follow_the_program() {
        let previous = std::env::var_os("LOCALAPPDATA");
        let root = std::env::temp_dir().join(format!("untab-assets-{}", std::process::id()));
        std::env::set_var("LOCALAPPDATA", &root);
        let data = config::data_dir();
        let read = |name: &str| fs::read_to_string(data.join(name)).ok();
        let built_in = |name: &str| {
            let (_, bytes) = FILES.iter().find(|(path, _)| *path == name).unwrap();
            String::from_utf8(bytes.to_vec()).unwrap()
        };
        let pretend_original = |name: &str, text: &str| {
            let mut originals = originals();
            originals.insert(name.into(), sha256(text.as_bytes()).unwrap());
            save_originals(&originals).unwrap();
        };

        // Copies from before originals were recorded.
        fs::create_dir_all(data.join("ui")).unwrap();
        fs::write(data.join("ui/manager.js"), "ancient").unwrap();
        follow_program().unwrap();
        let aside = format!("old/{}/ui/manager.js", env!("CARGO_PKG_VERSION"));
        assert_eq!(read(&aside).as_deref(), Some("ancient"));
        assert!(!is_customized());
        assert!(Settings::load().set_aside.is_some());

        // Edited for this version: stays.
        export("ui").unwrap();
        fs::write(data.join("ui/base.css"), "mine").unwrap();
        // Never edited, but the program has a newer one: replaced.
        fs::write(data.join("ui/base.js"), "previous").unwrap();
        pretend_original("ui/base.js", "previous");
        // Edited, and the program has a newer one: set aside.
        fs::write(data.join("ui/titlebar.js"), "mine too").unwrap();
        pretend_original("ui/titlebar.js", "previous");
        for _ in 0..2 {
            follow_program().unwrap();
            assert_eq!(read("ui/base.css").as_deref(), Some("mine"));
            assert_eq!(read("ui/base.js"), Some(built_in("ui/base.js")));
            assert_eq!(read("ui/titlebar.js"), None);
        }
        assert_eq!(read(&aside.replace("manager", "titlebar")).as_deref(), Some("mine too"));

        fs::remove_dir_all(root).unwrap();
        match previous {
            Some(folder) => std::env::set_var("LOCALAPPDATA", folder),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
    }

    #[test]
    fn translations_are_complete() {
        let placeholders = |text: &str| {
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_string()))
                .collect();
            found.sort();
            found
        };
        let (english, ukrainian) = (built_in_texts("en"), built_in_texts("uk"));
        assert!(english.keys().eq(ukrainian.keys()));
        for (key, text) in &english {
            assert_eq!(placeholders(text), placeholders(&ukrainian[key]), "{key}");
            assert!(!ukrainian[key].trim().is_empty(), "{key}");
        }
        assert_eq!(languages().len(), 2);
    }
}
