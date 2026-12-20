//! Finds a site's name and best icon from its HTML and web app manifest.

use serde_json::Value;

#[derive(Debug, Default, PartialEq)]
pub struct Page {
    pub names: Vec<String>,
    pub icons: Vec<Candidate>,
    pub manifest: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub href: String,
    /// Higher is better.
    pub score: u32,
}

/// Larger is better up to 512; beyond that only the download grows.
fn score(sizes: &str, is_svg: bool, fallback: u32) -> u32 {
    if is_svg || sizes.eq_ignore_ascii_case("any") {
        return 400;
    }
    sizes
        .split_whitespace()
        .filter_map(|size| size.split(['x', 'X']).next()?.parse::<u32>().ok())
        .max()
        .map_or(fallback, |size| if size > 512 { 300 } else { size })
}

fn decode_entities(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';').filter(|end| *end <= 10);
        let decoded = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            number => {
                let number = number.strip_prefix('#')?;
                match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => number.parse().ok(),
                }
                .and_then(char::from_u32)
            }
        });
        match (decoded, end) {
            (Some(c), Some(end)) => {
                output.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                output.push('&');
                rest = &rest[1..];
            }
        }
    }
    output + rest
}

/// Reads `name="value"` pairs up to the closing `>`; returns what follows it.
fn attributes(mut rest: &str) -> (Vec<(String, String)>, &str) {
    let mut found = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        match rest.chars().next() {
            None => return (found, ""),
            Some('>') => return (found, &rest[1..]),
            _ => {}
        }
        let end = rest
            .char_indices()
            .skip(1) // a stray "=" may not stall the loop
            .find(|(_, c)| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .map_or(rest.len(), |(index, _)| index);
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            rest = after.trim_start();
            if let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                let end = rest[1..].find(quote).map_or(rest.len(), |end| end + 1);
                value = &rest[1..end];
                rest = rest.get(end + 1..).unwrap_or("");
            } else {
                let end = rest
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(rest.len());
                value = &rest[..end];
                rest = &rest[end..];
            }
        }
        found.push((name, decode_entities(value)));
    }
}

pub fn parse_html(html: &str) -> Page {
    let mut page = Page::default();
    let (mut meta_names, mut title) = (Vec::new(), None);
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
        let tag = rest[..end].to_ascii_lowercase();
        if tag.is_empty() {
            continue;
        }
        let (attributes, after) = attributes(&rest[end..]);
        rest = after;
        let get = |name: &str| {
            attributes.iter().find(|(n, _)| n == name).map_or("", |(_, value)| value.trim())
        };
        match tag.as_str() {
            "script" | "style" => {
                let close = format!("</{tag}");
                let lower = rest.to_ascii_lowercase();
                rest = lower.find(&close).map_or("", |end| &rest[end..]);
            }
            "title" if title.is_none() => {
                let end = rest.find('<').unwrap_or(rest.len());
                title = Some(decode_entities(&rest[..end]));
            }
            "meta" => {
                let key = [get("name"), get("property")].concat().to_ascii_lowercase();
                let order = ["application-name", "apple-mobile-web-app-title", "og:site_name"]
                    .iter()
                    .position(|name| *name == key);
                if let Some(order) = order {
                    meta_names.push((order, get("content").to_string()));
                }
            }
            "link" if !get("href").is_empty() => {
                let rel = get("rel").to_ascii_lowercase();
                let rel: Vec<&str> = rel.split_whitespace().collect();
                let href = get("href").to_string();
                let is_svg = get("type").contains("svg") || href.ends_with(".svg");
                if rel.contains(&"manifest") {
                    page.manifest = Some(href);
                } else if rel.iter().any(|rel| rel.starts_with("apple-touch-icon")) {
                    page.icons.push(Candidate { score: score(get("sizes"), is_svg, 180), href });
                } else if rel.contains(&"icon") {
                    page.icons.push(Candidate { score: score(get("sizes"), is_svg, 32), href });
                }
            }
            _ => {}
        }
    }
    meta_names.sort();
    page.names = meta_names.into_iter().map(|(_, name)| name).collect();
    page.names.extend(title.map(|title| short_title(&title)));
    page
}

/// "Inbox - Mail" style titles put the site's name at either end; the first
/// part is the better guess for a start page.
fn short_title(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = [" - ", " | ", " – ", " — ", " · ", ": "]
        .iter()
        .filter_map(|separator| title.find(separator))
        .min()
        .unwrap_or(title.len());
    title[..end].to_string()
}

/// Returns names and icons; icon addresses are relative to the manifest.
pub fn parse_manifest(json: &str) -> Option<(Vec<String>, Vec<Candidate>)> {
    let manifest: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let text = |value: &Value, key: &str| value[key].as_str().unwrap_or_default().to_string();
    let mut names = vec![text(&manifest, "name"), text(&manifest, "short_name")];
    if names[0].chars().count() > 24 && !names[1].is_empty() {
        names.swap(0, 1);
    }
    let icons = manifest["icons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|icon| icon["src"].is_string())
        .map(|icon| {
            let href = text(icon, "src");
            let is_svg = text(icon, "type").contains("svg") || href.ends_with(".svg");
            let score = score(&text(icon, "sizes"), is_svg, 48);
            // Masked and single-colour variants look wrong as a Windows icon.
            let purpose = text(icon, "purpose");
            let plain = purpose.is_empty() || purpose.split_whitespace().any(|p| p == "any");
            Candidate { href, score: if plain { score + 1 } else { score / 8 } }
        })
        .collect();
    Some((names, icons))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html() {
        let page = parse_html(
            r#"<!doctype html><!-- <title>no</title> --><script>var a="<title>no</title>"</script>
            <link rel="shortcut icon" href=/favicon.ico><LINK REL='icon' sizes="16x16 144x144" href='//cdn.x/a.png?a=1&amp;b=2'/>
            <link rel="apple-touch-icon" href="t.png"><link rel="manifest" href="/m.json" crossorigin>
            <title>Caf&eacute; &amp; Bar &#8211; Home</title><meta property="og:site_name" content="Cafe">"#,
        );
        assert_eq!(page.manifest.as_deref(), Some("/m.json"));
        assert_eq!(page.names, ["Cafe", "Caf&eacute; & Bar"]);
        let icons: Vec<_> = page.icons.iter().map(|i| (i.href.as_str(), i.score)).collect();
        assert_eq!(icons, [("/favicon.ico", 32), ("//cdn.x/a.png?a=1&b=2", 144), ("t.png", 180)]);
    }

    #[test]
    fn broken_html_ends() {
        for html in ["<", "<link", "<link rel=", "<link rel='", "<a ===>", "<!--", "<script>", "&", "<title>&#x;", "<é ї=>"] {
            parse_html(html);
        }
    }

    #[test]
    fn manifest() {
        let (names, icons) = parse_manifest(
            r#"{"name":"A very long name of an application","short_name":"Short","icons":[
            {"src":"a.png","sizes":"192x192"},{"src":"m.png","sizes":"512x512","purpose":"maskable"},
            {"src":"b.svg","sizes":"any"}]}"#,
        )
        .unwrap();
        assert_eq!(names[0], "Short");
        let best = icons.iter().max_by_key(|icon| icon.score).unwrap();
        assert_eq!(best.href, "b.svg");
        assert!(parse_manifest("<html>").is_none());
    }
}
