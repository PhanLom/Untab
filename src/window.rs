//! One process = one window: a title bar webview above a content webview.

use crate::{assets, config::{App, Item}, log, platform};
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::Cell;
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::{run_return::EventLoopExtRunReturn, windows::IconExtWindows},
    window::{Fullscreen, Icon, ResizeDirection, Window, WindowBuilder},
};
use wry::{
    NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

type Error = Box<dyn std::error::Error>;

const TITLE_BAR_HEIGHT: f64 = 36.0;
const MAX_ITEMS: usize = 12;
const MAX_SITE_MESSAGE: usize = 256 * 1024;
/// wry's defaults minus the flag that switches SmartScreen off.
const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required";

pub enum Mode {
    Home,
    Site(App),
}

enum UserEvent {
    TitleBar(String),
    Home(String),
    Site(String),
    Title(String),
    OpenHere(String),
    Fullscreen(bool),
}

/// Commands from our own interface.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
enum Command {
    Ready,
    Drag,
    ResizeTop,
    Minimize,
    ToggleMaximize,
    Close,
    Back,
    Reload,
    ToggleEdit,
    Click { index: usize },
    Remove { index: usize },
    // Home page only
    Create { name: String, url: String },
    Open { id: String },
}

/// Messages from the script inside a site. The site can forge these, so they
/// only ever change what the title bar displays.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum SiteMessage {
    Ready { capabilities: Value },
    Values { values: Vec<ItemValue> },
    Picked { item: Item },
    Cancelled,
}

#[derive(Deserialize, serde::Serialize, Default)]
#[serde(default)]
struct ItemValue {
    found: bool,
    disabled: bool,
    text: String,
    label: String,
    /// SVG source; the title bar shows it as an image, where scripts are inert.
    icon: Option<String>,
}

struct Shell {
    window: Window,
    title_bar: WebView,
    content: WebView,
    app: Option<App>,
    editing: bool,
    fullscreen: bool,
    was_maximized: Cell<bool>,
}

fn send(webview: &WebView, function: &str, message: Value) {
    // JSON is valid JavaScript, so nothing in it can break out of the call.
    if let Err(error) = webview.evaluate_script(&format!("{function}({message})")) {
        log::write(&format!("script error: {error}"));
    }
}

fn host_of(url: &str) -> String {
    url.parse::<wry::http::Uri>().ok().and_then(|u| u.host().map(String::from)).unwrap_or_default()
}

impl Shell {
    fn layout(&self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return; // minimized
        }
        let bar = if self.fullscreen {
            0
        } else {
            (TITLE_BAR_HEIGHT * self.window.scale_factor()).round() as u32
        };
        let rect = |y: u32, height: u32| Rect {
            position: PhysicalPosition::new(0, y as i32).into(),
            size: PhysicalSize::new(size.width, height).into(),
        };
        let _ = self.title_bar.set_bounds(rect(0, bar));
        let _ = self.content.set_bounds(rect(bar, size.height.saturating_sub(bar)));

