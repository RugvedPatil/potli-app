//! Potli to text, readable in any chat app and importable by `parse`.

use super::TextSection;

/// `currency` is the symbol shown before prices, such as "₹".
pub fn to_text(potli: &str, sections: &[TextSection], currency: &str) -> String {
    let mut out = format!("Potli: {}\n", one_line(potli));
    // Numbering runs through the whole potli, as on screen.
    let mut n = 0;
    for section in sections {
        if section.links.is_empty() {
            continue;
        }
        if let Some(g) = &section.group {
            out.push_str(&format!("\nGroup: {}\n", one_line(g)));
        }
        for link in &section.links {
            n += 1;
            out.push('\n');
            match link
                .title
                .as_deref()
                .map(one_line)
                .filter(|t| !t.is_empty())
            {
                Some(t) => out.push_str(&format!("{n}. {t}\n{}\n", link.url)),
                None => out.push_str(&format!("{n}. {}\n", link.url)),
            }
            if let Some(p) = &link.price {
                out.push_str(&format!("Price: {currency}{p}\n"));
            }
            if let Some(note) = link.note.as_deref().map(one_line).filter(|t| !t.is_empty()) {
                out.push_str(&format!("Note: {note}\n"));
            }
        }
    }
    out
}

/// A line break inside a field would split it into two fields on import.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::TextLink;

    #[test]
    fn matches_the_readme_format() {
        let sections = vec![
            TextSection {
                group: None,
                links: vec![TextLink {
                    url: "https://example.com/stay/123".into(),
                    title: Some("Beach house, Anjuna".into()),
                    price: Some("6400".into()),
                    note: Some("check\nmonsoon rates".into()),
                }],
            },
            TextSection {
                group: Some("Empty".into()),
                links: vec![],
            },
            TextSection {
                group: Some("Watch".into()),
                links: vec![TextLink {
                    url: "https://example.com/watch/456".into(),
                    ..Default::default()
                }],
            },
        ];
        assert_eq!(
            to_text("Goa Trip", &sections, "₹"),
            "Potli: Goa Trip\n\
             \n1. Beach house, Anjuna\nhttps://example.com/stay/123\nPrice: ₹6400\nNote: check monsoon rates\n\
             \nGroup: Watch\n\
             \n2. https://example.com/watch/456\n"
        );
    }
}
