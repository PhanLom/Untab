//! Looks at a site before its app exists: name and icon.

use crate::{
    config::{host_of, normalize_url},
    icon::to_base64,
    site::{self, Candidate},
};
use serde_json::{json, Value};
use std::ffi::c_void;
use windows::{
    core::{w, Error, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{Networking::WinHttp::*, UI::Shell::UrlCombineW},
};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0";

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Handle> {
        if handle.is_null() { Err(Error::from_thread()) } else { Ok(Handle(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

pub struct Response {
    /// Address after redirects.
    url: String,
    mime: String,
    pub body: Vec<u8>,
}

/// Downloads at most `limit` bytes; anything larger is cut off there.
pub fn get(url: &str, limit: usize) -> Result<Response> {
    let wide: Vec<u16> = url.encode_utf16().collect();
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        dwExtraInfoLength: u32::MAX,
        ..Default::default()
    };
    unsafe {
        WinHttpCrackUrl(&wide, 0, &mut parts)?;
        let text = |start: PWSTR, length: u32| {
            if start.is_null() {
                return String::new();
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(start.0, length as usize))
        };
        let host = text(parts.lpszHostName, parts.dwHostNameLength);
        let mut path = text(parts.lpszUrlPath, parts.dwUrlPathLength);
        path += &text(parts.lpszExtraInfo, parts.dwExtraInfoLength);
        let path = path.split('#').next().unwrap_or_default();

        let session = Handle::new(WinHttpOpen(
            &HSTRING::from(USER_AGENT),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000)?;
        let connection =
            Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), parts.nPort, 0))?;
        let secure = parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) },
        ))?;
        let headers: Vec<u16> =
            "Accept: text/html,image/png,image/svg+xml,*/*;q=0.8\r\nAccept-Language: en"
                .encode_utf16()
                .collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let mut status = 0u32;
        let mut length = 4;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut length,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(Error::new(windows::Win32::Foundation::E_FAIL, format!("HTTP {status}")));
        }
        let mut mime = [0u16; 128];
        let mut length = size_of_val(&mime) as u32;
        let mime = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_TYPE,
            PCWSTR::null(),
            Some(mime.as_mut_ptr().cast()),
            &mut length,
            std::ptr::null_mut(),
        )
        .map(|()| String::from_utf16_lossy(&mime[..length as usize / 2]))
        .unwrap_or_default();
        let mut address = [0u16; 2048];
        let mut length = size_of_val(&address) as u32;
        let address = WinHttpQueryOption(
            request.0,
            WINHTTP_OPTION_URL,
            Some(address.as_mut_ptr().cast()),
            &mut length,
        )
        .map(|()| String::from_utf16_lossy(&address[..length as usize / 2]))
        .unwrap_or_else(|_| url.to_string());

        let mut body = Vec::new();
        let mut buffer = vec![0u8; 32 * 1024];
        while body.len() < limit {
            let mut read = 0;
            let size = buffer.len() as u32;
            WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), size, &mut read)?;
            if read == 0 {
                break;
            }
            body.extend(&buffer[..read as usize]);
        }
        Ok(Response {
            url: address.trim_end_matches('\0').to_string(),
            mime: mime.split(';').next().unwrap_or_default().trim().to_ascii_lowercase(),
            body,
        })
    }
}

/// Resolves a link found on a page. Only web addresses come back.
fn resolve(base: &str, href: &str) -> Option<String> {
    let mut buffer = [0u16; 2084];
    let mut length = buffer.len() as u32;
    unsafe {
        UrlCombineW(
            &HSTRING::from(base),
            &HSTRING::from(href),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
            0,
        )
        .ok()?;
    }
    let url = String::from_utf16_lossy(&buffer[..length as usize]);
    if url.starts_with("http") { normalize_url(&url) } else { None }
}

