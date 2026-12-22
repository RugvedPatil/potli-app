use crate::{Error, Result};

pub const MAX_URL: usize = 2048;
pub const MAX_NAME: usize = 100;
pub const MAX_TITLE: usize = 300;
pub const MAX_NOTE: usize = 2000;
pub const MAX_PRICE: usize = 50;
pub const MAX_EMOJI: usize = 16;
pub const MAX_COLOR: usize = 16;

/// Accepts only http(s) URLs with a host. Anything else could launch an
/// arbitrary intent or script when opened.
pub fn url(raw: &str) -> Result<String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(Error::Invalid("Link is empty".into()));
    }
    if s.len() > MAX_URL {
        return Err(Error::Invalid(format!(
            "Link is longer than {MAX_URL} characters"
        )));
    }
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Invalid(
            "Link contains spaces or control characters".into(),
        ));
    }
    let lower = s.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err(Error::Invalid(
            "Only http and https links are allowed".into(),
        ));
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('@') || host.starts_with(':') {
        return Err(Error::Invalid("Link has no host".into()));
    }
    Ok(s.to_string())
}

/// Required text: trimmed, non-empty, capped.
pub fn required(field: &str, raw: &str, max: usize) -> Result<String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(Error::Invalid(format!("{field} is empty")));
    }
    capped(field, s, max)?;
    Ok(s.to_string())
}

/// Optional text: trimmed, blank becomes None, capped.
pub fn optional(field: &str, raw: Option<&str>, max: usize) -> Result<Option<String>> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => {
            capped(field, s, max)?;
            Ok(Some(s.to_string()))
        }
    }
}

/// Price as a plain decimal so totals can be summed in SQL. Commas and spaces
/// are dropped ("6,400" becomes "6400"); up to two decimal places.
pub fn price(raw: Option<&str>) -> Result<Option<String>> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let cleaned: String = s
        .chars()
        .filter(|c| *c != ',' && !c.is_whitespace())
        .collect();
    let bad = || Error::Invalid("Price must be a number, like 6400 or 6400.50".into());
    if cleaned.len() > MAX_PRICE {
        return Err(bad());
    }
    let (whole, frac) = match cleaned.split_once('.') {
        Some((w, f)) if !f.is_empty() => (w, f),
        Some(_) => return Err(bad()),
        None => (cleaned.as_str(), ""),
    };
    let digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(frac) || frac.len() > 2 {
        return Err(bad());
    }
    Ok(Some(cleaned))
}

fn capped(field: &str, s: &str, max: usize) -> Result<()> {
    if s.chars().count() > max {
        return Err(Error::Invalid(format!(
            "{field} is longer than {max} characters"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https() {
        assert_eq!(
            url(" https://example.com/a?b=1 ").unwrap(),
            "https://example.com/a?b=1"
        );
        assert!(url("http://example.com").is_ok());
        assert!(url("HTTPS://Example.com").is_ok());
    }

    #[test]
    fn rejects_other_schemes() {
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "intent://x#Intent;end",
            "content://a",
            "ftp://example.com",
            "example.com",
        ] {
            assert!(url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_empty_host_spaces_and_long() {
        assert!(url("https://").is_err());
        assert!(url("https:///path").is_err());
        assert!(url("https://exa mple.com").is_err());
        assert!(url("").is_err());
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL));
        assert!(url(&long).is_err());
    }

    #[test]
    fn optional_trims_and_blanks() {
        assert_eq!(optional("Note", Some("  "), 10).unwrap(), None);
        assert_eq!(optional("Note", None, 10).unwrap(), None);
        assert_eq!(
            optional("Note", Some(" hi "), 10).unwrap(),
            Some("hi".into())
        );
        assert!(optional("Note", Some("abcdefghijk"), 10).is_err());
    }

    #[test]
    fn price_accepts_plain_numbers() {
        assert_eq!(price(Some(" 6,400 ")).unwrap(), Some("6400".into()));
        assert_eq!(price(Some("0.99")).unwrap(), Some("0.99".into()));
        assert_eq!(price(Some("")).unwrap(), None);
        assert_eq!(price(None).unwrap(), None);
    }

    #[test]
    fn price_rejects_non_numbers() {
        for bad in ["₹6400", "abc", "1.", ".5", "1.234", "-5", "1e3", "1.2.3"] {
            assert!(price(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn required_rejects_blank() {
        assert!(required("Name", "   ", 10).is_err());
        assert_eq!(required("Name", " Goa ", 10).unwrap(), "Goa");
    }
}
