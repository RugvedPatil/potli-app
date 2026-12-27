//! The one network call in Potli (CLAUDE.md section 5): fetch a link's page,
//! read its title, price and picture addresses, then fetch those pictures.
//!
//! Safety rails, all enforced here rather than trusted to callers:
//! - http and https only, checked before the first request;
//! - every DNS answer is filtered to public addresses, and the connection
//!   uses only those, so redirects and DNS rebinding cannot reach the
//!   user's own network;
//! - no proxy from the environment, no cookies (the feature is not built);
//! - capped time, redirects, header size, page and picture size.

use std::io::{self, Read};
use std::time::Duration;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, ResponseExt};

use super::image::{MAX_IMAGE_BYTES, sniff};
use super::net::is_public;
use super::parse::parse_html;
use super::store::Found;
use crate::validate;
use crate::{Error, Result};

/// Big pages are cut, not refused. Shop pages run to megabytes and put the
/// product photo well past the head, so the cap is generous.
const MAX_HTML_BYTES: u64 = 3 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: u32 = 5;
/// The most common desktop Chrome string, as Chrome itself reduces it. Shops
/// refuse unknown agents, and a string millions of browsers send says less
/// about the user than a Potli-specific one would.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ACCEPT_HTML: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";

/// Fetches a page and up to `max_images` of its pictures. Fails only if the
/// page itself cannot be read; pictures that fail are skipped.
pub fn fetch(url: &str, max_images: usize) -> Result<Found> {
    let url = validate::url(url)?;
    let agent = agent();

    let mut page = agent
        .get(&url)
        .header("Accept", ACCEPT_HTML)
        .header("Accept-Language", "en-IN,en;q=0.9")
        .header("Upgrade-Insecure-Requests", "1")
        .call()
        .map_err(network)?;
    let final_url = page.get_uri().to_string();
    let is_html = page
        .body()
        .mime_type()
        .is_some_and(|m| m == "text/html" || m == "application/xhtml+xml");
    if !is_html {
        return Ok(Found::default());
    }
    let html = read_capped(page.body_mut().as_reader(), MAX_HTML_BYTES).map_err(network_io)?;
    let text = String::from_utf8_lossy(&html);
    if is_bot_wall(&text) {
        return Err(Error::Network(
            "the site asked for a captcha instead of showing the page".into(),
        ));
    }
    let meta = parse_html(&text, &final_url);

    // Addresses are tried in order until enough pictures load, so one dead
    // picture does not cost the user the next one.
    let mut images = Vec::new();
    for src in &meta.images {
        if images.len() >= max_images {
            break;
        }
        if let Some(bytes) = fetch_image(&agent, src, &final_url) {
            images.push(bytes);
        }
    }
    // No page picture at all: the site's own icon beats an empty tile.
    if images.is_empty() && max_images > 0 {
        images.extend(
            meta.icons
                .iter()
                .find_map(|src| fetch_image(&agent, src, &final_url)),
        );
    }
    Ok(Found {
        title: meta.title,
        price: meta.price,
        currency: meta.currency,
        images,
    })
}

/// `page` goes out as Referer, as a browser would send it: image CDNs often
/// refuse pictures requested from nowhere.
fn fetch_image(agent: &Agent, src: &str, page: &str) -> Option<Vec<u8>> {
    let mut resp = agent
        .get(src)
        .header(
            "Accept",
            "image/webp,image/png,image/jpeg,image/gif,image/x-icon",
        )
        .header("Referer", page)
        .call()
        .ok()?;
    // One byte over the cap tells "too big" apart from "exactly the cap".
    let bytes = read_capped(resp.body_mut().as_reader(), MAX_IMAGE_BYTES as u64 + 1).ok()?;
    (bytes.len() <= MAX_IMAGE_BYTES && sniff(&bytes).is_some()).then_some(bytes)
}

fn read_capped(reader: impl Read, cap: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    reader.take(cap).read_to_end(&mut out)?;
    Ok(out)
}

fn agent() -> Agent {
    let config = Agent::config_builder()
        .https_only(false)
        .proxy(None)
        .timeout_global(Some(TIMEOUT))
        .max_redirects(MAX_REDIRECTS)
        .max_response_header_size(64 * 1024)
        .user_agent(USER_AGENT)
        .build();
    Agent::with_parts(config, DefaultConnector::default(), PublicOnly::default())
}

