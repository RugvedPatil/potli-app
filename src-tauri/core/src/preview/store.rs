//! Saving and reading previews. Knows the database, not the network.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::image::{MAX_IMAGE_BYTES, sniff};
use crate::db::now;
use crate::links;
use crate::models::{Kind, Link, NewLink};
use crate::validate::{self, MAX_TITLE};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStats {
    /// Links with no saved picture.
    pub missing: i64,
    /// Total bytes of saved pictures.
    pub bytes: i64,
}

/// What a fetch found. Any part may be missing.
#[derive(Debug, Default)]
pub struct Found {
    pub title: Option<String>,
    pub price: Option<String>,
    pub currency: Option<String>,
    /// Checked pictures, best first.
    pub images: Vec<Vec<u8>>,
}

/// Stores a fetch result in one transaction. Title and price only fill empty
/// fields: what the user typed always wins. The price is used only when the
/// page's currency is the user's. Images are re-checked here so nothing
/// unverified reaches the database whatever the caller did.
pub fn save(conn: &mut Connection, link_id: i64, found: &Found, currency: &str) -> Result<Link> {
    let title = match found.title.as_deref() {
        Some(t) => {
            let capped: String = t.chars().take(MAX_TITLE).collect();
            validate::optional("Title", Some(&capped), MAX_TITLE)?
        }
        None => None,
    };
    let image = found.images.first().and_then(|b| checked(b));
    let price = match (&found.price, &found.currency) {
        (Some(p), Some(c)) if c.eq_ignore_ascii_case(currency) => validate::price(Some(p))?,
        _ => None,
    };

    let tx = conn.transaction()?;
    // Only links have pages to preview; a photo's picture is the user's own.
    let exists: bool = tx.query_row(
        // A locked potli's rows are sealed: no preview ever writes into them.
        "SELECT EXISTS(SELECT 1 FROM links WHERE id = ?1 AND kind = 'link' AND sealed IS NULL)",
        params![link_id],
        |r| r.get(0),
    )?;
    if !exists {
        // The link was deleted while its preview was fetching.
        return Err(Error::NotFound);
    }
    if let Some(t) = title {
        tx.execute(
            "UPDATE links SET title = ?1 WHERE id = ?2 AND (title IS NULL OR title = '')",
            params![t, link_id],
        )?;
    }
    if let Some(p) = price {
        tx.execute(
            "UPDATE links SET price = ?1, price_at = ?2
             WHERE id = ?3 AND (price IS NULL OR price = '')",
            params![p, now()?, link_id],
        )?;
    }
    if let Some((mime, bytes)) = image {
        put_image(&tx, link_id, mime, bytes)?;
    }
    tx.commit()?;
    links::get(conn, link_id)
}

/// A new photo item and its picture, together or not at all: a photo with
/// no picture would be an empty tile.
pub fn add_photo(conn: &mut Connection, input: &NewLink, bytes: &[u8]) -> Result<Link> {
    if input.kind != Kind::Photo {
        return Err(Error::Invalid(
            "Only a photo is saved with its picture".into(),
        ));
    }
    let (mime, bytes) = checked(bytes).ok_or_else(not_a_picture)?;
    let tx = conn.transaction()?;
    // links::add refuses a locked potli.
    let photo = links::add(&tx, input)?;
    put_image(&tx, photo.id, mime, bytes)?;
    tx.commit()?;
    links::get(conn, photo.id)
}

fn not_a_picture() -> Error {
    Error::Invalid("That picture is not a JPEG, PNG, GIF or WebP under 1 MB".into())
}

/// Replaces a link's picture with one the user chose, or removes it with None.
/// A photo's picture can be replaced but not removed.
pub fn set_image(conn: &Connection, link_id: i64, bytes: Option<&[u8]>) -> Result<Link> {
    let item = links::get(conn, link_id)?;
    crate::lock::require_unlocked(conn, item.potli_id)?;
    if bytes.is_none() && item.kind == Kind::Photo {
        return Err(Error::Invalid("A photo needs its picture".into()));
    }
    match bytes {
        Some(b) => {
            let (mime, bytes) = checked(b).ok_or_else(not_a_picture)?;
            put_image(conn, link_id, mime, bytes)?;
        }
        None => {
            conn.execute(
                "DELETE FROM link_images WHERE link_id = ?1",
                params![link_id],
            )?;
        }
    }
    links::get(conn, link_id)
}

/// The picture with its sniffed type, if it is one we accept.
pub fn checked(bytes: &[u8]) -> Option<(&'static str, &[u8])> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    sniff(bytes).map(|mime| (mime, bytes))
}

