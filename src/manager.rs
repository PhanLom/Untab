//! The manager: creates, changes and removes apps.

use crate::{
    assets,
    config::{self, App, Draft, Engine, Settings},
    fetch,
    frame::{self, parse, send, BarCommand, Error, Frame, Input, Message, Options, Outcome, Proxy},
    icon::IconData,
    install,
    instance::{self, Request},
    log, shell, update,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs, io,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows::core::HSTRING;

/// Not a valid app id, so it can never clash with one.
pub const ID: &str = "Manager";

/// This is the first start after an update, and nobody has dismissed the news.
static UPDATED: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
enum Command {
    Ready,
    LookUp { ticket: u32, url: String },
    Create { draft: Draft, icon: IconData },
    Update { id: String, draft: Draft, icon: Option<IconData> },
    /// For apps from the first test build, which had no icon.
    SetIcon { id: String, icon: IconData },
    Open { id: String },
    OpenFolder { id: String },
    Remove { id: String },
    CustomizeInterface,
    ResetInterface,
    OpenLanguages,
    SetLanguage { code: String },
    SetUpdates { on: bool },
    CheckUpdates,
    InstallUpdate,
    Restart,
    OpenRelease,
    DismissUpdated,
    OpenSetAside,
    DismissSetAside,
}

fn describe(app: &App) -> Value {
    json!({
        "id": app.id,
        "name": app.name,
        "url": app.url,
        "host": config::host_of(&app.url),
        "shared": app.engine == Engine::Shared,
        "engine": app.engine,
        "close": app.close,
        "links": app.links,
        "desktop": app.desktop,
        "autostart": app.autostart,
        "build": app.build,
        "hasIcon": app.dir().join("icon.ico").exists(),
        "running": instance::is_running(&app.id),
    })
}

fn state() -> Value {
    let settings = Settings::load();
    json!({
        "type": "state",
        "apps": App::list().iter().map(describe).collect::<Vec<_>>(),
        "languages": assets::languages(),
        "language": assets::language(),
        "updates": settings.updates,
        "customized": assets::is_customized(),
        "setAside": settings.set_aside,
        "update": update::news(),
        "updated": UPDATED.load(Ordering::Relaxed),
        "lastCheck": update::last_check(),
        "version": env!("CARGO_PKG_VERSION"),
        "webview": wry::webview_version().unwrap_or_default(),
    })
}

fn save_icon(app: &App, icon: &IconData) -> io::Result<()> {
    let icon = icon.decode()?;
    fs::write(app.dir().join("icon.png"), &icon.png)?;
    fs::write(app.dir().join("icon.ico"), icon.ico())
}

fn create(draft: &Draft, icon: &IconData) -> io::Result<()> {
    let app = App::create(draft)?;
    let installed = save_icon(&app, icon).and_then(|()| install::install(&app.id));
    match installed {
        Ok(app) => launch(&app.id),
        Err(error) => {
            let _ = install::remove(&app.id);
            Err(error)
        }
    }
}

fn change(id: &str, draft: &Draft, icon: Option<&IconData>) -> io::Result<()> {
    let mut app = App::load(id)?;
    app.apply(draft)?;
    if let Some(icon) = icon {
        save_icon(&app, icon)?;
    }
    App::update(id, |app| drop(app.apply(draft)))?;
    install::install(id)?;
    instance::send(id, Request::Reload);
    Ok(())
}

fn launch(id: &str) -> io::Result<()> {
    let app = App::load(id)?;
    if app.exe.is_empty() || !app.exe_path().exists() {
        install::install(id)?;
    }
    let app = App::load(id)?;
    std::process::Command::new(app.exe_path()).current_dir(app.dir()).spawn().map(drop)
}

/// Runs in the background so that the window never freezes.
fn job(proxy: &Proxy, name: &'static str, work: impl FnOnce() -> io::Result<()> + Send + 'static) {
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        let error = work().err().map(|error| {
            log::write(&format!("manager: {error}"));
            error.to_string()
        });
        let _ = proxy.send_event(Message::Job(json!({ "type": "done", "job": name, "error": error })));
        let _ = proxy.send_event(Message::Job(state()));
    });
}

/// Brings apps made by another build of Untab up to date. One that fails
/// does not hold back the others.
fn refresh_apps() -> io::Result<()> {
    install::clean_up();
    let failed: Vec<String> = App::list()
        .into_iter()
        .filter(|app| app.build != *install::BUILD && app.dir().join("icon.ico").exists())
        .filter_map(|app| Some(format!("{}: {}", app.name, install::install(&app.id).err()?)))
        .collect();
    if failed.is_empty() { Ok(()) } else { Err(io::Error::other(failed.join("; "))) }
}

/// What the installer needs done after an update that opens no window.
pub fn refresh() -> io::Result<()> {
    assets::follow_program()?;
    refresh_apps()
}

/// Without a connection this stays silent, unless somebody asked for it.
fn look_for_update(proxy: &Proxy, asked: bool) {
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        let tell = |message| drop(proxy.send_event(Message::Job(message)));
        let error = update::look(&|| tell(state())).err().map(|error| {
            log::write(&format!("cannot update: {error}"));
            error.to_string()
        });
        if asked {
            tell(json!({ "type": "checked", "error": error }));
        }
        tell(state());
    });
}

/// For windows that stay open for days.
fn keep_looking_for_updates(proxy: &Proxy) {
    let proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60 * 60));
        if update::is_due() {
            look_for_update(&proxy, false);
        }
    });
}