fn network(e: ureq::Error) -> Error {
    match e {
        ureq::Error::StatusCode(403 | 429 | 503) => {
            Error::Network("the site blocked it (some shops refuse automatic previews)".into())
        }
        ureq::Error::StatusCode(code) => Error::Network(format!("the site answered {code}")),
        other => Error::Network(other.to_string()),
    }
}

/// Pages that came back 200 but are a robot check, not the product.
fn is_bot_wall(html: &str) -> bool {
    let head: String = html
        .chars()
        .take(20_000)
        .collect::<String>()
        .to_ascii_lowercase();
    head.contains("/errors/validatecaptcha") || head.contains("captcha-delivery.com")
}

fn network_io(e: io::Error) -> Error {
    Error::Network(e.to_string())
}

/// System DNS, minus every answer that is not a public internet address.
#[derive(Debug, Default)]
struct PublicOnly(DefaultResolver);

impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let mut kept = self.empty();
        for addr in all.iter().filter(|a| is_public(a.ip())) {
            kept.push(*addr);
        }
        if kept.is_empty() {
            return Err(ureq::Error::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "link points to a local network address",
            )));
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No real network in tests: these cases fail before any packet leaves.

    #[test]
    fn refuses_non_http_before_connecting() {
        assert!(matches!(
            fetch("file:///etc/passwd", 1),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            fetch("javascript:alert(1)", 1),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn refuses_local_addresses() {
        for url in [
            "http://127.0.0.1:1/",
            "http://192.168.1.1/",
            "http://[::1]:1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://localhost:1/",
        ] {
            match fetch(url, 1) {
                Err(Error::Network(msg)) => assert!(msg.contains("local network"), "{url}: {msg}"),
                other => panic!("{url}: expected a local-address refusal, got {other:?}"),
            }
        }
    }

    #[test]
    fn spots_captcha_pages() {
        assert!(is_bot_wall(r#"<form action="/errors/validateCaptcha">"#));
        assert!(!is_bot_wall("<title>Shirt</title>"));
    }

    #[test]
    fn read_capped_cuts_long_input() {
        let data = [7u8; 100];
        assert_eq!(read_capped(&data[..], 10).unwrap().len(), 10);
        assert_eq!(read_capped(&data[..], 1000).unwrap().len(), 100);
    }
}

/// Manual check against a real site; never runs in the normal test pass.
/// `POTLI_LIVE_URL=https://… cargo test --offline -p potli-core live_fetch -- --ignored --nocapture`
#[cfg(test)]
mod live {
    #[test]
    #[ignore = "contacts a real website"]
    fn live_fetch() {
        let url = std::env::var("POTLI_LIVE_URL").expect("set POTLI_LIVE_URL");
        match super::fetch(&url, crate::preview::parse::MAX_IMAGES) {
            Ok(f) => {
                println!("title:    {:?}", f.title);
                println!("price:    {:?} {:?}", f.price, f.currency);
                println!(
                    "pictures: {:?}",
                    f.images.iter().map(Vec::len).collect::<Vec<_>>()
                );
            }
            Err(e) => println!("error:    {e}"),
        }
    }

    /// Saves the raw page to POTLI_LIVE_DUMP so the markup can be inspected.
    #[test]
    #[ignore = "contacts a real website"]
    fn live_dump() {
        let url = std::env::var("POTLI_LIVE_URL").expect("set POTLI_LIVE_URL");
        let out = std::env::var("POTLI_LIVE_DUMP").expect("set POTLI_LIVE_DUMP");
        let agent = super::agent();
        let req = agent
            .get(&url)
            .header("Accept", super::ACCEPT_HTML)
            .header("Accept-Language", "en-IN,en;q=0.9")
            .header("Upgrade-Insecure-Requests", "1");
        let mut resp = match req.call() {
            Ok(r) => r,
            Err(e) => {
                println!("error:    {e}");
                return;
            }
        };
        println!("status:   {}", resp.status());
        for (k, v) in resp.headers() {
            println!("header:   {k}: {v:?}");
        }
        let html = super::read_capped(resp.body_mut().as_reader(), super::MAX_HTML_BYTES).unwrap();
        println!("bytes:    {}", html.len());
        std::fs::write(out, html).unwrap();
    }
}
