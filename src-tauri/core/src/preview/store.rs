//! Saving and reading previews. Knows the database, not the network.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::image::{MAX_IMAGE_BYTES, sniff};
use crate::db::now;
use crate::links;
use crate::models::Link;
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

/// What a fetch found. Either part may be missing.
#[derive(Debug, Default)]
pub struct Found {
    pub title: Option<String>,
    pub image: Option<Vec<u8>>,
}

/// Stores a fetch result in one transaction. The title only fills an empty
/// one: a title the user typed always wins. Images are re-checked here so
/// nothing unverified reaches the database whatever the caller did.
pub fn save(conn: &mut Connection, link_id: i64, found: &Found) -> Result<Link> {
    let title = match found.title.as_deref() {
        Some(t) => {
            let capped: String = t.chars().take(MAX_TITLE).collect();
            validate::optional("Title", Some(&capped), MAX_TITLE)?
        }
        None => None,
    };
    let image = match found.image.as_deref() {
        Some(bytes) if bytes.len() <= MAX_IMAGE_BYTES => sniff(bytes).map(|mime| (mime, bytes)),
        _ => None,
    };

    let tx = conn.transaction()?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM links WHERE id = ?1)",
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
    if let Some((mime, bytes)) = image {
        tx.execute(
            "INSERT INTO link_images (link_id, mime, bytes, fetched_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(link_id) DO UPDATE SET
                mime = excluded.mime, bytes = excluded.bytes, fetched_at = excluded.fetched_at",
            params![link_id, mime, bytes, now()?],
        )?;
    }
    tx.commit()?;
    links::get(conn, link_id)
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

/// Link ids with no saved picture, oldest first.
pub fn missing(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT l.id FROM links l
         WHERE NOT EXISTS (SELECT 1 FROM link_images i WHERE i.link_id = l.id)
         ORDER BY l.created_at, l.id",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn stats(conn: &Connection) -> Result<PreviewStats> {
    let missing: i64 = conn.query_row(
        "SELECT COUNT(*) FROM links l
         WHERE NOT EXISTS (SELECT 1 FROM link_images i WHERE i.link_id = l.id)",
        [],
        |r| r.get(0),
    )?;
    let bytes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(LENGTH(bytes)), 0) FROM link_images",
        [],
        |r| r.get(0),
    )?;
    Ok(PreviewStats { missing, bytes })
}

/// Deletes every saved picture and gives the space back to the phone.
pub fn clear(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM link_images", [])?;
    // VACUUM cannot run inside a transaction; the DELETE above has committed.
    conn.execute_batch("VACUUM")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::models::NewLink;
    use crate::potlis::INBOX_ID;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest-of-file";

    fn link(conn: &Connection, title: Option<&str>) -> Link {
        links::add(
            conn,
            &NewLink {
                potli_id: INBOX_ID,
                url: "https://a.com".into(),
                title: title.map(Into::into),
                note: None,
                price: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn fills_empty_title_and_stores_image() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        let found = Found {
            title: Some("Fetched".into()),
            image: Some(PNG.to_vec()),
        };
        let saved = save(&mut conn, l.id, &found).unwrap();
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
            image: None,
        };
        assert_eq!(
            save(&mut conn, l.id, &found).unwrap().title.as_deref(),
            Some("Mine")
        );
    }

    #[test]
    fn drops_bad_or_oversized_images() {
        let mut conn = open_in_memory().unwrap();
        let l = link(&conn, None);
        let svg = Found {
            title: None,
            image: Some(b"<svg onload=x>".to_vec()),
        };
        save(&mut conn, l.id, &svg).unwrap();
        let mut big = PNG.to_vec();
        big.resize(MAX_IMAGE_BYTES + 1, 0);
        save(
            &mut conn,
            l.id,
            &Found {
                title: None,
                image: Some(big),
            },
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
            image: Some(PNG.to_vec()),
        };
        assert!(matches!(
            save(&mut conn, l.id, &found),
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
                image: Some(PNG.to_vec()),
            },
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
    fn image_goes_with_its_link() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, None);
        save(
            &mut conn,
            a.id,
            &Found {
                title: None,
                image: Some(PNG.to_vec()),
            },
        )
        .unwrap();
        links::delete(&conn, a.id).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM link_images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
