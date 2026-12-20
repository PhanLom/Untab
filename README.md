# Untab

Turns websites into standalone Windows apps. Each app has its own window, its own
process and its own logins, so closing your browser never closes it.

**Status: early test build.** It exists to check that hardware tools (WebUSB, Web
Serial) and sign-in work before the rest is built. No tray, shortcuts or installer yet.

## Use

1. Run `untab.exe` and add a site.
2. Press **+** in the title bar, then click anything on the page to pin it there.
   Pinned buttons click the real ones; pinned text stays up to date.
3. Press **+** again and click a pinned item to remove it.

Open an app directly with `untab.exe --app <id>`, where the id is the name of its
folder in `%LOCALAPPDATA%\Untab\apps`. Diagnostics go to `%LOCALAPPDATA%\Untab\untab.log`.

## Change the interface

The interface is plain HTML, CSS and JavaScript. Edit the files in `ui` next to
`untab.exe` and reopen the window. No rebuild needed.

| File | What it is |
| --- | --- |
| `ui/titlebar.*` | Title bar of every window |
| `ui/home.*` | Window with the list of apps |
| `ui/site.js` | Script inside each site that mirrors pinned elements |
| `locales/en.json` | All texts |

## Build

Needs Rust 1.92+ and the Visual Studio C++ Build Tools.

```
cargo build --release
```

The WebView2 Runtime comes with Windows 11 and current Windows 10.

## License

MIT
