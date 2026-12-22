//! The window shared by the manager and the apps: no system frame, our own
//! title bar in one webview and the content in another.

use crate::{
    assets, config::{host_of, Geometry}, instance::{self, Request}, log, shell,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy},
    platform::{
        run_return::EventLoopExtRunReturn,
        windows::{
            EventLoopBuilderExtWindows, IconExtWindows, WindowBuilderExtWindows, WindowExtWindows,
        },
    },
    window::{Fullscreen, Icon, ResizeDirection, Theme, Window, WindowBuilder},
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, ContainsFullScreenElementChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    },
    ProcessFailedEventHandler,
};
use windows::{
    core::{w, BOOL, HSTRING},
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::{IsIconic, IsZoomed}},
};
use wry::{
    Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};

pub type Error = Box<dyn std::error::Error>;

const BAR_HEIGHT: f64 = 36.0;
/// Space the title bar editor gets below the bar.
const PANEL_HEIGHT: f64 = 148.0;
/// wry's defaults minus the flag that switches SmartScreen off. Must be the
/// same everywhere: apps with a shared engine join one browser process.
pub const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required";

pub enum Message {
    /// JSON from the title bar.
    Bar(String),
    /// JSON from the page below it.
    Content(String),
    Title(String),
    NewWindow(String),
    Fullscreen(bool),
    Crashed(Crash),
    Request(Request),
    TrayOpen,
    TrayQuit,
    /// Result of a background job.
    Job(Value),
    Focused,
}

/// Which part of the browser stopped working.
#[derive(Clone, Copy)]
pub enum Crash {
    /// Everything, in every app that shares the engine.
    Engine,
    Page,
    Bar,
}

pub type Proxy = EventLoopProxy<Message>;

/// What every title bar can ask for.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum BarCommand {
    Ready,
    Drag,
    ResizeTop,
    Minimize,
    ToggleMaximize,
    Close,
}

pub struct Frame {
    pub window: Window,
    pub bar: WebView,
    pub content: WebView,
    panel: Cell<bool>,
    fullscreen: Cell<bool>,
    maximized: Cell<bool>,
    /// Size and place of the window while it is neither maximized nor minimized.
    normal: Cell<Option<Geometry>>,
    page_crashes: RefCell<Vec<Instant>>,
    _context: WebContext,
}

pub struct Options<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub size: (f64, f64),
    pub geometry: Option<Geometry>,
    pub data_folder: PathBuf,
    /// Separates apps that share a data folder.
    pub profile: Option<&'a str>,
}

pub fn parse<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_str(text).ok()
}

pub fn send(webview: &WebView, function: &str, message: &Value) {
    // JSON is valid JavaScript, so nothing in it can break out of the call.
    if let Err(error) = webview.evaluate_script(&format!("{function}({message})")) {
        log::write(&format!("script error: {error}"));
    }
}

pub fn event_loop() -> EventLoop<Message> {
    let proxy: Rc<RefCell<Option<Proxy>>> = Rc::default();
    let mut builder = EventLoopBuilder::with_user_event();
    builder.with_msg_hook({
        let proxy = proxy.clone();
        move |raw| {
            let Some(request) = instance::decode(raw) else { return false };
            if let Some(proxy) = &*proxy.borrow() {
                let _ = proxy.send_event(Message::Request(request));
            }
            true
        }
    });
    let event_loop = builder.build();
    *proxy.borrow_mut() = Some(event_loop.create_proxy());
    event_loop
}

/// A webview that may only show our own pages.
pub fn interface<'a>(
    builder: WebViewBuilder<'a>,
    page: &str,
    proxy: &Proxy,
    message: fn(String) -> Message,
) -> WebViewBuilder<'a> {
    let proxy = proxy.clone();
    builder
        .with_custom_protocol("untab".into(), |_, request| assets::respond(request))
        .with_url(format!("untab://localhost/ui/{page}"))
        .with_navigation_handler(|url| {
            matches!(host_of(&url).as_str(), "untab.localhost" | "localhost")
        })
        .with_ipc_handler(move |request| {
            let _ = proxy.send_event(message(request.into_body()));
        })
        .with_hotkeys_zoom(false)
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
}

fn watch_crashes(webview: &WebView, proxy: &Proxy, part: Crash) -> Result<(), Error> {
    let proxy = proxy.clone();
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, details| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(details) = details {
            unsafe { details.ProcessFailedKind(&mut kind)? };
        }
        // The engine replaces its other helper processes by itself.
        let crash = match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Crash::Engine,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => part,
            _ => return Ok(()),
        };
        let _ = proxy.send_event(Message::Crashed(crash));
        Ok(())
    }));
    unsafe { webview.webview().add_ProcessFailed(&handler, &mut 0)? };
    Ok(())
}

fn background(theme: Theme) -> (u8, u8, u8, u8) {
    if theme == Theme::Light { (243, 242, 239, 255) } else { (24, 25, 28, 255) }
}