fn image_type(response: &Response) -> Option<&'static str> {
    let body = &response.body;
    if body.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if body.starts_with(&[0, 0, 1, 0]) {
        Some("image/x-icon")
    } else if body.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if body.starts_with(b"GIF8") {
        Some("image/gif")
    } else if body.starts_with(b"RIFF") && body.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if response.mime == "image/svg+xml" {
        Some("image/svg+xml")
    } else {
        None
    }
}

/// Never fails: whatever could not be found is simply missing.
pub fn look_up(url: &str) -> Value {
    let mut names = Vec::new();
    let mut icons: Vec<(String, u32)> = Vec::new();
    let mut add = |base: &str, found: Vec<Candidate>| {
        icons.extend(
            found.into_iter().filter_map(|c| Some((resolve(base, &c.href)?, c.score))),
        );
    };
    let mut base = url.to_string();
    let reached = match get(url, 3 << 20) {
        Ok(page) => {
            base = page.url;
            let parsed = site::parse_html(&String::from_utf8_lossy(&page.body));
            add(&base, parsed.icons);
            let manifest = parsed
                .manifest
                .and_then(|href| resolve(&base, &href))
                .and_then(|address| get(&address, 1 << 20).ok());
            if let Some(manifest) = manifest {
                let text = String::from_utf8_lossy(&manifest.body);
                if let Some((found, icons)) = site::parse_manifest(&text) {
                    names.extend(found);
                    add(&manifest.url, icons);
                }
            }
            names.extend(parsed.names);
            true
        }
        Err(error) => {
            crate::log::write(&format!("look up {}: {error}", host_of(url)));
            false
        }
    };
    add(&base, vec![Candidate { href: "/favicon.ico".into(), score: 8 }]);
    icons.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    icons.dedup_by(|a, b| a.0 == b.0);

    // Several, because the interface may be unable to decode the first.
    let mut images = Vec::new();
    for (address, _) in icons.iter().take(if reached { 6 } else { 1 }) {
        if images.len() == 2 {
            break;
        }
        if let Ok(response) = get(address, 2 << 20) {
            if let Some(mime) = image_type(&response) {
                images.push(format!("data:{mime};base64,{}", to_base64(&response.body)));
            }
        }
    }
    let name = names.into_iter().find(|name| !name.trim().is_empty()).unwrap_or_default();
    json!({ "reached": reached, "name": name, "icons": images })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        let base = "https://a.com/x/y.html?q";
        assert_eq!(resolve(base, "../i.png").as_deref(), Some("https://a.com/i.png"));
        assert_eq!(resolve(base, "//b.com/i.png").as_deref(), Some("https://b.com/i.png"));
        assert_eq!(resolve(base, "/i.png?v=1").as_deref(), Some("https://a.com/i.png?v=1"));
        assert_eq!(resolve(base, "file:///c:/x"), None);
        assert_eq!(resolve(base, "javascript:x"), None);
    }

    #[test]
    fn looks_up_a_site() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/app/", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4096];
                let read = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..read]).to_string();
                let (status, mime, body): (_, _, &[u8]) =
                    match request.split(' ').nth(1).unwrap_or_default() {
                        "/app/" => ("200 OK", "text/html", b"<title>X</title><link rel=manifest href=m.json><link rel=icon href=/small.png sizes=16x16>"),
                        "/app/m.json" => ("200 OK", "application/json", br#"{"name":"Tool","icons":[{"src":"big.png","sizes":"192x192"}]}"#),
                        "/app/big.png" => ("200 OK", "image/png", b"\x89PNG big"),
                        "/small.png" => ("200 OK", "image/png", b"\x89PNG small"),
                        _ => ("404 Not Found", "text/html", b"no"),
                    };
                let head = format!("HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let found = look_up(&address);
        assert_eq!(found["name"], "Tool");
        assert_eq!(found["reached"], true);
        assert_eq!(found["icons"][0], format!("data:image/png;base64,{}", to_base64(b"\x89PNG big")));
        assert_eq!(found["icons"].as_array().unwrap().len(), 2);
        assert_eq!(look_up("http://127.0.0.1:1/")["reached"], false);
    }
}
