//! Reads a page title and preview image address out of raw HTML.
//! Pure text work: no network, no database. Input is untrusted, so every
//! output is length-capped and image addresses must pass `validate::url`.

use crate::validate::{self, MAX_TITLE};

#[derive(Debug, Default, PartialEq)]
pub struct PageMeta {
    pub title: Option<String>,
    pub image: Option<String>,
}

/// `base_url` is the final page address after redirects, used to resolve
/// relative image links.
pub fn parse_html(html: &str, base_url: &str) -> PageMeta {
    let mut og_title = None;
    let mut tw_title = None;
    let mut og_image = None;
    let mut tw_image = None;
    let mut link_image = None;
    let mut doc_title = None;

    let lower = html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find('<') {
        let start = pos + rel;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = &html[start + 1..end];
        let tag_lower = &lower[start + 1..end];
        pos = end + 1;

        if tag_lower.starts_with("meta") && is_boundary(tag_lower, 4) {
            let attrs = attributes(&tag[4..]);
            let key = attr(&attrs, "property").or_else(|| attr(&attrs, "name"));
            let content = attr(&attrs, "content");
            if let (Some(key), Some(content)) = (key, content) {
                match key.to_ascii_lowercase().as_str() {
                    "og:title" => set_once(&mut og_title, content),
                    "twitter:title" => set_once(&mut tw_title, content),
                    "og:image" | "og:image:url" | "og:image:secure_url" => {
                        set_once(&mut og_image, content)
                    }
                    "twitter:image" | "twitter:image:src" => set_once(&mut tw_image, content),
                    _ => {}
                }
            }
        } else if tag_lower.starts_with("link") && is_boundary(tag_lower, 4) {
            let attrs = attributes(&tag[4..]);
            let is_image_src = attr(&attrs, "rel").is_some_and(|r| {
                r.split_ascii_whitespace()
                    .any(|t| t.eq_ignore_ascii_case("image_src"))
            });
            if is_image_src && let Some(href) = attr(&attrs, "href") {
                set_once(&mut link_image, href);
            }
        } else if doc_title.is_none()
            && tag_lower.starts_with("title")
            && is_boundary(tag_lower, 5)
            && let Some(close) = lower[pos..].find("</title")
        {
            doc_title = Some(html[pos..pos + close].to_string());
            pos += close;
        }
    }

    let title = [og_title, tw_title, doc_title]
        .into_iter()
        .flatten()
        .map(|t| clean_text(&t))
        .find(|t| !t.is_empty());
    let image = [og_image, tw_image, link_image]
        .into_iter()
        .flatten()
        .find_map(|href| resolve(base_url, &decode_entities(href.trim())));

    PageMeta { title, image }
}

fn is_boundary(tag: &str, at: usize) -> bool {
    tag[at..]
        .chars()
        .next()
        .is_none_or(|c| c.is_ascii_whitespace() || c == '/')
}

fn set_once(slot: &mut Option<String>, value: String) {
    if slot.is_none() && !value.trim().is_empty() {
        *slot = Some(value);
    }
}

fn attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
}

/// Splits `a="x" b='y' c=z d` into lowercase names and raw values.
fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        let name_start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' && chars[i] != '/' {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let name: String = chars[name_start..i]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
                let quote = chars[i];
                i += 1;
                let v_start = i;
                while i < chars.len() && chars[i] != quote {
                    i += 1;
                }
                value = chars[v_start..i].iter().collect();
                i += 1;
            } else {
                let v_start = i;
                while i < chars.len() && !chars[i].is_whitespace() {
                    i += 1;
                }
                value = chars[v_start..i].iter().collect();
            }
        }
        out.push((name, value));
    }
    out
}

/// Entities, collapsed whitespace, no control characters, capped length.
fn clean_text(raw: &str) -> String {
    let decoded = decode_entities(raw);
    let collapsed = decoded
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    collapsed.chars().take(MAX_TITLE).collect()
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        // Entities are short; a far-off ';' is not ours.
        let semi = after.find(';').filter(|&n| n <= 10);
        let decoded = semi.and_then(|n| entity(&after[..n]));
        match (semi, decoded) {
            (Some(n), Some(c)) => {
                out.push(c);
                rest = &after[n + 1..];
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "ndash" => Some('–'),
        "mdash" => Some('—'),
        "hellip" => Some('…'),
        "rsquo" => Some('’'),
        "lsquo" => Some('‘'),
        "rdquo" => Some('”'),
        "ldquo" => Some('“'),
        _ => {
            let num = name.strip_prefix('#')?;
            let code = match num.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => num.parse().ok()?,
            };
            char::from_u32(code).filter(|c| !c.is_control())
        }
    }
}