        let maximized = self.window.is_maximized();
        if self.was_maximized.replace(maximized) != maximized {
            self.tell_title_bar(json!({ "type": "maximized", "value": maximized }));
        }
    }

    fn tell_title_bar(&self, message: Value) {
        send(&self.title_bar, "untab.receive", message);
    }

    fn send_items(&self) {
        let Some(app) = &self.app else { return };
        self.tell_title_bar(json!({ "type": "items", "items": app.items }));
        send(&self.content, "window.__untab?.setItems", json!(app.items));
    }

    fn set_editing(&mut self, editing: bool) {
        self.editing = editing;
        self.tell_title_bar(json!({ "type": "editing", "value": editing }));
        send(&self.content, "window.__untab?.setPicking", json!(editing));
    }

    fn save(&self) {
        if let Some(Err(error)) = self.app.as_ref().map(App::save) {
            log::write(&format!("cannot save app: {error}"));
        }
    }

    fn set_fullscreen(&mut self, fullscreen: bool) {
        self.fullscreen = fullscreen;
        self.window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        let _ = self.title_bar.set_visible(!fullscreen);
        self.layout();
    }

    /// Returns `false` when the window should close.
    fn command(&mut self, command: Command) -> bool {
        match command {
            Command::Ready => {
                let name = self.app.as_ref().map(|app| app.name.as_str());
                self.tell_title_bar(json!({ "type": "init", "name": name }));
                self.send_items();
            }
            Command::Drag => drop(self.window.drag_window()),
            Command::ResizeTop => drop(self.window.drag_resize_window(ResizeDirection::North)),
            Command::Minimize => self.window.set_minimized(true),
            Command::ToggleMaximize => self.window.set_maximized(!self.window.is_maximized()),
            Command::Close => return false,
            Command::Back => drop(self.content.go_back()),
            Command::Reload => drop(self.content.reload()),
            Command::ToggleEdit if self.app.is_some() => self.set_editing(!self.editing),
            Command::Click { index } => {
                let script = format!("window.__untab?.click({index})");
                if let Err(error) = platform::run_as_user(&self.content, &script) {
                    log::write(&format!("title bar click failed: {error}"));
                }
            }
            Command::Remove { index } => {
                if let Some(app) = self.app.as_mut().filter(|app| index < app.items.len()) {
                    app.items.remove(index);
                    self.save();
                    self.send_items();
                }
            }
            Command::ToggleEdit | Command::Create { .. } | Command::Open { .. } => {}
        }
        true
    }

    fn home_command(&mut self, command: Command) {
        let result = match command {
            Command::Ready => Ok(()),
            Command::Create { name, url } => App::create(&name, &url).and_then(|app| launch(&app.id)),
            Command::Open { id } => App::load(&id).and_then(|app| launch(&app.id)),
            _ => return,
        };
        let error = result.err().map(|error| error.to_string());
        send(&self.content, "untab.receive", json!({
            "apps": App::list(),
            "error": error,
            "version": env!("CARGO_PKG_VERSION"),
            "webview": wry::webview_version().ok(),
        }));
    }

    fn site_message(&mut self, message: SiteMessage) {
        match message {
            SiteMessage::Ready { capabilities } => {
                let host = self.content.url().map(|url| host_of(&url)).unwrap_or_default();
                let flag = |name: &str| capabilities[name].as_bool().unwrap_or(false);
                log::write(&format!(
                    "loaded {host}: usb={} serial={} hid={} secure={}",
                    flag("usb"), flag("serial"), flag("hid"), flag("secure"),
                ));
                self.send_items();
                if self.editing {
                    self.set_editing(true);
                }
            }
            SiteMessage::Values { mut values } => {
                values.truncate(MAX_ITEMS);
                self.tell_title_bar(json!({ "type": "values", "values": values }));
            }
            // Only while the user is picking, or the site could pin things itself.
            SiteMessage::Picked { item } if self.editing => {
                self.set_editing(false);
                let Some(app) = &mut self.app else { return };
                if app.items.len() < MAX_ITEMS && !app.items.contains(&item) {
                    app.items.push(item);
                    self.save();
                }
                self.send_items();
            }
            SiteMessage::Cancelled if self.editing => self.set_editing(false),
            SiteMessage::Picked { .. } | SiteMessage::Cancelled => {}
        }
    }
}

fn launch(id: &str) -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?).args(["--app", id]).spawn().map(drop)
}

/// A webview that may only show our own pages.
fn interface<'a>(
    builder: WebViewBuilder<'a>,
    page: &str,
    proxy: &EventLoopProxy<UserEvent>,
    event: fn(String) -> UserEvent,
) -> WebViewBuilder<'a> {
    let proxy = proxy.clone();
    builder
        .with_custom_protocol("untab".into(), |_, request| assets::respond(request))
        .with_url(format!("untab://localhost/ui/{page}"))
        .with_navigation_handler(|url| {
            matches!(host_of(&url).as_str(), "untab.localhost" | "localhost")
        })
        .with_ipc_handler(move |request| {
            let _ = proxy.send_event(event(request.into_body()));
        })
        .with_additional_browser_args(BROWSER_ARGS)
        .with_background_color((24, 25, 28, 255))
        .with_hotkeys_zoom(false)
}

