//! Text to links, following the import rules in README.md. Input is
//! untrusted: sizes are capped, only http(s) URLs survive, and every field
//! goes through the same validation as typed input.

use super::{TextLink, TextSection};
use crate::validate::{self, MAX_NAME, MAX_NOTE, MAX_TITLE};
use crate::{Error, Result};

pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_LINKS: usize = 500;

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    /// From a `Potli:` header, a suggestion only.
    pub potli: Option<String>,
    pub sections: Vec<TextSection>,
}

impl Parsed {
    pub fn link_count(&self) -> usize {
        self.sections.iter().map(|s| s.links.len()).sum()
    }
}

pub fn parse(text: &str) -> Result<Parsed> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(Error::Invalid("That text is too long to import".into()));
    }
    let mut out = Parsed::default();
    out.sections.push(TextSection::default());
    // The last line with no link in it, waiting to become a title.
    let mut pending_title: Option<String> = None;
    // Note: and Price: lines belong to the link just above them.
    let mut last_link_open = false;
    let mut count = 0;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            pending_title = None;
            continue;
        }
        if let Some(v) = field(line, "potli") {
            if out.potli.is_none() && count == 0 {
                out.potli = capped(v, MAX_NAME);
            }
            pending_title = None;
            last_link_open = false;
            continue;
        }
        if let Some(v) = field(line, "group") {
            out.sections.push(TextSection {
                group: capped(v, MAX_NAME),
                links: Vec::new(),
            });
            pending_title = None;
            last_link_open = false;
            continue;
        }
        if last_link_open && let Some(link) = last_link(&mut out) {
            if let Some(v) = field(line, "note") {
                if link.note.is_none() {
                    link.note = capped(v, MAX_NOTE);
                }
                continue;
            }
            if let Some(v) = field(line, "price") {
                if link.price.is_none() {
                    link.price = price(v);
                }
                continue;
            }
        }

        let urls = find_urls(line);
        if urls.is_empty() {
            pending_title = Some(line.to_string());
            last_link_open = false;
            continue;
        }
        // Text around the link on its own line beats the line above.
        let mut rest = line.to_string();
        for u in &urls {
            rest = rest.replace(u.as_str(), " ");
        }
        let inline = strip_marker(rest.trim().trim_end_matches([':', '-', '–', '—']).trim());
        let title = if inline.is_empty() {
            pending_title.take().map(|t| strip_marker(&t))
        } else {
            Some(inline)
        };
        for (i, url) in urls.into_iter().enumerate() {
            count += 1;
            if count > MAX_LINKS {
                return Err(Error::Invalid(format!(
                    "That text has more than {MAX_LINKS} links"
                )));
            }
            let section = out
                .sections
                .last_mut()
                .ok_or_else(|| Error::Internal("no section".into()))?;
            section.links.push(TextLink {
                url,
                title: if i == 0 {
                    title.as_deref().and_then(|t| capped(t, MAX_TITLE))
                } else {
                    None
                },
                price: None,
                note: None,
            });
        }
        pending_title = None;
        last_link_open = true;
    }

    // An empty leading section is just the space above the first group.
    if out
        .sections
        .first()
        .is_some_and(|s| s.group.is_none() && s.links.is_empty())
    {
        out.sections.remove(0);
    }
    Ok(out)
}

fn last_link(p: &mut Parsed) -> Option<&mut TextLink> {
    p.sections.last_mut()?.links.last_mut()
}

/// `Name: value` with a case-insensitive name; the value is trimmed.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (k, v) = line.split_once(':')?;
    // "https://..." also has a colon; a field name never has a slash after it.
    if v.starts_with("//") {
        return None;
    }
    k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
}

fn capped(s: &str, max: usize) -> Option<String> {
    let clean: String = s
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let clean: String = clean.chars().take(max).collect();
    (!clean.is_empty()).then_some(clean)
}

/// "₹1,799" or "Rs. 749.00" to a plain decimal, or nothing.
fn price(raw: &str) -> Option<String> {
    let digits: String = raw
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let digits = digits.trim_end_matches(['.', ',']);
    validate::price(Some(digits)).ok().flatten()
}

/// Drops list markers: "1. ", "12) ", "- ", "* ", "• ".
fn strip_marker(s: &str) -> String {
    let t = s.trim();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let rest = if digits > 0 && digits <= 4 {
        let after = &t[digits..];
        match after.strip_prefix(['.', ')']) {
            Some(r) if r.is_empty() || r.starts_with(char::is_whitespace) => r,
            _ => t,
        }
    } else {
        t.strip_prefix(['-', '*', '•'])
            .filter(|r| r.starts_with(char::is_whitespace))
            .unwrap_or(t)
    };
    rest.trim().to_string()
}