impl Frame {
    /// The window starts hidden; call `show` when it should appear.
    pub fn new(
        event_loop: &EventLoop<Message>,
        options: Options,
        content: impl for<'a> FnOnce(WebViewBuilder<'a>, &Proxy) -> WebViewBuilder<'a>,
    ) -> Result<Frame, Error> {
        // The manager goes by its path, like its shortcuts, so that a pinned
        // Untab does not get a second taskbar button.
        if options.id != crate::manager::ID {
            shell::set_process_identity(options.id);
        }
        let proxy = event_loop.create_proxy();
        let mut builder = WindowBuilder::new()
            .with_title(options.name)
            .with_window_classname(instance::window_class(options.id))
            .with_decorations(false)
            .with_visible(false)
            .with_min_inner_size(LogicalSize::new(440.0, 320.0))
            .with_window_icon(Icon::from_resource(1, None).ok())
            .with_inner_size(LogicalSize::new(options.size.0, options.size.1));
        if let Some(geometry) = options.geometry {
            builder = builder.with_inner_size(PhysicalSize::new(geometry.width, geometry.height));
            // The monitor it was on may be gone.
            let grip = (geometry.x + geometry.width as i32 / 2, geometry.y + 10);
            let reachable = event_loop.available_monitors().any(|monitor| {
                let (at, size) = (monitor.position(), monitor.size());
                (at.x..at.x + size.width as i32).contains(&grip.0)
                    && (at.y..at.y + size.height as i32).contains(&grip.1)
            });
            if reachable {
                builder = builder.with_position(PhysicalPosition::new(geometry.x, geometry.y));
            }
        }
        let window = builder.build(event_loop)?;
        window.set_background_color(Some(background(window.theme())));

        let mut context = WebContext::new(Some(options.data_folder));
        let mut view = WebViewBuilder::new_with_web_context(&mut context)
            .with_additional_browser_args(BROWSER_ARGS)
            .with_bounds(Rect::default());
        if let Some(profile) = options.profile {
            view = view.with_profile_name(profile);
        }
        let content = content(view, &proxy).build_as_child(&window)?;

        // Same browser process, but a profile of its own, away from site data.
        let bar = interface(WebViewBuilder::new(), "titlebar.html", &proxy, Message::Bar)
            .with_environment(content.environment())
            .with_profile_name("untab-titlebar")
            .with_background_color(background(window.theme()))
            .with_bounds(Rect::default())
            .build_as_child(&window)?;

        let fullscreen = ContainsFullScreenElementChangedEventHandler::create(Box::new({
            let proxy = proxy.clone();
            move |sender, _| {
                if let Some(sender) = sender {
                    let mut fullscreen = BOOL::default();
                    unsafe { sender.ContainsFullScreenElement(&mut fullscreen)? };
                    let _ = proxy.send_event(Message::Fullscreen(fullscreen.as_bool()));
                }
                Ok(())
            }
        }));
        unsafe {
            content.webview().add_ContainsFullScreenElementChanged(&fullscreen, &mut 0)?;
        }

        watch_crashes(&content, &proxy, Crash::Page)?;
        watch_crashes(&bar, &proxy, Crash::Bar)?;

        let frame = Frame {
            window,
            bar,
            content,
            panel: Cell::new(false),
            fullscreen: Cell::new(false),
            maximized: Cell::new(false),
            normal: Cell::new(None),
            page_crashes: RefCell::default(),
            _context: context,
        };
        frame.remember_place();
        if options.geometry.is_some_and(|geometry| geometry.maximized) {
            frame.window.set_maximized(true);
        }
        frame.layout();
        Ok(frame)
    }

    pub fn show(&self) {
        let _ = self.content.set_visible(true);
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.set_focus();
        self.layout();
        let _ = self.content.focus();
    }

    /// Sound keeps playing; drawing stops.
    pub fn hide(&self) {
        self.window.set_visible(false);
        let _ = self.content.set_visible(false);
    }

    pub fn tell_bar(&self, message: Value) {
        send(&self.bar, "untab.receive", &message);
    }

    pub fn set_panel(&self, open: bool) {
        self.panel.set(open);
        self.layout();
    }

    fn set_fullscreen(&self, fullscreen: bool) {
        self.fullscreen.set(fullscreen);
        self.window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        let _ = self.bar.set_visible(!fullscreen);
        self.layout();
    }

    fn layout(&self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return; // minimized
        }
        let height = BAR_HEIGHT + if self.panel.get() { PANEL_HEIGHT } else { 0.0 };
        let bar = if self.fullscreen.get() {
            0
        } else {
            (height * self.window.scale_factor()).round() as u32
        };
        let rect = |y: u32, height: u32| Rect {
            position: PhysicalPosition::new(0, y as i32).into(),
            size: PhysicalSize::new(size.width, height).into(),
        };
        let _ = self.bar.set_bounds(rect(0, bar));
        let _ = self.content.set_bounds(rect(bar, size.height.saturating_sub(bar)));

        let maximized = self.window.is_maximized();
        if self.maximized.replace(maximized) != maximized {
            self.tell_bar(json!({ "type": "maximized", "value": maximized }));
        }
    }

    /// Returns `false` if the window should close.
    pub fn command(&self, command: &BarCommand) -> bool {
        match command {
            BarCommand::Ready => {
                let maximized = self.maximized.get();
                self.tell_bar(json!({ "type": "maximized", "value": maximized }));
            }
            BarCommand::Drag => drop(self.window.drag_window()),
            BarCommand::ResizeTop => drop(self.window.drag_resize_window(ResizeDirection::North)),
            BarCommand::Minimize => self.window.set_minimized(true),
            BarCommand::ToggleMaximize => {
                self.window.set_maximized(!self.window.is_maximized());
            }
            BarCommand::Close => return false,
        }
        true
    }

    /// Runs a script on behalf of a real click in the title bar. Plain script
    /// injection has no user activation, and sites need it to open the USB and
    /// serial device pickers.
    pub fn run_as_user(&self, script: &str) {
        let parameters = json!({ "expression": script, "userGesture": true }).to_string();
        let report = |error: windows::core::Error| log::write(&format!("title bar click: {error}"));
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |result, _| {
                let _ = result.map_err(report);
                Ok(())
            },
        ));
        let call = unsafe {
            self.content.webview().CallDevToolsProtocolMethod(
                w!("Runtime.evaluate"),
                &HSTRING::from(parameters),
                &done,
            )
        };
        let _ = call.map_err(report);
    }

    /// Called on every move and resize. Asks Windows for the current state,
    /// because tao may learn about it only after the event.
    fn remember_place(&self) {
        let window = HWND(self.window.hwnd() as _);
        let special = unsafe { IsZoomed(window).as_bool() || IsIconic(window).as_bool() };
        let Ok(position) = self.window.outer_position() else { return };
        let size = self.window.inner_size();
        if special || self.fullscreen.get() || size.width == 0 || size.height == 0 {
            return;
        }
        self.normal.set(Some(Geometry {
            width: size.width,
            height: size.height,
            x: position.x,
            y: position.y,
            maximized: false,
        }));
    }

    pub fn geometry(&self) -> Option<Geometry> {
        let maximized = self.maximized.get();
        self.normal.get().map(|geometry| Geometry { maximized, ..geometry })
    }

    /// Loads a crashed page again, unless it keeps crashing.
    fn revive_page(&self) {
        let mut crashes = self.page_crashes.borrow_mut();
        crashes.retain(|time| time.elapsed() < Duration::from_secs(60));
        crashes.push(Instant::now());
        log::write(&format!("page crashed ({})", crashes.len()));
        if crashes.len() <= 3 {
            let _ = self.content.reload();
        } else {
            let title = &assets::texts()["crash.page"];
            self.tell_bar(json!({ "type": "title", "title": title }));
        }
    }
}

