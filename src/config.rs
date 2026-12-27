//! App definitions on disk. Everything that belongs to an app sits in one
//! folder, `%LOCALAPPDATA%\Untab\apps\<id>`:
//!
//! - `<Name>.exe`   the program itself, an exact copy of untab.exe
//! - `app.json`     the settings below
//! - `icon.ico`, `icon.png`
//! - `custom.css`, `custom.js`   optional changes to the site
//! - `profile`      cookies and logins, when the app has an engine of its own

use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

pub const MAX_ITEMS: usize = 16;

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Untab")
}

pub fn apps_dir() -> PathBuf {
    data_dir().join("apps")
}

/// The browser data folder used by every app without an engine of its own.
pub fn shared_profiles() -> PathBuf {
    data_dir().join("shared")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Title,
    Back,
    Forward,
    Reload,
    Home,
    Top,
    /// An element of the site.
    #[default]
    Site,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    /// Icon when there is one, text otherwise.
    #[default]
    Auto,
    Icon,
    Text,
    Both,
    Hidden,
}

/// One entry of the title bar, in display order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub kind: Kind,
    pub show: Show,
    /// Replaces the text taken from the site.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub selector: String,
    /// `true`: clicking it clicks the element on the site. `false`: text only.
    pub button: bool,
}

impl Item {
    fn of(kind: Kind) -> Item {
        Item { kind, ..Item::default() }
    }
}

/// Keeps a title bar usable whatever was stored or sent: exactly one title
/// (it is also the handle to drag the window by) and no empty pins.
pub fn tidy(items: Vec<Item>) -> Vec<Item> {
    let mut tidy: Vec<Item> = Vec::new();
    for mut item in items {
        let duplicate = match item.kind {
            Kind::Site => {
                item.selector.is_empty()
                    || item.selector.len() > 2000
                    || tidy.iter().any(|other| other.selector == item.selector)
            }
            kind => tidy.iter().any(|other| other.kind == kind),
        };
        if !duplicate && (tidy.len() < MAX_ITEMS || item.kind == Kind::Title) {
            item.name = item.name.chars().take(60).collect();
            tidy.push(item);
        }
    }
    if !tidy.iter().any(|item| item.kind == Kind::Title) {
        let start = [Kind::Back, Kind::Reload]
            .into_iter()
            .filter(|kind| !tidy.iter().any(|item| item.kind == *kind))
            .chain([Kind::Title])
            .map(Item::of)
            .collect::<Vec<_>>();
        tidy.splice(0..0, start);
    }
    tidy
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// A browser process and data folder for this app alone.
    #[default]
    Own,
    /// One browser process for all such apps. Logins are still separate.
    Shared,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Close {
    #[default]
    Quit,
    Tray,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Links {
    #[default]
    Here,
    Browser,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub maximized: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub url: String,
    pub engine: Engine,
    pub close: Close,
    pub links: Links,
    pub desktop: bool,
    pub autostart: bool,
    pub on_top: bool,
    pub items: Vec<Item>,
    /// Title bar colour; `None` follows the site.
    pub color: Option<String>,
    pub geometry: Option<Geometry>,
    /// File name of the program, and the build it was made from.
    pub exe: String,
    pub build: String,
    /// Shortcuts we created, so that only those are ever touched again.
    pub shortcuts: Vec<PathBuf>,
}

/// The part of an app the user fills in.
#[derive(Clone, Debug, Deserialize)]
pub struct Draft {
    pub name: String,
    pub url: String,
    pub engine: Engine,
    pub close: Close,
    pub links: Links,
    pub desktop: bool,
    pub autostart: bool,
}

pub fn invalid(message: &str) -> io::Error {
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

/// A file name that shows the app's real name, in any alphabet.
pub fn file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c })
        .take(60)
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.trim_matches(['.', ' ']);
    let stem = cleaned.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    match cleaned {
        "" => "App".into(),
        name if reserved => format!("{name} app"),
        name => name.into(),
    }
}

