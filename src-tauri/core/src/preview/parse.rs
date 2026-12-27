//! Reads a page's title, price and preview image addresses out of raw HTML.
//! Pure text work: no network, no database. Input is untrusted, so every
//! output is length-capped and image addresses must pass `validate::url`.

use crate::validate::{self, MAX_TITLE};

/// Pictures offered to the user to choose from; more is just more fetching.
pub const MAX_IMAGES: usize = 3;
/// JSON-LD blocks bigger than this are skipped, not parsed.
const MAX_JSON_LD: usize = 256 * 1024;

#[derive(Debug, Default, PartialEq)]
pub struct PageMeta {
    pub title: Option<String>,
    /// Best first, deduplicated, at most `MAX_IMAGES`.
    pub images: Vec<String>,
    /// A plain decimal that passes `validate::price`.
    pub price: Option<String>,
    /// ISO 4217 code such as "INR"; a price without one is not trusted.
    pub currency: Option<String>,
    /// Site icons, largest first, ending with /favicon.ico. Used only when no
    /// picture above loads, so a link still gets something recognisable.
    pub icons: Vec<String>,
}

/// `base_url` is the final page address after redirects, used to resolve
/// relative image links.
pub fn parse_html(html: &str, base_url: &str) -> PageMeta {
    let mut og_title = None;
    let mut tw_title = None;
    let mut og_images: Vec<String> = Vec::new();
    let mut tw_image = None;
    let mut link_image = None;
    // (size, href); apple-touch icons are 180px PNGs, so they rank as large.
    let mut icon_links: Vec<(u32, String)> = Vec::new();
    let mut doc_title = None;
    let mut meta_title = None;
    // Shops that skip og:image still mark the product photo (Amazon's
    // data-old-hires / data-a-hires, schema.org itemprop="image").
    let mut product_images: Vec<String> = Vec::new();
    let mut meta_price = None;
    let mut meta_currency = None;
    let mut prop_price = None;
    let mut prop_currency = None;
    let mut ld_offer: Option<(String, String)> = None;
    // Amazon has no price meta tags; its buy box carries the price in hidden
    // form fields, e.g. items[0.base][customerVisiblePrice][amount].
    let mut form_price = None;
    let mut form_currency = None;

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
                    "title" => set_once(&mut meta_title, content),
                    "og:image" | "og:image:url" | "og:image:secure_url" => {
                        if og_images.len() < MAX_IMAGES * 2 && !content.trim().is_empty() {
                            og_images.push(content)
                        }
                    }
                    "twitter:image" | "twitter:image:src" => set_once(&mut tw_image, content),
                    "product:price:amount" | "og:price:amount" => {
                        set_once(&mut meta_price, content)
                    }
                    "product:price:currency" | "og:price:currency" => {
                        set_once(&mut meta_currency, content)
                    }
                    _ => {}
                }
            }
            read_itemprop(&attrs, &mut prop_price, &mut prop_currency);
        } else if tag_lower.starts_with("script")
            && is_boundary(tag_lower, 6)
            && tag_lower.contains("application/ld+json")
            && let Some(close) = lower[pos..].find("</script")
        {
            if ld_offer.is_none() && close <= MAX_JSON_LD {
                ld_offer = json_ld_offer(&html[pos..pos + close]);
            }
            pos += close;
        } else if tag_lower.starts_with("input")
            && is_boundary(tag_lower, 5)
            && tag_lower.contains("customervisibleprice")
        {
            let attrs = attributes(&tag[5..]);
            if let (Some(name), Some(value)) = (attr(&attrs, "name"), attr(&attrs, "value")) {
                let name = name.to_ascii_lowercase();
                if name.ends_with("[customervisibleprice][amount]") {
                    set_once(&mut form_price, value);
                } else if name.ends_with("[customervisibleprice][currencycode]") {
                    set_once(&mut form_currency, value);
                }
            }
        } else if tag_lower.starts_with("img")
            && is_boundary(tag_lower, 3)
            && (tag_lower.contains("data-old-hires")
                || tag_lower.contains("data-a-hires")
                || tag_lower.contains("itemprop"))
        {
            let attrs = attributes(&tag[3..]);
            let src = ["data-old-hires", "data-a-hires"]
                .into_iter()
                .find_map(|k| attr(&attrs, k).filter(|v| !v.trim().is_empty()))
                .or_else(|| {
                    attr(&attrs, "itemprop")
                        .filter(|p| p.eq_ignore_ascii_case("image"))
                        .and_then(|_| attr(&attrs, "src"))
                });
            if let Some(src) = src
                && product_images.len() < MAX_IMAGES * 2
            {
                product_images.push(src);
            }
            read_itemprop(&attrs, &mut prop_price, &mut prop_currency);
        } else if tag_lower.contains("itemprop") {
            let name_len = tag_lower
                .find(|c: char| c.is_ascii_whitespace())
                .unwrap_or(tag_lower.len());
            let attrs = attributes(&tag[name_len..]);
            read_itemprop(&attrs, &mut prop_price, &mut prop_currency);
        } else if tag_lower.starts_with("link") && is_boundary(tag_lower, 4) {
            let attrs = attributes(&tag[4..]);
            let is_image_src = attr(&attrs, "rel").is_some_and(|r| {
                r.split_ascii_whitespace()
                    .any(|t| t.eq_ignore_ascii_case("image_src"))
            });
            let rel = attr(&attrs, "rel").unwrap_or_default().to_ascii_lowercase();
            let href = attr(&attrs, "href");
            if is_image_src && let Some(href) = href {
                set_once(&mut link_image, href);
            } else if let Some(href) = href
                && icon_links.len() < 16
                && let Some(size) = icon_size(&rel, attr(&attrs, "sizes").as_deref())
            {
                icon_links.push((size, href));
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

    let title = [og_title, tw_title, meta_title, doc_title]
        .into_iter()
        .flatten()
        .map(|t| clean_text(&t))
        .find(|t| !t.is_empty());
    let mut images: Vec<String> = Vec::new();
    for href in og_images
        .into_iter()
        .chain(tw_image)
        .chain(link_image)
        .chain(product_images)
    {
        if images.len() == MAX_IMAGES {
            break;
        }
        if let Some(url) = resolve(base_url, &decode_entities(href.trim()))
            && !images.contains(&url)
        {
            images.push(url);
        }
    }

    // Stable sort keeps page order among icons of equal size.
    icon_links.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    let mut icons: Vec<String> = Vec::new();
    for href in icon_links
        .into_iter()
        .map(|(_, h)| h)
        .chain(std::iter::once("/favicon.ico".to_string()))
    {
        if icons.len() == MAX_IMAGES {
            break;
        }
        let Some(url) = resolve(base_url, &decode_entities(href.trim())) else {
            continue;
        };
        // SVG is never accepted as a picture, so do not spend a request on it.
        if !url.to_ascii_lowercase().ends_with(".svg") && !icons.contains(&url) {
            icons.push(url);
        }
    }

    // A price counts only with its own currency, so a "$49" never becomes "₹49".
    let (price, currency) = [
        meta_price.zip(meta_currency),
        ld_offer,
        prop_price.zip(prop_currency),
        form_price.zip(form_currency),
    ]
    .into_iter()
    .flatten()
    .find_map(|(p, c)| Some((clean_price(&p)?, clean_currency(&c)?)))
    .unzip();

    PageMeta {
        title,
        images,
        price,
        currency,
        icons,
    }
}

/// Rank for a `<link rel=…>` that names a site icon, or None if it is not one.
/// Missing sizes count as small (favicons) except apple-touch, which is 180px
/// by convention.
fn icon_size(rel: &str, sizes: Option<&str>) -> Option<u32> {
    let tokens: Vec<&str> = rel.split_ascii_whitespace().collect();
    let apple = tokens
        .iter()
        .any(|t| *t == "apple-touch-icon" || *t == "apple-touch-icon-precomposed");
    if !apple && !tokens.contains(&"icon") {
        return None;
    }
    let declared = sizes
        .unwrap_or_default()
        .split_ascii_whitespace()
        .filter_map(|s| {
            s.to_ascii_lowercase()
                .split('x')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .max();
    Some(declared.unwrap_or(if apple { 180 } else { 16 }))
}

fn read_itemprop(
    attrs: &[(String, String)],
    price: &mut Option<String>,
    currency: &mut Option<String>,
) {
    let Some(prop) = attr(attrs, "itemprop") else {
        return;
    };
    let Some(content) = attr(attrs, "content") else {
        return;
    };
    match prop.to_ascii_lowercase().as_str() {
        "price" | "lowprice" => set_once(price, content),
        "pricecurrency" => set_once(currency, content),
        _ => {}
    }
}

/// First `{price | lowPrice, priceCurrency}` pair anywhere in a JSON-LD block.
fn json_ld_offer(raw: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    find_offer(&value, 0)
}

fn find_offer(v: &serde_json::Value, depth: u32) -> Option<(String, String)> {
    use serde_json::Value;
    // Real pages nest a few levels; a deep tree is not worth walking.
    if depth > 8 {
        return None;
    }
    match v {
        Value::Object(map) => {
            let price = map.get("price").or_else(|| map.get("lowPrice"));
            if let (Some(p), Some(Value::String(c))) = (price, map.get("priceCurrency")) {
                let p = match p {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                };
                if let Some(p) = p {
                    return Some((p, c.clone()));
                }
            }
            map.values().find_map(|x| find_offer(x, depth + 1))
        }
        Value::Array(items) => items.iter().find_map(|x| find_offer(x, depth + 1)),
        _ => None,
    }
}

/// "₹1,799.00" or "1799" to "1799"; anything that is not a plain amount is dropped.
fn clean_price(raw: &str) -> Option<String> {
    let kept: String = decode_entities(raw)
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let kept = kept.replace(',', "");
    let trimmed = match kept.split_once('.') {
        Some((whole, frac)) if frac.chars().all(|c| c == '0') => whole.to_string(),
        _ => kept,
    };
    if trimmed.is_empty() || trimmed.trim_start_matches('0').is_empty() {
        return None;
    }
    validate::price(Some(&trimmed)).ok().flatten()
}

fn clean_currency(raw: &str) -> Option<String> {
    let c = raw.trim().to_ascii_uppercase();
    (c.len() == 3 && c.chars().all(|ch| ch.is_ascii_uppercase())).then_some(c)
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
        assert_eq!(m.images, vec!["https://shop.example.com/img/a.jpg"]);
    }

    #[test]
    fn falls_back_to_title_tag_and_cleans_it() {
        let html = "<TITLE>\n  Beach house,\tAnjuna &#8211; Stay  </TITLE>";
        let m = parse_html(html, BASE);
        assert_eq!(m.title.as_deref(), Some("Beach house, Anjuna – Stay"));
        assert!(m.images.is_empty());
    }

    #[test]
    fn handles_attribute_order_quotes_and_case() {
        let html = "<META content='https://cdn.example.com/x.png' PROPERTY=og:image>";
        let m = parse_html(html, BASE);
        assert_eq!(m.images, vec!["https://cdn.example.com/x.png"]);
    }

    #[test]
    fn ranks_site_icons_and_falls_back_to_favicon_ico() {
        let html = r#"<link rel="icon" href="/f16.png">
            <link rel="icon" type="image/svg+xml" href="/logo.svg">
            <link rel="apple-touch-icon" href="/apple.png">
            <link rel="icon" sizes="32x32" href="/f32.png">"#;
        let m = parse_html(html, BASE);
        assert_eq!(
            m.icons,
            vec![
                "https://shop.example.com/apple.png",
                "https://shop.example.com/f32.png",
                "https://shop.example.com/f16.png",
            ]
        );
        assert!(m.images.is_empty());
        let bare = parse_html("<title>x</title>", BASE);
        assert_eq!(bare.icons, vec!["https://shop.example.com/favicon.ico"]);
    }

    #[test]
    fn uses_twitter_then_link_image_src() {
        let a = parse_html(
            r#"<meta name="twitter:image" content="https://a.com/t.png">"#,
            BASE,
        );
        assert_eq!(a.images, vec!["https://a.com/t.png"]);
        let b = parse_html(r#"<link rel="image_src" href="pic.jpg">"#, BASE);
        assert_eq!(b.images, vec!["https://shop.example.com/items/pic.jpg"]);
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
            assert!(parse_html(&html, BASE).images.is_empty(), "{href}");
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
        // Nothing read but the guessed favicon address.
        let empty = PageMeta {
            icons: vec!["https://shop.example.com/favicon.ico".into()],
            ..PageMeta::default()
        };
        assert_eq!(
            parse_html("<meta property=\"og:title\" content=\"x", BASE),
            empty
        );
        assert_eq!(parse_html("", BASE), empty);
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
    fn collects_up_to_three_distinct_images() {
        let html = r#"
            <meta property="og:image" content="/a.jpg">
            <meta property="og:image" content="/a.jpg">
            <meta property="og:image" content="javascript:x">
            <meta property="og:image" content="/b.jpg">
            <meta name="twitter:image" content="/c.jpg">
            <link rel="image_src" href="/d.jpg">"#;
        let m = parse_html(html, BASE);
        assert_eq!(
            m.images,
            vec![
                "https://shop.example.com/a.jpg",
                "https://shop.example.com/b.jpg",
                "https://shop.example.com/c.jpg"
            ]
        );
    }

    #[test]
    fn reads_price_from_meta() {
        let html = r#"<meta property="product:price:amount" content="1,799.00">
            <meta property="product:price:currency" content="inr">"#;
        let m = parse_html(html, BASE);
        assert_eq!(m.price.as_deref(), Some("1799"));
        assert_eq!(m.currency.as_deref(), Some("INR"));
    }

    #[test]
    fn reads_price_from_json_ld() {
        let html = r#"<script type="application/ld+json">
            {"@context":"https://schema.org","@type":"Product","name":"Towel",
             "offers":[{"@type":"Offer","price":749.5,"priceCurrency":"INR"}]}
            </script>"#;
        let m = parse_html(html, BASE);
        assert_eq!(m.price.as_deref(), Some("749.5"));
        assert_eq!(m.currency.as_deref(), Some("INR"));
    }

    #[test]
    fn reads_price_from_itemprop() {
        let html = r#"<span itemprop="price" content="899">₹899</span>
            <meta itemprop="priceCurrency" content="INR">"#;
        let m = parse_html(html, BASE);
        assert_eq!(m.price.as_deref(), Some("899"));
    }

    #[test]
    fn price_without_currency_or_junk_is_dropped() {
        let no_currency = r#"<meta property="product:price:amount" content="49">"#;
        assert_eq!(parse_html(no_currency, BASE).price, None);
        let junk = r#"<meta property="og:price:amount" content="call us">
            <meta property="og:price:currency" content="USD">"#;
        assert_eq!(parse_html(junk, BASE).price, None);
        let bad_json = r#"<script type="application/ld+json">{nope</script><title>T</title>"#;
        let m = parse_html(bad_json, BASE);
        assert_eq!(m.price, None);
        assert_eq!(m.title.as_deref(), Some("T"));
    }

    #[test]
    fn reads_amazon_style_product_markup() {
        let html = r#"<head><title>Amazon.in: TP-Link EAP225 : Computers</title>
            <meta name="title" content="TP-Link EAP225 Wireless Access Point">
            </head><body>
            <img alt="x" src="data:image/gif;base64,R0lG" data-old-hires="https://m.media-amazon.com/images/I/61a.jpg" id="landingImage">
            <img itemprop="image" src="/p/2.jpg">
            <input type="hidden" name="items[0.base][customerVisiblePrice][displayString]" value="₹6,827.00">
            <input type="hidden" name="items[0.base][customerVisiblePrice][currencyCode]" value="INR">
            <input type="hidden" name="items[0.base][customerVisiblePrice][amount]" value="6827.0">
            </body>"#;
        let m = parse_html(html, BASE);
        assert_eq!(
            m.title.as_deref(),
            Some("TP-Link EAP225 Wireless Access Point")
        );
        assert_eq!(
            m.images,
            vec![
                "https://m.media-amazon.com/images/I/61a.jpg",
                "https://shop.example.com/p/2.jpg"
            ]
        );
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