fn put_image(conn: &Connection, link_id: i64, mime: &str, bytes: &[u8]) -> Result<()> {
    conn.execute(
        "INSERT INTO link_images (link_id, mime, bytes, fetched_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(link_id) DO UPDATE SET
            mime = excluded.mime, bytes = excluded.bytes, fetched_at = excluded.fetched_at",
        params![link_id, mime, bytes, now()?],
    )?;
    Ok(())
}

pub fn image(conn: &Connection, link_id: i64) -> Result<Option<(String, Vec<u8>)>> {
    Ok(conn
        .query_row(
            "SELECT mime, bytes FROM link_images WHERE link_id = ?1",
            params![link_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// Link ids with no saved picture, oldest first. Photos and notes have no
/// page to fetch from.
pub fn missing(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT l.id FROM links l
         WHERE l.kind = 'link' AND l.sealed IS NULL
           AND NOT EXISTS (SELECT 1 FROM link_images i WHERE i.link_id = l.id)
         ORDER BY l.created_at, l.id",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn stats(conn: &Connection) -> Result<PreviewStats> {
    let missing: i64 = conn.query_row(
        "SELECT COUNT(*) FROM links l
         WHERE l.kind = 'link' AND l.sealed IS NULL
           AND NOT EXISTS (SELECT 1 FROM link_images i WHERE i.link_id = l.id)",
        [],
        |r| r.get(0),
    )?;
    let bytes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(LENGTH(i.bytes)), 0) FROM link_images i
         JOIN links l ON l.id = i.link_id WHERE l.kind = 'link' AND l.sealed IS NULL",
        [],
        |r| r.get(0),
    )?;
    Ok(PreviewStats { missing, bytes })
}

/// Deletes every saved preview picture and gives the space back to the
/// phone. Photos keep theirs: those cannot be fetched again.
pub fn clear(conn: &Connection) -> Result<()> {
    conn.execute(
        // Sealed rows read as kind 'link' but may be photos: never touch them.
        "DELETE FROM link_images WHERE link_id IN (SELECT id FROM links WHERE kind = 'link' AND sealed IS NULL)",
        [],
    )?;
    // VACUUM cannot run inside a transaction; the DELETE above has committed.
    conn.execute_batch("VACUUM")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::potlis::INBOX_ID;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest-of-file";

    fn link(conn: &Connection, title: Option<&str>) -> Link {
        links::add(
            conn,
            &NewLink {
                kind: crate::models::Kind::Link,
                potli_id: INBOX_ID,
                group_id: None,
                url: "https://a.com".into(),
                title: title.map(Into::into),
                note: None,
                price: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn photos_are_not_previews() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        let mut input = NewLink {
            kind: crate::models::Kind::Photo,
            potli_id: INBOX_ID,
            group_id: None,
            url: String::new(),
            title: Some("caption".into()),
            note: None,
            price: None,
        };
        let photo = links::add(&conn, &input).unwrap();
        input.kind = crate::models::Kind::Note;
        links::add(&conn, &input).unwrap();
        set_image(&conn, photo.id, Some(PNG)).unwrap();
        set_image(&conn, l.id, Some(PNG)).unwrap();

        // Fetching never writes to a photo, and only links count as missing.
        assert!(matches!(
            save(&mut conn, photo.id, &Found::default(), "INR"),
            Err(Error::NotFound)
        ));
        assert_eq!(stats(&conn).unwrap().bytes, PNG.len() as i64);
        clear(&conn).unwrap();
        assert_eq!(missing(&conn).unwrap(), vec![l.id]);
        // "Clear saved pictures" keeps the photo's own picture.
        assert!(image(&conn, photo.id).unwrap().is_some());
        assert!(image(&conn, l.id).unwrap().is_none());
    }

    #[test]
    fn photo_saves_with_its_picture_or_not_at_all() {
        let mut conn = open_in_memory().unwrap();
        let mut input = NewLink {
            kind: Kind::Photo,
            potli_id: INBOX_ID,
            group_id: None,
            url: String::new(),
            title: Some("Sandals".into()),
            note: None,
            price: Some("450".into()),
        };
        let photo = add_photo(&mut conn, &input, PNG).unwrap();
        assert!(photo.has_image);
        assert_eq!(photo.kind, Kind::Photo);
        assert_eq!(photo.price.as_deref(), Some("450"));

        // A bad picture or a bad field saves nothing at all.
        assert!(matches!(
            add_photo(&mut conn, &input, b"not a picture"),
            Err(Error::Invalid(_))
        ));
        input.potli_id = 9999;
        assert!(add_photo(&mut conn, &input, PNG).is_err());
        input.potli_id = INBOX_ID;
        input.kind = Kind::Link;
        assert!(matches!(
            add_photo(&mut conn, &input, PNG),
            Err(Error::Invalid(_))
        ));
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM links", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        // Its picture can change but not go away.
        assert!(matches!(
            set_image(&conn, photo.id, None),
            Err(Error::Invalid(_))
        ));
        assert!(set_image(&conn, photo.id, Some(PNG)).unwrap().has_image);
    }

    #[test]
    fn fills_empty_title_and_stores_image() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        let found = Found {
            title: Some("Fetched".into()),
            images: vec![PNG.to_vec()],
            ..Default::default()
        };
        let saved = save(&mut conn, l.id, &found, "INR").unwrap();
        assert_eq!(saved.title.as_deref(), Some("Fetched"));
        assert!(saved.has_image);
        let (mime, bytes) = image(&conn, l.id).unwrap().unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, PNG);
    }

    #[test]
    fn never_overwrites_a_typed_title() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, Some("Mine"));
        let found = Found {
            title: Some("Theirs".into()),
            ..Default::default()
        };
        assert_eq!(
            save(&mut conn, l.id, &found, "INR")
                .unwrap()
                .title
                .as_deref(),
            Some("Mine")
        );
    }

    #[test]
    fn drops_bad_or_oversized_images() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        let svg = Found {
            title: None,
            images: vec![b"<svg onload=x>".to_vec()],
            ..Default::default()
        };
        save(&mut conn, l.id, &svg, "INR").unwrap();
        let mut big = PNG.to_vec();
        big.resize(MAX_IMAGE_BYTES + 1, 0);
        save(
            &mut conn,
            l.id,
            &Found {
                title: None,
                images: vec![big],
                ..Default::default()
            },
            "INR",
        )
        .unwrap();
        assert_eq!(image(&conn, l.id).unwrap(), None);
    }

    #[test]
    fn deleted_link_is_not_found() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        links::delete(&conn, l.id).unwrap();
        let found = Found {
            title: Some("x".into()),
            images: vec![PNG.to_vec()],
            ..Default::default()
        };
        assert!(matches!(
            save(&mut conn, l.id, &found, "INR"),
            Err(Error::NotFound)
        ));
    }

    #[test]
    fn stats_missing_and_clear() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, None);
        let b = link(&conn, None);
        save(
            &mut conn,
            a.id,
            &Found {
                title: None,
                images: vec![PNG.to_vec()],
                ..Default::default()
            },
            "INR",
        )
        .unwrap();
        assert_eq!(missing(&conn).unwrap(), vec![b.id]);
        assert_eq!(
            stats(&conn).unwrap(),
            PreviewStats {
                missing: 1,
                bytes: PNG.len() as i64
            }
        );
        clear(&conn).unwrap();
        assert_eq!(
            stats(&conn).unwrap(),
            PreviewStats {
                missing: 2,
                bytes: 0
            }
        );
        assert!(!links::get(&conn, a.id).unwrap().has_image);
    }

    #[test]
    fn price_fills_only_empty_and_matching_currency() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        let usd = Found {
            price: Some("49".into()),
            currency: Some("USD".into()),
            ..Default::default()
        };
        assert_eq!(save(&mut conn, l.id, &usd, "INR").unwrap().price, None);
        let inr = Found {
            price: Some("749".into()),
            currency: Some("inr".into()),
            ..Default::default()
        };
        let saved = save(&mut conn, l.id, &inr, "INR").unwrap();
        assert_eq!(saved.price.as_deref(), Some("749"));
        assert!(saved.price_at.is_some());
        let again = Found {
            price: Some("999".into()),
            currency: Some("INR".into()),
            ..Default::default()
        };
        assert_eq!(
            save(&mut conn, l.id, &again, "INR")
                .unwrap()
                .price
                .as_deref(),
            Some("749")
        );
    }

    #[test]
    fn set_image_checks_and_removes() {
        let conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        assert!(matches!(
            set_image(&conn, l.id, Some(b"not a picture")),
            Err(Error::Invalid(_))
        ));
        assert!(set_image(&conn, l.id, Some(PNG)).unwrap().has_image);
        assert!(!set_image(&conn, l.id, None).unwrap().has_image);
        assert!(matches!(set_image(&conn, 999, None), Err(Error::NotFound)));
    }

    #[test]
    fn image_goes_with_its_link() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, None);
        save(
            &mut conn,
            a.id,
            &Found {
                title: None,
                images: vec![PNG.to_vec()],
                ..Default::default()
            },
            "INR",
        )
        .unwrap();
        links::delete(&conn, a.id).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM link_images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
