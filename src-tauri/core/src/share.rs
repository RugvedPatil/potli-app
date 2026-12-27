//! Joins the database to the text format: reads a potli in display order
//! and hands it to `text::export`, which knows nothing about SQLite.

use rusqlite::Connection;

use crate::models::{Kind, Link};
use crate::text::{TextLink, TextSection, export};
use crate::{Result, groups, links, potlis};

/// The potli as share text. `currency` is the symbol put before prices.
pub fn potli_text(conn: &Connection, potli_id: i64, currency: &str) -> Result<String> {
    let potli = potlis::get(conn, potli_id)?;
    // Nothing leaves a locked potli as text.
    crate::lock::require_unlocked(conn, potli_id)?;
    // The share format is a list of links; photos and notes have no URL.
    let all: Vec<Link> = links::list(conn, potli_id)?
        .into_iter()
        .filter(|l| l.kind == Kind::Link)
        .collect();
    let as_text = |l: &Link| TextLink {
        url: l.url.clone(),
        title: l.title.clone(),
        price: l.price.clone(),
        note: l.note.clone(),
    };
    // Same order as the potli screen: ungrouped links first, then each group.
    let mut sections = vec![TextSection {
        group: None,
        links: all
            .iter()
            .filter(|l| l.group_id.is_none())
            .map(as_text)
            .collect(),
    }];
    for g in groups::list(conn, potli_id)? {
        sections.push(TextSection {
            group: Some(g.name.clone()),
            links: all
                .iter()
                .filter(|l| l.group_id == Some(g.id))
                .map(as_text)
                .collect(),
        });
    }
    Ok(export::to_text(&potli.name, &sections, currency))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::models::NewLink;
    use crate::potlis::INBOX_ID;

    #[test]
    fn follows_screen_order() {
        let mut conn = open_in_memory().unwrap();
        let add = |conn: &Connection, url: &str, title: &str| {
            links::add(
                conn,
                &NewLink {
                    kind: crate::models::Kind::Link,
                    potli_id: INBOX_ID,
                    group_id: None,
                    url: url.into(),
                    title: Some(title.into()),
                    note: None,
                    price: None,
                },
            )
            .unwrap()
            .id
        };
        let a = add(&conn, "https://a.com", "A");
        add(&conn, "https://b.com", "B");
        groups::create(&mut conn, INBOX_ID, "Later", &[a]).unwrap();
        let text = potli_text(&conn, INBOX_ID, "₹").unwrap();
        assert_eq!(
            text,
            "Potli: Inbox\n\n1. B\nhttps://b.com\n\nGroup: Later\n\n2. A\nhttps://a.com\n"
        );
    }
}
