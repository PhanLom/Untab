<div align="center">

<img src="assets/untab.svg" width="104" alt="Untab icon" />

# Untab

**Turn any website into a real Windows app.**

Its own program, icon, shortcuts and logins.<br />
Close your browser with all its tabs: the app stays open.

[![Download for Windows](https://img.shields.io/badge/Download_for_Windows-B8560A?style=for-the-badge)](https://github.com/PhanLom/Untab/releases/latest/download/Untab-Setup.exe)

[![Release](https://img.shields.io/github/v/release/PhanLom/Untab?display_name=release&style=flat-square&label=release&color=B8560A)](https://github.com/PhanLom/Untab/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/PhanLom/Untab/build-and-release.yml?branch=main&style=flat-square&label=build)](https://github.com/PhanLom/Untab/actions/workflows/build-and-release.yml)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10_%7C_11-0078D6?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-WebView2-B7410E?style=flat-square&logo=rust&logoColor=white)
[![License: MIT](https://img.shields.io/badge/license-MIT-555?style=flat-square)](LICENSE)

[Features](#-features) · [Install](#-install) · [Make it yours](#-make-it-yours) · [How it works](#-how-it-works) · [Build](#-build) · [Українською](README.uk.md)

</div>

<br />

<p align="center">
  <img src="docs/images/demo.gif" width="860" alt="Buttons and the track name are clicked on a music site and move into the window's title bar, where they keep working" />
</p>

<p align="center"><sub>Click something on the page and it moves into the title bar. The buttons keep working, the text stays up to date.</sub></p>

## ✨ Features

| | |
|---|---|
| 🪟 **A program, not a tab** | Every app has its own `.exe`, folder, taskbar button, Start menu entry and a line in *Installed apps* |
| 🧩 **A title bar you build** | Pin buttons and text from the site, add back, reload or keep-on-top, reorder everything, follow the site's color |
| 👥 **Several accounts** | Logins are separate in every app, so the same site can be open under two accounts |
| 🎧 **Tray and autostart** | Keep music or chats running after you close the window, or start them with Windows |
| 🔌 **USB and serial devices** | WebUSB, Web Serial and WebHID work, so browser-based hardware tools do too |
| 🛟 **Looks after itself** | Reopens an app if its engine crashes, and updates itself |
| 🎨 **Your own CSS and JavaScript** | Change how any site looks and behaves |
| 🪶 **Small** | The installer is under 1 MB. The engine is WebView2, which Windows already has |

<table align="center">
  <tr>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/manager-dark.png">
        <img src="docs/images/manager-light.png" width="410" alt="Untab window with a grid of six apps">
      </picture>
      <br /><sub><b>All your apps in one place</b></sub>
    </td>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
        <img src="docs/images/settings-light.png" width="410" alt="Settings of an app: address, name, icon, what closing the window does">
      </picture>
      <br /><sub><b>Each with its own settings</b></sub>
    </td>
  </tr>
</table>

<p align="center"><sub>The interface is real, the sites in the pictures are made up.</sub></p>

## 📦 Install

1. Download [**Untab-Setup.exe**](https://github.com/PhanLom/Untab/releases/latest/download/Untab-Setup.exe) and run it. It asks for the language, shortcuts and folder. No administrator rights needed.
2. Press **Add app** and enter an address. Untab finds the name and icon.
3. Press **Create app**. It opens, and it is in your Start menu.

Prefer not to install? [untab.exe](https://github.com/PhanLom/Untab/releases/latest/download/untab.exe) runs on its own.

> [!NOTE]
> The files are not signed yet, so Windows may warn about an unknown publisher.

To remove an app, use its menu in Untab or *Settings > Apps > Installed apps*. Its logins and data go with it.

## 🎛 Make it yours

| What | How |
|---|---|
| **Title bar** | Press the pencil in the app's window, click things on the page, drag them into order |
| **One site** | Choose *Open folder* in the app's menu, then edit `custom.css` and `custom.js` |
| **Untab itself** | *Preferences > Edit files* opens the HTML, CSS and JavaScript of every window. No rebuild, just reopen it |
| **Language** | English and Ukrainian are built in. For another one, choose *Preferences > Add a language*, copy `en.json` to for example `pl.json` and translate it |

## 🧭 How it works

```mermaid
flowchart LR
    M["Untab<br/>manager"] -->|creates| A["Music.exe"]
    M -->|creates| B["Mail.exe"]
    M -->|creates| C["Router.exe"]

    subgraph S["One shared engine"]
        A
        B
    end
    subgraph O["An engine of its own"]
        C
    end

    S --- P1[("Music logins")]
    S --- P2[("Mail logins")]
    O --- P3[("Router logins")]
```

- **No link to your browser.** An app is a separate program with a separate engine process. Nothing you do in Chrome or Edge affects it.
- **One program file.** `Music.exe` and `Mail.exe` are exact copies of `untab.exe` that know their app by the folder they are in. The icon comes from the shortcut and the window.
- **Two kinds of isolation.** Apps can share one engine to save memory, or have their own. Logins are separate either way.
- **Real clicks.** A button in the title bar counts as a click on the page itself. That is why it can open device pickers, which sites only allow after a click.
- **Names.** The volume mixer shows each app under its own name and icon. In Task Manager the engine is always `msedgewebview2.exe`: that program belongs to Microsoft, is signed, and is the same for every app on the computer. The *Processes* tab groups it under the app.
- **Updates.** Untab asks GitHub for a new release when you open it, and once a day while an app is running. It checks the download and installs it in the background without closing anything; Untab and running apps use the new version the next time you start them. You can turn this off in *Preferences*.
- **Memory.** Untab itself is light, but a site needs as much memory as it would in a browser.

<details>
<summary><b>Where things are</b></summary>

```text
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
├─ old                files you edited for an earlier version
└─ untab.log          errors and host names, never full addresses
```

</details>

> [!TIP]
> Some services may refuse to sign you in inside an embedded browser. Untab does not try to get around that.

## 🛠 Build

Needs Rust 1.92 or newer and the Visual Studio C++ Build Tools.

```powershell
cargo build --release
cargo test
```

<details>
<summary><b>Full test and installer</b></summary>

This also installs a test app in your own Start menu, desktop and registry, opens it in a real window and removes it:

```powershell
cargo test -- --ignored --test-threads=1
```

The installer is made with [NSIS](https://nsis.sourceforge.io):

```powershell
makensis -DVERSION=0.2.0 -DFILES=..\target\release installer\untab.nsi
```

</details>

<details>
<summary><b>Code map</b></summary>

| File | Job |
|---|---|
| `src/main.rs` | Decides whether this copy is the manager or an app |
| `src/manager.rs` | The window that creates, changes and removes apps |
| `src/app.rs` | The window of one app |
| `src/frame.rs` | What both windows share: frame, title bar, fullscreen |
| `src/install.rs` | Makes an app part of Windows, and removes it |
| `src/audio.rs` | The name and icon of an app in the volume mixer |
| `src/icon.rs` | Turns any image into a Windows icon |
| `src/shell.rs` | Shortcuts, registry, message boxes |
| `src/fetch.rs`, `src/site.rs` | Finds a site's name and icon |
| `src/instance.rs` | One window per app |
| `src/update.rs` | Finds and installs new versions |
| `ui/`, `locales/` | The interface |
| `tests/smoke.rs` | Installs, opens, crashes and removes an app for real |
| `scripts/` | What to build, its version, virus scan and release notes |

</details>

## 🤝 Contributing

Bug reports, ideas and translations are welcome in [Issues](https://github.com/PhanLom/Untab/issues).

1. Branch from `main` and push. GitHub Actions tests it on Windows, opens a real app, scans the files with Microsoft Defender and publishes a **test build**: a pre-release that names its branch.
2. When you are happy with it, merge into `main`.
3. The run on `main` publishes the release and removes the test builds of merged branches. Untab only offers releases as updates, never test builds.

Changes to `*.md`, `docs/` and `LICENSE` alone do not start a build.

The version is `major.minor` from `Cargo.toml` plus the number of the run. *What's new* comes from the last paragraph of commit messages:

```text
feat: follow the site's color

Release-note: The title bar can match the color of the site.
```

## 📄 License

[MIT](LICENSE) · Inspired by Spider for GNOME
