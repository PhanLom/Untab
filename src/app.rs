//! The window of one app.

use crate::{
    assets,
    audio::MixerName,
    config::{self, App, Close, Engine, Item, Kind, Links},
    frame::{self, parse, send, BarCommand, Error, Frame, Input, Message, Options, Outcome},
    instance::Request,
    log, shell, update,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use tao::{event_loop::EventLoop, window::Icon};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};
use wry::{NewWindowResponse, WebViewBuilderExtWindows};

const MAX_SITE_MESSAGE: usize = 256 * 1024;

/// Commands from the title bar, beyond those every window has.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
enum Command {
    Run { index: usize },
    Edit { on: bool },
    SetItems { items: Vec<Item> },
    SetColor { color: Option<String> },
}

/// Messages from the script inside a site. The site can forge these, so they
/// only ever change what the title bar displays.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum SiteMessage {
    Ready { capabilities: Value },
    Color { color: String },
    Values { values: Vec<SiteValue> },
    Picked { selector: String, button: bool },
    Cancelled,
}

#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
struct SiteValue {
    found: bool,
    disabled: bool,
    text: String,
    label: String,
    /// SVG source; the title bar shows it as an image, where scripts are inert.
    icon: Option<String>,
}

struct State<'a> {
    app: App,
    frame: &'a Frame,
    editing: bool,
    site_color: String,
    tray: Option<TrayIcon>,
    mixer: Option<MixerName>,
}