/// Every valid http(s) URL in a line, in order.
fn find_urls(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in line.split_whitespace() {
        let lower = word.to_ascii_lowercase();
        let Some(start) = lower.find("https://").or_else(|| lower.find("http://")) else {
            continue;
        };
        // Punctuation that wraps or ends a sentence is not part of the link.
        let candidate = word[start..]
            .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '\'']);
        if let Ok(url) = validate::url(candidate) {
            out.push(url);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::export::to_text;

    fn links(p: &Parsed) -> Vec<&TextLink> {
        p.sections.iter().flat_map(|s| &s.links).collect()
    }

    #[test]
    fn reads_the_readme_example() {
        let text = "Potli: Goa Trip\n\n1. Beach house, Anjuna\nhttps://example.com/stay/123\nNote: check monsoon rates\n\n2. Packing list video\nhttps://example.com/watch/456\n";
        let p = parse(text).unwrap();
        assert_eq!(p.potli.as_deref(), Some("Goa Trip"));
        let l = links(&p);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].title.as_deref(), Some("Beach house, Anjuna"));
        assert_eq!(l[0].note.as_deref(), Some("check monsoon rates"));
        assert_eq!(l[1].title.as_deref(), Some("Packing list video"));
        assert_eq!(l[1].url, "https://example.com/watch/456");
    }

    #[test]
    fn loose_text_still_works() {
        let text =
            "hey check this https://a.com/x. and (https://b.com/y)\nrandom line\n\nhttp://c.com";
        let p = parse(text).unwrap();
        let l = links(&p);
        let urls: Vec<&str> = l.iter().map(|x| x.url.as_str()).collect();
        assert_eq!(
            urls,
            vec!["https://a.com/x", "https://b.com/y", "http://c.com"]
        );
        assert!(
            l[0].title
                .as_deref()
                .is_some_and(|t| t.starts_with("hey check this"))
        );
        assert_eq!(l[1].title, None);
        // A blank line cuts "random line" off from the link below it.
        assert_eq!(l[2].title, None);
        assert_eq!(p.potli, None);
    }

    #[test]
    fn rejects_other_schemes_and_caps_input() {
        let p = parse("javascript:alert(1)\nftp://a.com\nfile:///etc").unwrap();
        assert_eq!(p.link_count(), 0);
        assert!(matches!(
            parse(&"a".repeat(MAX_TEXT_BYTES + 1)),
            Err(Error::Invalid(_))
        ));
        let many = "https://a.com\n".repeat(MAX_LINKS + 1);
        assert!(matches!(parse(&many), Err(Error::Invalid(_))));
    }

    #[test]
    fn reads_prices_and_groups() {
        let text = "Group: Shopping\n\n1. Dry bag\nhttps://a.com\nPrice: ₹1,799\n\n2. Shirt\nhttps://b.com\nPrice: call us";
        let p = parse(text).unwrap();
        assert_eq!(p.sections.len(), 1);
        assert_eq!(p.sections[0].group.as_deref(), Some("Shopping"));
        assert_eq!(p.sections[0].links[0].price.as_deref(), Some("1799"));
        assert_eq!(p.sections[0].links[1].price, None);
    }

    #[test]
    fn strips_markers_only_when_they_are_markers() {
        assert_eq!(strip_marker("12) Shirt"), "Shirt");
        assert_eq!(strip_marker("- Shirt"), "Shirt");
        assert_eq!(strip_marker("2024 trip"), "2024 trip");
        assert_eq!(strip_marker("3.5 litre bag"), "3.5 litre bag");
    }

    #[test]
    fn export_then_import_round_trip() {
        let sections = vec![
            TextSection {
                group: None,
                links: vec![TextLink {
                    url: "https://example.com/stay/123?x=1".into(),
                    title: Some("Beach house, Anjuna".into()),
                    price: Some("6400".into()),
                    note: Some("check monsoon rates".into()),
                }],
            },
            TextSection {
                group: Some("Stay and travel".into()),
                links: vec![
                    TextLink {
                        url: "https://maps.example.com/a".into(),
                        title: Some("Scooter rental: Mapusa".into()),
                        ..Default::default()
                    },
                    TextLink {
                        url: "https://irctc.example.in/b".into(),
                        price: Some("549.50".into()),
                        ..Default::default()
                    },
                ],
            },
            TextSection {
                group: Some("Watch".into()),
                links: vec![TextLink {
                    url: "http://video.example.com/w".into(),
                    title: Some("2. Packing list video".into()),
                    note: Some("Note: inside a note".into()),
                    ..Default::default()
                }],
            },
        ];
        let text = to_text("Goa trip", &sections, "₹");
        let back = parse(&text).unwrap();
        assert_eq!(back.potli.as_deref(), Some("Goa trip"));
        // The title "2. Packing…" survives: only the export's own number is stripped.
        assert_eq!(back.sections, sections);
    }
}
