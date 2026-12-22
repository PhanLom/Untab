//! Starts the real program, lets it install an app, opens that app and
//! removes everything again. Needs a desktop session and the WebView2 Runtime:
//!
//! `cargo test --test smoke -- --ignored --nocapture`
//!
//! `UNTAB_EXE` selects another program than the one cargo just built.

use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

struct Sandbox {
    exe: PathBuf,
    local: PathBuf,
}

impl Sandbox {
    fn data(&self) -> PathBuf {
        self.local.join("Untab")
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command.env("LOCALAPPDATA", &self.local);
        command
    }

    fn start(&self, program: &Path) -> Running {
        Running(self.command(program).spawn().unwrap())
    }

    fn log(&self) -> String {
        fs::read_to_string(self.data().join("untab.log")).unwrap_or_default()
    }

    /// Polls, because every step happens in another process.
    fn wait_for<T>(&self, what: &str, mut check: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(found) = check() {
                println!("{what}: {:.1} s", start.elapsed().as_secs_f32());
                return found;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "no {what}\n--- untab.log\n{}",
                self.log(),
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn wait_for_log(&self, text: &str) -> String {
        self.wait_for(text, || self.log().lines().find(|l| l.contains(text)).map(String::from))
    }
}

/// Ends the browser engine of an app the hard way, like a crash would.
fn kill_engine_of(app: &Child) {
    let script = format!(
        "$engines = @(Get-CimInstance Win32_Process -Filter 'ParentProcessId={}' | \
         Where-Object Name -eq 'msedgewebview2.exe'); \
         if (!$engines) {{ exit 1 }}; $engines | ForEach-Object {{ Stop-Process -Force $_.ProcessId }}",
        app.id(),
    );
    let killed = Command::new("powershell").args(["-NoProfile", "-Command", &script]).status();
    assert!(killed.unwrap().success(), "the app has no engine to kill");
}

fn serve_a_page() -> u16 {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.read(&mut [0; 4096]);
            let page = "<!doctype html><title>Smoke test</title><button id=b>Press</button>";
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                page.len(),
            );
        }
    });
    port
}

#[test]
#[ignore]
fn installs_opens_and_removes_an_app() {
    let exe = std::env::var_os("UNTAB_EXE")
        .map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_untab")), PathBuf::from);
    let exe = fs::canonicalize(&exe).unwrap_or_else(|error| panic!("{}: {error}", exe.display()));
    let local = std::env::temp_dir().join(format!("untab-smoke-{}", std::process::id()));
    let sandbox = Sandbox { exe, local };

    // An app without a program, as if made by an older build.
    let folder = sandbox.data().join("apps").join("app-smoke");
    fs::create_dir_all(&folder).unwrap();
    let settings = format!(r#"{{"name":"Untab smoke test","url":"http://127.0.0.1:{}/"}}"#, serve_a_page());
    fs::write(folder.join("app.json"), settings).unwrap();
    fs::write(folder.join("icon.ico"), include_bytes!("../assets/untab.ico")).unwrap();

    let mut manager = sandbox.start(&sandbox.exe);
    sandbox.wait_for_log("manager ready");
    let program = folder.join("Untab smoke test.exe");
    sandbox.wait_for("installed app", || {
        let settings = fs::read_to_string(folder.join("app.json")).ok()?;
        (program.exists() && settings.contains(r#""build": ""#) && !settings.contains(r#""build": """#)).then_some(())
    });
    assert!(manager.0.try_wait().unwrap().is_none(), "the manager quit\n{}", sandbox.log());

    let mut app = sandbox.start(&program);
    let loaded = sandbox.wait_for_log("loaded 127.0.0.1");
    for capability in ["usb=true", "serial=true", "hid=true", "secure=true"] {
        assert!(loaded.contains(capability), "{loaded}");
    }
    sandbox.wait_for_log("title bar ready");
    assert!(app.0.try_wait().unwrap().is_none(), "the app quit\n{}", sandbox.log());

    kill_engine_of(&app.0);
    sandbox.wait_for_log("restarting after an engine crash");
    sandbox.wait_for("app opened again", || {
        (sandbox.log().matches("loaded 127.0.0.1").count() >= 2).then_some(())
    });

    let removed = sandbox.command(&sandbox.exe).arg("--remove-everything").status().unwrap();
    assert!(removed.success());
    sandbox.wait_for("removed app", || (!program.exists()).then_some(()));
    sandbox.wait_for("closed windows", || {
        (app.0.try_wait().unwrap().is_some() && manager.0.try_wait().unwrap().is_some()).then_some(())
    });
    let _ = fs::remove_dir_all(&sandbox.local);
}
