//! App definitions on disk: `%LOCALAPPDATA%\Untab\apps\<id>\app.json`.
//! The browser profile of each app lives next to its definition.

use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Untab")
}

/// An element of the site that is mirrored in the title bar.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub selector: String,
    /// `true`: clicking it clicks the element on the site. `false`: text only.
    pub button: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default = "default_size")]
    pub size: (f64, f64),
}

fn default_size() -> (f64, f64) {
    (1200.0, 800.0)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Ids become folder names, so nothing but this alphabet is accepted.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(40);
    let slug = slug.trim_matches('-');
    // The prefix also keeps clear of reserved Windows names such as "con".
    if slug.is_empty() { "app".into() } else { format!("app-{slug}") }
}

/// Accepts http(s) addresses; a missing scheme means https.
pub fn normalize_url(input: &str) -> Option<String> {
    let input = input.trim();
    let url = if input.contains("://") { input.to_string() } else { format!("https://{input}") };
    let uri: wry::http::Uri = url.parse().ok()?;
    let host = uri.host()?;
    (matches!(uri.scheme_str(), Some("http" | "https")) && !host.is_empty()).then_some(url)
}

impl App {
    pub fn dir(&self) -> PathBuf {
        data_dir().join("apps").join(&self.id)
    }

    pub fn create(name: &str, url: &str) -> io::Result<App> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(invalid("invalid name"));
        }
        let url = normalize_url(url).ok_or_else(|| invalid("invalid address"))?;
        let base = slug(name);
        let apps = data_dir().join("apps");
        let id = (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
            .find(|id| !apps.join(id).exists())
            .unwrap();
        let app = App { id, name: name.into(), url, items: vec![], size: default_size() };
        app.save()?;
        Ok(app)
    }

    pub fn load(id: &str) -> io::Result<App> {
        if !valid_id(id) {
            return Err(invalid("invalid id"));
        }
        let text = fs::read_to_string(data_dir().join("apps").join(id).join("app.json"))?;
        let mut app: App = serde_json::from_str(&text)?;
        app.id = id.into();
        app.url = normalize_url(&app.url).ok_or_else(|| invalid("invalid address"))?;
        Ok(app)
    }

    /// Writes to a temporary file first so a crash cannot leave half a config.
    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(self.dir())?;
        let temporary = self.dir().join("app.json.tmp");
        fs::write(&temporary, serde_json::to_string_pretty(self)?)?;
        fs::rename(temporary, self.dir().join("app.json"))
    }

    pub fn list() -> Vec<App> {
        let mut apps: Vec<App> = fs::read_dir(data_dir().join("apps"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| App::load(entry.file_name().to_str()?).ok())
            .collect();
        apps.sort_by_key(|app| app.name.to_lowercase());
        apps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(normalize_url(" youtube.com ").as_deref(), Some("https://youtube.com"));
        assert_eq!(normalize_url("http://192.168.1.1/").as_deref(), Some("http://192.168.1.1/"));
        for bad in ["", "file:///c:/x", "javascript://x", "https://", "a b"] {
            assert_eq!(normalize_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn ids() {
        assert_eq!(slug("YouTube Music!"), "app-youtube-music");
        assert_eq!(slug("Ютуб"), "app");
        assert!(valid_id(&slug("con")));
        for bad in ["", "..", "a/b", "a\\b", "C:"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}