impl State<'_> {
    fn save(&mut self) {
        let App { items, color, on_top, geometry, .. } = self.app.clone();
        let saved = App::update(&self.app.id, |app| {
            app.items = items;
            app.color = color;
            app.on_top = on_top;
            app.geometry = geometry;
        });
        if let Err(error) = saved {
            log::write(&format!("{}: cannot save: {error}", self.app.id));
        }
    }

    fn pins(&self) -> Vec<&Item> {
        self.app.items.iter().filter(|item| item.kind == Kind::Site).collect()
    }

    fn show_state(&self, selected: Option<usize>) {
        self.frame.tell_bar(json!({
            "type": "state",
            "app": true,
            "name": self.app.name,
            "items": self.app.items,
            "color": self.app.color,
            "siteColor": self.site_color,
            "onTop": self.app.on_top,
            "editing": self.editing,
            "selected": selected,
        }));
    }

    fn watch_pins(&self) {
        send(&self.frame.content, "window.__untab?.setItems", &json!(self.pins()));
    }

    fn set_editing(&mut self, editing: bool) {
        self.editing = editing;
        self.frame.set_panel(editing);
        self.show_state(None);
        send(&self.frame.content, "window.__untab?.setPicking", &json!(editing));
    }

    fn run_item(&mut self, index: usize) {
        let Some(kind) = self.app.items.get(index).map(|item| item.kind) else { return };
        let content = &self.frame.content;
        let _ = match kind {
            Kind::Title => Ok(()),
            Kind::Back => content.go_back(),
            Kind::Forward => content.go_forward(),
            Kind::Reload => content.reload(),
            Kind::Home => content.load_url(&self.app.url),
            Kind::Top => {
                self.app.on_top = !self.app.on_top;
                self.frame.window.set_always_on_top(self.app.on_top);
                self.save();
                self.show_state(None);
                Ok(())
            }
            Kind::Site => {
                let before = &self.app.items[..index];
                let pin = before.iter().filter(|item| item.kind == Kind::Site).count();
                self.frame.run_as_user(&format!("window.__untab?.click({pin})"));
                Ok(())
            }
        };
    }

    fn bar_command(&mut self, command: Command) {
        match command {
            Command::Run { index } => self.run_item(index),
            Command::Edit { on } => self.set_editing(on),
            Command::SetItems { items } => {
                self.app.items = config::tidy(items);
                self.save();
                self.show_state(None);
                self.watch_pins();
            }
            Command::SetColor { color } => {
                self.app.color = color.filter(|color| {
                    color.len() == 7
                        && color.starts_with('#')
                        && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
                });
                self.save();
                self.show_state(None);
            }
        }
    }

    fn site_message(&mut self, message: SiteMessage) {
        match message {
            SiteMessage::Ready { capabilities } => {
                let url = self.frame.content.url().unwrap_or_default();
                let flag = |name: &str| capabilities[name].as_bool().unwrap_or(false);
                log::write(&format!(
                    "loaded {}: usb={} serial={} hid={} secure={}",
                    config::host_of(&url), flag("usb"), flag("serial"), flag("hid"), flag("secure"),
                ));
                self.watch_pins();
                if self.editing {
                    send(&self.frame.content, "window.__untab?.setPicking", &json!(true));
                }
            }
            SiteMessage::Color { color } => {
                self.site_color = color.chars().take(40).collect();
                let color = &self.site_color;
                self.frame.tell_bar(json!({ "type": "site-color", "color": color }));
            }
            SiteMessage::Values { mut values } => {
                values.truncate(self.pins().len());
                self.frame.tell_bar(json!({ "type": "values", "values": values }));
            }
            // Only while the user is picking, or the site could pin things itself.
            SiteMessage::Picked { selector, button } if self.editing => {
                let existing = self.app.items.iter().position(|item| item.selector == selector);
                let mut items = self.app.items.clone();
                if existing.is_none() {
                    items.push(Item { selector, button, ..Item::default() });
                }
                self.app.items = config::tidy(items);
                self.save();
                self.show_state(existing.or(Some(self.app.items.len() - 1)));
                self.watch_pins();
            }
            SiteMessage::Cancelled if self.editing => self.set_editing(false),
            SiteMessage::Picked { .. } | SiteMessage::Cancelled => {}
        }
    }

    fn update_tray(&mut self) {
        let wanted = self.app.close == Close::Tray;
        if wanted == self.tray.is_some() {
            return;
        }
        self.tray = wanted.then(|| self.create_tray()).and_then(|tray| {
            tray.map_err(|error| log::write(&format!("no tray icon: {error}"))).ok()
        });
    }

    fn create_tray(&self) -> Result<TrayIcon, Error> {
        let t = assets::texts();
        let menu = Menu::new();
        menu.append(&MenuItem::with_id("open", &t["tray.open"], true, None))?;
        menu.append(&MenuItem::with_id("quit", &t["tray.quit"], true, None))?;
        Ok(TrayIconBuilder::new()
            .with_icon(tray_icon::Icon::from_path(self.app.dir().join("icon.ico"), Some((32, 32)))?)
            .with_tooltip(&self.app.name)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?)
    }

    /// Returns `false` if the app should quit.
    fn close(&mut self) -> bool {
        if self.editing {
            self.set_editing(false);
        }
        self.app.geometry = self.frame.geometry().or(self.app.geometry);
        self.save();
        if self.tray.is_some() {
            self.frame.hide();
        }
        self.tray.is_some()
    }

    fn reload_settings(&mut self) {
        let Ok(app) = App::load(&self.app.id) else { return };
        let moved = app.url != self.app.url;
        self.app = app;
        self.update_tray();
        if let Some(mixer) = &self.mixer {
            mixer.rename(&self.app.name);
        }
        self.show_state(None);
        if moved {
            let _ = self.frame.content.load_url(&self.app.url);
        }
    }

    fn handle(&mut self, message: Message) -> bool {
        match message {
            Message::Bar(text) => {
                if let Some(command) = parse::<BarCommand>(&text) {
                    if matches!(command, BarCommand::Ready) {
                        log::write(&format!("{}: title bar ready", self.app.id));
                        self.show_state(None);
                    }
                    if !self.frame.command(&command) {
                        return self.close();
                    }
                } else if let Some(command) = parse(&text) {
                    self.bar_command(command);
                }
            }
            Message::Content(text) => {
                if let Some(message) = parse(&text) {
                    self.site_message(message);
                }
            }
            Message::Title(title) => {
                let title = title.trim();
                let title = if title.is_empty() { &self.app.name } else { title };
                self.frame.window.set_title(title);
                self.frame.tell_bar(json!({ "type": "title", "title": title }));
            }
            Message::NewWindow(url) => match self.app.links {
                Links::Here => drop(self.frame.content.load_url(&url)),
                Links::Browser => shell::open(&url.into()),
            },
            Message::TrayOpen | Message::Request(Request::Show) => self.frame.show(),
            Message::Request(Request::Reload) => self.reload_settings(),
            Message::TrayQuit | Message::Request(Request::Quit) => {
                self.tray = None;
                return self.close();
            }
            Message::Fullscreen(_) | Message::Crashed(_) | Message::Job(_) | Message::Focused => {}
        }
        true
    }
}

