# Untab

Turns websites into Windows apps.

Every app you create is a program of its own: its own `.exe` with the site's icon,
Start menu and desktop shortcuts, taskbar button, logins, and an entry in
*Settings > Apps > Installed apps*. Closing your browser never closes it.

Built with Rust and WebView2, the browser engine that comes with Windows.

## Download

Get `Untab-Setup.exe` from the [latest release](https://github.com/PhanLom/Untab/releases/latest).
It installs for the current user and needs no administrator rights.

## Features

- **Title bar you can build yourself.** Press the pencil, click anything on the page
  and it moves into the title bar: buttons keep working, text stays up to date. Add
  back, forward, reload, start page and keep-on-top buttons, reorder everything,
  and pick a color or follow the site's.
- **Separate logins** for every app. Use *Add another account* for a second one.
- **Runs in the tray** if you want, and can start with Windows.
- **USB and serial devices** work where the site supports them (WebUSB, Web Serial, WebHID).
- **Your own CSS and JavaScript** for each site.
- **Open interface.** Every window is plain HTML you can edit without rebuilding.

## Where things are

```
%LOCALAPPDATA%\Untab
├─ apps\<id>          one folder per app
│  ├─ <Name>.exe
│  ├─ app.json        settings and title bar
│  ├─ custom.css      your changes to the site
│  ├─ custom.js
│  └─ profile         logins, if the app has its own engine
├─ shared             logins of apps that share an engine
├─ ui                 your copy of the interface, if you edit it
├─ locales            your translations
└─ untab.log          errors and host names, never full addresses
```

To translate Untab, choose *Preferences > Add a language*, copy `en.json` to for example
`uk.json`, and change the texts. Set `"language"` to the name of the language.

## Build

Needs Rust 1.92 or newer and the Visual Studio C++ Build Tools.

```
cargo build --release
cargo test
```

`cargo test -- --ignored --test-threads=1` also installs and removes a test app in your
own Start menu, desktop and registry, and opens it in a real window.

The installer is made with [NSIS](https://nsis.sourceforge.io):

```
makensis -DVERSION=0.1.0 -DFILES=..\target\release installer\untab.nsi
```

## Changes and releases

1. Make a branch from `main` and push it. GitHub Actions tests it on Windows, opens a
   real app, and keeps the program and installer with the run for 7 days.
2. If the run is green, merge the branch into `main`.
3. The run on `main` publishes a release with `Untab-Setup.exe` and `untab.exe`.

Changes to `*.md`, `docs/` and `LICENSE` alone do not start a build.

The version is `major.minor` from `Cargo.toml` plus the number of the run. Text for
*What's new* comes from the last paragraph of commit messages:

```
feat: follow the site's color

Release-note: The title bar can match the color of the site.
```

## Code

| File | Job |
| --- | --- |
| `src/main.rs` | Decides whether this copy is the manager or an app |
| `src/manager.rs` | The window that creates, changes and removes apps |
| `src/app.rs` | The window of one app |
| `src/frame.rs` | What both windows share: frame, title bar, fullscreen |
| `src/install.rs` | Makes an app part of Windows, and removes it |
| `src/exe.rs`, `src/icon.rs` | The program file with its own name and icon |
| `src/shell.rs` | Shortcuts, registry, message boxes |
| `src/fetch.rs`, `src/site.rs` | Finds a site's name and icon |
| `src/instance.rs` | One window per app |
| `ui/`, `locales/` | The interface |
| `tests/smoke.rs` | Installs, opens and removes an app for real |
| `scripts/` | What to build, its version and release notes |

## License

MIT
