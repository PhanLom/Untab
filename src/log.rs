//! Small diagnostic log. Only host names are ever written, never full URLs.

use std::io::Write;

pub fn write(message: &str) {
    let path = crate::config::data_dir().join("untab.log");
    let _ = std::fs::create_dir_all(crate::config::data_dir());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(file, "{seconds} [{}] {message}", std::process::id());
    }
}

pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        write(&format!("panic: {info}"));
        crate::platform::error_box(&format!("Untab crashed: {info}"));
    }));
}