fn read_custom(app: &App, file: &str) -> String {
    fs::read_to_string(app.dir().join(file)).unwrap_or_default()
}

fn connect_tray(event_loop: &EventLoop<Message>) {
    let proxy = std::sync::Mutex::new(event_loop.create_proxy());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let message = if event.id.0 == "quit" { Message::TrayQuit } else { Message::TrayOpen };
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(message);
        }
    })));
    let proxy = std::sync::Mutex::new(event_loop.create_proxy());
    TrayIconEvent::set_event_handler(Some(move |event| {
        let TrayIconEvent::Click { button, button_state, .. } = event else { return };
        if button == MouseButton::Left && button_state == MouseButtonState::Up {
            if let Ok(proxy) = proxy.lock() {
                let _ = proxy.send_event(Message::TrayOpen);
            }
        }
    }));
}

pub fn run(app: App, background: bool) -> Result<Outcome, Error> {
    log::write(&format!(
        "start {} in {}, WebView2 {}",
        app.id,
        env!("CARGO_PKG_VERSION"),
        wry::webview_version().unwrap_or_default(),
    ));
    let event_loop = frame::event_loop();
    connect_tray(&event_loop);
    let shared = app.engine == Engine::Shared;
    let options = Options {
        id: &app.id,
        name: &app.name,
        size: (1200.0, 800.0),
        geometry: app.geometry,
        data_folder: if shared { config::shared_profiles() } else { app.dir().join("profile") },
        profile: shared.then_some(app.id.as_str()),
    };
    let script = format!(
        "window.__untabCss = {};\n{}",
        json!(read_custom(&app, "custom.css")),
        assets::site_script(),
    );
    let frame = Frame::new(&event_loop, options, |builder, proxy| {
        let (content, title, popup) = (proxy.clone(), proxy.clone(), proxy.clone());
        builder
            .with_url(&app.url)
            .with_initialization_script(script)
            .with_initialization_script(format!(
                "if (window.top === window) {{\n{}\n}}",
                read_custom(&app, "custom.js"),
            ))
            .with_ipc_handler(move |request| {
                if request.body().len() <= MAX_SITE_MESSAGE {
                    let _ = content.send_event(Message::Content(request.into_body()));
                }
            })
            .with_document_title_changed_handler(move |text| {
                let _ = title.send_event(Message::Title(text));
            })
            // Sized popups are sign-in windows that must be able to talk to the
            // page that opened them, so those stay real windows.
            .with_new_window_req_handler(move |url, features| {
                if features.size.is_some() || !url.starts_with("http") {
                    return NewWindowResponse::Allow;
                }
                let _ = popup.send_event(Message::NewWindow(url));
                NewWindowResponse::Deny
            })
            .with_default_context_menus(true)
            .with_hotkeys_zoom(true)
            .with_devtools(true)
    })?;
    frame.window.set_always_on_top(app.on_top);
    if let Ok(icon) = icon_from(&app) {
        frame.window.set_window_icon(Some(icon));
    }

    let mixer = MixerName::new(&frame.content, &app.name, &app.dir().join("icon.ico"))
        .map_err(|error| log::write(&format!("no name in the volume mixer: {error}")))
        .ok();
    let mut state =
        State { app, frame: &frame, editing: false, site_color: String::new(), tray: None, mixer };
    state.update_tray();
    update::watch();
    if !(background && state.tray.is_some()) {
        frame.show();
    }
    Ok(frame::run(event_loop, &frame, |input| match input {
        Input::Close => state.close(),
        Input::Message(message) => state.handle(message),
    }))
}

fn icon_from(app: &App) -> Result<Icon, Error> {
    use tao::platform::windows::IconExtWindows;
    Ok(Icon::from_path(app.dir().join("icon.ico"), None)?)
}