pub enum Input {
    Message(Message),
    Close,
}

pub enum Outcome {
    Closed,
    /// The engine died and took the webviews with it; only a new process helps.
    Restart { hidden: bool },
}

/// Runs until `handle` returns `false`.
pub fn run(
    mut event_loop: EventLoop<Message>,
    frame: &Frame,
    mut handle: impl FnMut(Input) -> bool,
) -> Outcome {
    let mut outcome = Outcome::Closed;
    event_loop.run_return(|event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let keep_open = match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => handle(Input::Close),
                WindowEvent::Focused(true) => handle(Input::Message(Message::Focused)),
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    frame.layout();
                    frame.remember_place();
                    true
                }
                WindowEvent::Moved(_) => {
                    frame.remember_place();
                    // Keeps device pickers and menus attached to the window.
                    for webview in [&frame.content, &frame.bar] {
                        let _ = unsafe { webview.controller().NotifyParentWindowPositionChanged() };
                    }
                    true
                }
                _ => true,
            },
            Event::UserEvent(Message::Fullscreen(fullscreen)) => {
                frame.set_fullscreen(fullscreen);
                true
            }
            Event::UserEvent(Message::Crashed(crash)) => match crash {
                Crash::Engine => {
                    log::write("the browser engine crashed");
                    outcome = Outcome::Restart { hidden: !frame.window.is_visible() };
                    handle(Input::Message(Message::Request(Request::Quit)));
                    false
                }
                Crash::Page => {
                    frame.revive_page();
                    true
                }
                Crash::Bar => {
                    let _ = frame.bar.reload();
                    true
                }
            },
            Event::UserEvent(message) => handle(Input::Message(message)),
            _ => true,
        };
        if !keep_open {
            *control_flow = ControlFlow::Exit;
        }
    });
    outcome
}