pub fn host_of(url: &str) -> String {
    url.parse::<wry::http::Uri>().ok().and_then(|u| u.host().map(String::from)).unwrap_or_default()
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
        apps_dir().join(&self.id)
    }

    pub fn exe_path(&self) -> PathBuf {
        self.dir().join(&self.exe)
    }

    pub fn apply(&mut self, draft: &Draft) -> io::Result<()> {
        let name = draft.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > 80 {
            return Err(invalid("invalid name"));
        }
        self.url = normalize_url(&draft.url).ok_or_else(|| invalid("invalid address"))?;
        self.name = name;
        self.close = draft.close;
        self.links = draft.links;
        self.desktop = draft.desktop;
        self.autostart = draft.autostart;
        Ok(())
    }

    pub fn create(draft: &Draft) -> io::Result<App> {
        let mut app = App { engine: draft.engine, items: tidy(vec![]), ..App::default() };
        app.apply(draft)?;
        let base = slug(&app.name);
        app.id = (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
            .find(|id| !apps_dir().join(id).exists())
            .unwrap();
        app.save()?;
        Ok(app)
    }

    pub fn load(id: &str) -> io::Result<App> {
        if !valid_id(id) {
            return Err(invalid("invalid id"));
        }
        let text = fs::read_to_string(apps_dir().join(id).join("app.json"))?;
        let mut app: App = serde_json::from_str(&text)?;
        app.id = id.into();
        app.url = normalize_url(&app.url).ok_or_else(|| invalid("invalid address"))?;
        app.items = tidy(app.items);
        // Both are joined to paths, so a hand-edited file must not escape.
        if app.exe.contains(['/', '\\', ':']) || app.exe == ".." {
            app.exe.clear();
        }
        app.shortcuts.retain(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")));
        Ok(app)
    }

    /// Writes to a temporary file first so a crash cannot leave half a config.
    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(self.dir())?;
        let temporary = self.dir().join("app.json.tmp");
        fs::write(&temporary, serde_json::to_string_pretty(self)?)?;
        fs::rename(temporary, self.dir().join("app.json"))
    }

    /// Changes a few fields of what is on disk. The app and the manager both
    /// write this file; neither may overwrite the other's changes.
    pub fn update(id: &str, change: impl FnOnce(&mut App)) -> io::Result<App> {
        let mut app = App::load(id)?;
        change(&mut app);
        app.save()?;
        Ok(app)
    }

    pub fn list() -> Vec<App> {
        let mut apps: Vec<App> = fs::read_dir(apps_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| App::load(entry.file_name().to_str()?).ok())
            .collect();
        apps.sort_by_key(|app| app.name.to_lowercase());
        apps
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` follows Windows.
    pub language: Option<String>,
    /// Install new versions automatically.
    pub updates: bool,
    /// The version that moved edited interface files to `old`, until the
    /// manager has told about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_aside: Option<String>,
    /// The version the manager last had, to tell when it was updated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { language: None, updates: true, set_aside: None, seen: None }
    }
}

impl Settings {
    pub fn load() -> Settings {
        fs::read_to_string(data_dir().join("settings.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(data_dir())?;
        fs::write(data_dir().join("settings.json"), serde_json::to_string_pretty(self)?)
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

    #[test]
    fn file_names() {
        assert_eq!(file_name("Ютуб: музика"), "Ютуб музика");
        assert_eq!(file_name("../..\\x"), "x");
        assert_eq!(file_name("con"), "con app");
        assert_eq!(file_name("com1.x"), "com1.x app");
        assert_eq!(file_name("..."), "App");
    }

    #[test]
    fn title_bars() {
        let pin = |s: &str| Item { selector: s.into(), button: true, ..Item::default() };
        // The format of the first test build.
        let old: Vec<Item> =
            serde_json::from_str(r##"[{"selector":"#a","button":true}]"##).unwrap();
        let kinds: Vec<Kind> = tidy(old).iter().map(|item| item.kind).collect();
        assert_eq!(kinds, [Kind::Back, Kind::Reload, Kind::Title, Kind::Site]);
        // A title bar without buttons stays that way.
        assert_eq!(tidy(vec![Item::of(Kind::Title)]).len(), 1);
        assert_eq!(tidy(vec![pin("#a"), Item::of(Kind::Title), pin("#a"), pin("")]).len(), 2);
        let many = (0..40).map(|n| pin(&format!("#a{n}"))).chain([Item::of(Kind::Title)]);
        assert!(tidy(many.collect()).iter().any(|item| item.kind == Kind::Title));
    }
}