fn remember_version() {
    let settings = Settings::load();
    let version = env!("CARGO_PKG_VERSION");
    if settings.seen.as_deref() != Some(version) {
        UPDATED.store(settings.seen.is_some(), Ordering::Relaxed);
        let _ = Settings { seen: Some(version.into()), ..settings }.save();
    }
}

fn handle(command: Command, frame: &Frame, proxy: &Proxy) {
    let show = || send(&frame.content, "untab.receive", &state());
    match command {
        Command::Ready => {
            log::write("manager ready");
            show();
            if Settings::load().updates {
                look_for_update(proxy, false);
            }
        }
        Command::LookUp { ticket, url } => {
            let proxy = proxy.clone();
            std::thread::spawn(move || {
                let mut found = match config::normalize_url(&url) {
                    Some(url) => fetch::look_up(&url),
                    None => json!({ "invalid": true }),
                };
                found["type"] = "found".into();
                found["ticket"] = ticket.into();
                let _ = proxy.send_event(Message::Job(found));
            });
        }
        Command::Create { draft, icon } => job(proxy, "create", move || create(&draft, &icon)),
        Command::Update { id, draft, icon } => {
            job(proxy, "update", move || change(&id, &draft, icon.as_ref()));
        }
        Command::SetIcon { id, icon } => job(proxy, "set-icon", move || {
            save_icon(&App::load(&id)?, &icon)?;
            install::install(&id).map(drop)
        }),
        Command::Open { id } => job(proxy, "open", move || launch(&id)),
        Command::Remove { id } => job(proxy, "remove", move || install::remove(&id)),
        Command::OpenFolder { id } => {
            if let Ok(app) = App::load(&id) {
                shell::open(&HSTRING::from(app.dir().as_path()));
            }
        }
        Command::CustomizeInterface => {
            if let Err(error) = assets::export("ui") {
                log::write(&format!("cannot copy the interface: {error}"));
            }
            shell::open(&HSTRING::from(config::data_dir().join("ui").as_path()));
            show();
        }
        Command::ResetInterface => {
            assets::reset();
            let _ = frame.bar.reload();
            let _ = frame.content.reload();
        }
        Command::OpenLanguages => {
            let _ = assets::export("locales");
            shell::open(&HSTRING::from(config::data_dir().join("locales").as_path()));
        }
        Command::SetLanguage { code } => {
            let _ = Settings { language: Some(code), ..Settings::load() }.save();
            let _ = frame.bar.reload();
            let _ = frame.content.reload();
        }
        Command::SetUpdates { on } => {
            let _ = Settings { updates: on, ..Settings::load() }.save();
            if on {
                look_for_update(proxy, false);
            }
        }
        Command::CheckUpdates => look_for_update(proxy, true),
        Command::InstallUpdate => {
            let restart = proxy.clone();
            job(proxy, "install-update", move || {
                update::install()?;
                let _ = restart.send_event(Message::Job(json!({ "type": "restart" })));
                Ok(())
            });
        }
        Command::Restart => {
            let _ = proxy.send_event(Message::Job(json!({ "type": "restart" })));
        }
        Command::DismissUpdated => {
            UPDATED.store(false, Ordering::Relaxed);
            show();
        }
        Command::OpenRelease => shell::open(&update::PAGE.into()),
        Command::OpenSetAside => {
            if let Some(version) = Settings::load().set_aside {
                shell::open(&HSTRING::from(config::data_dir().join("old").join(version).as_path()));
            }
        }
        Command::DismissSetAside => {
            let _ = Settings { set_aside: None, ..Settings::load() }.save();
            show();
        }
    }
}

pub fn run() -> Result<Outcome, Error> {
    log::write(&format!("manager {}", env!("CARGO_PKG_VERSION")));
    if let Err(error) = assets::follow_program() {
        log::write(&format!("cannot update the interface files: {error}"));
    }
    remember_version();
    let event_loop = frame::event_loop();
    let proxy = event_loop.create_proxy();
    let options = Options {
        id: ID,
        name: "Untab",
        size: (920.0, 660.0),
        geometry: None,
        data_folder: config::data_dir().join("manager"),
        profile: None,
    };
    let frame = Frame::new(&event_loop, options, |builder, proxy| {
        frame::interface(builder, "manager.html", proxy, Message::Content)
    })?;
    frame.show();
    job(&proxy, "refresh", refresh_apps);
    keep_looking_for_updates(&proxy);

    Ok(frame::run(event_loop, &frame, |input| {
        let message = match input {
            Input::Close => return false,
            Input::Message(message) => message,
        };
        match message {
            Message::Bar(text) => {
                if let Some(command) = parse::<BarCommand>(&text) {
                    if matches!(command, BarCommand::Ready) {
                        frame.tell_bar(json!({ "type": "state", "app": false, "name": "Untab" }));
                    }
                    return frame.command(&command);
                }
            }
            Message::Content(text) => match serde_json::from_str(&text) {
                Ok(command) => handle(command, &frame, &proxy),
                Err(error) => log::write(&format!("manager: bad command: {error}")),
            },
            Message::Job(result) if result["type"] == "restart" => {
                update::restart_after_close();
                return false;
            }
            Message::Job(result) => send(&frame.content, "untab.receive", &result),
            Message::Focused => send(&frame.content, "window.untab?.receive", &state()),
            Message::Request(Request::Show) => frame.show(),
            Message::Request(Request::Quit) => return false,
            _ => {}
        }
        true
    }))
}