pub fn run(mode: Mode) -> Result<(), Error> {
    let (app, name, profile, size) = match mode {
        Mode::Home => {
            platform::set_taskbar_identity("home");
            let profile = crate::config::data_dir().join("home");
            (None, "Untab".to_string(), profile, (760.0, 620.0))
        }
        Mode::Site(app) => {
            platform::set_taskbar_identity(&app.id);
            let (name, profile, size) = (app.name.clone(), app.dir().join("profile"), app.size);
            (Some(app), name, profile, size)
        }
    };
    log::write(&format!(
        "start {} {name:?}, WebView2 {}",
        env!("CARGO_PKG_VERSION"),
        wry::webview_version().unwrap_or_else(|error| error.to_string()),
    ));

    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(&name)
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(size.0, size.1))
        .with_min_inner_size(LogicalSize::new(420.0, 300.0))
        .with_background_color((24, 25, 28, 255))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .build(&event_loop)?;

    // A separate data folder means a separate browser process: closing Chrome,
    // Edge or another Untab app cannot affect this window.
    let mut context = WebContext::new(Some(profile));
    let builder = WebViewBuilder::new_with_web_context(&mut context);
    let content = match &app {
        None => interface(builder, "home.html", &proxy, UserEvent::Home),
        Some(app) => {
            let (ipc, title, popup) = (proxy.clone(), proxy.clone(), proxy.clone());
            builder
                .with_url(&app.url)
                .with_initialization_script(assets::site_script())
                .with_ipc_handler(move |request| {
                    if request.body().len() <= MAX_SITE_MESSAGE {
                        let _ = ipc.send_event(UserEvent::Site(request.into_body()));
                    }
                })
                .with_document_title_changed_handler(move |text| {
                    let _ = title.send_event(UserEvent::Title(text));
                })
                // Sized popups are sign-in windows that must be able to talk to
                // the page that opened them. Ordinary links stay in this window.
                .with_new_window_req_handler(move |url, features| {
                    if features.size.is_some() || !url.starts_with("http") {
                        return NewWindowResponse::Allow;
                    }
                    let _ = popup.send_event(UserEvent::OpenHere(url));
                    NewWindowResponse::Deny
                })
                .with_additional_browser_args(BROWSER_ARGS)
                .with_background_color((24, 25, 28, 255))
                .with_devtools(true)
        }
    }
    .with_bounds(Rect::default())
    .build_as_child(&window)?;

    // Same browser process, but a profile of its own, away from site data.
    let title_bar = interface(WebViewBuilder::new(), "titlebar.html", &proxy, UserEvent::TitleBar)
        .with_environment(content.environment())
        .with_profile_name("untab-titlebar")
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
        .with_bounds(Rect::default())
        .build_as_child(&window)?;

    platform::on_fullscreen(&content, {
        let proxy = proxy.clone();
        move |fullscreen| drop(proxy.send_event(UserEvent::Fullscreen(fullscreen)))
    })?;

    let mut shell = Shell {
        window,
        title_bar,
        content,
        app,
        editing: false,
        fullscreen: false,
        was_maximized: Cell::new(false),
    };
    shell.layout();
    let _ = shell.content.focus();

    event_loop.run_return(|event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let mut keep_open = true;
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => keep_open = false,
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => shell.layout(),
                WindowEvent::Moved(_) => {
                    platform::window_moved(&shell.content);
                    platform::window_moved(&shell.title_bar);
                }
                _ => {}
            },
            Event::UserEvent(event) => match event {
                UserEvent::TitleBar(text) => {
                    if let Ok(command) = serde_json::from_str(&text) {
                        keep_open = shell.command(command);
                    }
                }
                UserEvent::Home(text) => {
                    if let Ok(command) = serde_json::from_str(&text) {
                        shell.home_command(command);
                    }
                }
                UserEvent::Site(text) => {
                    if let Ok(message) = serde_json::from_str(&text) {
                        shell.site_message(message);
                    }
                }
                UserEvent::Title(title) if shell.app.is_some() => {
                    let title = if title.trim().is_empty() { name.clone() } else { title };
                    shell.window.set_title(&title);
                    shell.tell_title_bar(json!({ "type": "title", "title": title }));
                }
                UserEvent::Title(_) => {}
                UserEvent::OpenHere(url) => drop(shell.content.load_url(&url)),
                UserEvent::Fullscreen(fullscreen) => shell.set_fullscreen(fullscreen),
            },
            _ => {}
        }
        if !keep_open {
            *control_flow = ControlFlow::Exit;
        }
    });

    if !shell.window.is_maximized() && !shell.window.is_minimized() && !shell.fullscreen {
        let size = shell.window.inner_size().to_logical::<f64>(shell.window.scale_factor());
        if let Some(app) = &mut shell.app {
            app.size = (size.width.round(), size.height.round());
        }
    }
    shell.save();
    Ok(())
}