/// Resolves `href` against `base` and keeps it only if it is a valid http(s) URL.
pub fn resolve(base: &str, href: &str) -> Option<String> {
    if href.is_empty() {
        return None;
    }
    let lower = href.to_ascii_lowercase();
    let absolute = if lower.starts_with("http://") || lower.starts_with("https://") {
        href.to_string()
    } else if href.starts_with("//") {
        format!("{}:{href}", scheme(base)?)
    } else if has_scheme(&lower) {
        // data:, javascript:, ftp: and friends.
        return None;
    } else if href.starts_with('/') {
        format!("{}{href}", origin(base)?)
    } else {
        let path_base = base.split(['?', '#']).next()?;
        let origin = origin(base)?;
        let dir = match path_base[origin.len()..].rfind('/') {
            Some(i) => &path_base[..origin.len() + i + 1],
            None => path_base,
        };
        if dir.len() == origin.len() {
            format!("{origin}/{href}")
        } else {
            format!("{dir}{href}")
        }
    };
    validate::url(&absolute).ok()
}

fn has_scheme(lower: &str) -> bool {
    match lower.find(':') {
        Some(i) => {
            let s = &lower[..i];
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        }
        None => false,
    }
}

fn scheme(base: &str) -> Option<&str> {
    let i = base.find("://")?;
    Some(&base[..i])
}

/// `https://host:port` with no path.
fn origin(base: &str) -> Option<&str> {
    let start = base.find("://")? + 3;
    let end = base[start..]
        .find(['/', '?', '#'])
        .map_or(base.len(), |i| start + i);
    Some(&base[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://shop.example.com/items/42?ref=x";

    #[test]
    fn prefers_og_over_twitter_over_title() {
        let html = r#"<html><head>
            <title>Doc title</title>
            <meta name="twitter:title" content="Tw title">
            <meta property="og:title" content="OG &amp; title">
            <meta property="og:image" content="/img/a.jpg">
        </head></html>"#;
        let m = parse_html(html, BASE);
        assert_eq!(m.title.as_deref(), Some("OG & title"));
        assert_eq!(
            m.image.as_deref(),
            Some("https://shop.example.com/img/a.jpg")
        );
    }

    #[test]
    fn falls_back_to_title_tag_and_cleans_it() {
        let html = "<TITLE>\n  Beach house,\tAnjuna &#8211; Stay  </TITLE>";
        let m = parse_html(html, BASE);
        assert_eq!(m.title.as_deref(), Some("Beach house, Anjuna – Stay"));
        assert_eq!(m.image, None);
    }

    #[test]
    fn handles_attribute_order_quotes_and_case() {
        let html = "<META content='https://cdn.example.com/x.png' PROPERTY=og:image>";
        let m = parse_html(html, BASE);
        assert_eq!(m.image.as_deref(), Some("https://cdn.example.com/x.png"));
    }

    #[test]
    fn uses_twitter_then_link_image_src() {
        let a = parse_html(
            r#"<meta name="twitter:image" content="https://a.com/t.png">"#,
            BASE,
        );
        assert_eq!(a.image.as_deref(), Some("https://a.com/t.png"));
        let b = parse_html(r#"<link rel="image_src" href="pic.jpg">"#, BASE);
        assert_eq!(
            b.image.as_deref(),
            Some("https://shop.example.com/items/pic.jpg")
        );
    }

    #[test]
    fn rejects_dangerous_image_schemes() {
        for href in [
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
            "file:///etc/x",
            "ftp://a.com/x.png",
        ] {
            let html = format!(r#"<meta property="og:image" content="{href}">"#);
            assert_eq!(parse_html(&html, BASE).image, None, "{href}");
        }
    }

    #[test]
    fn caps_title_and_strips_controls() {
        let long = "a".repeat(1000);
        let m = parse_html(&format!("<title>{long}</title>"), BASE);
        assert_eq!(m.title.map(|t| t.chars().count()), Some(MAX_TITLE));
        let m = parse_html("<title>a\u{0007}b</title>", BASE);
        assert_eq!(m.title.as_deref(), Some("a b"));
    }

    #[test]
    fn ignores_lookalike_tags_and_broken_html() {
        let m = parse_html(
            "<metadata content='x' property='og:title'><title>Real",
            BASE,
        );
        assert_eq!(m.title, None);
        assert_eq!(
            parse_html("<meta property=\"og:title\" content=\"x", BASE),
            PageMeta::default()
        );
        assert_eq!(parse_html("", BASE), PageMeta::default());
    }

    #[test]
    fn resolves_relative_forms() {
        assert_eq!(
            resolve(BASE, "//cdn.x.com/a.png").as_deref(),
            Some("https://cdn.x.com/a.png")
        );
        assert_eq!(
            resolve(BASE, "/a.png").as_deref(),
            Some("https://shop.example.com/a.png")
        );
        assert_eq!(
            resolve(BASE, "a.png").as_deref(),
            Some("https://shop.example.com/items/a.png")
        );
        assert_eq!(
            resolve("https://x.com", "a.png").as_deref(),
            Some("https://x.com/a.png")
        );
        assert_eq!(resolve(BASE, ""), None);
    }

    #[test]
    fn unknown_entities_stay_literal() {
        assert_eq!(
            decode_entities("Tom &unknown; & Jerry &#0;"),
            "Tom &unknown; & Jerry &#0;"
        );
        assert_eq!(decode_entities("&#x41;&#66;"), "AB");
    }
}
