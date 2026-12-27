use rusqlite::{Connection, Row, params};

use crate::db::now;
use crate::models::{Kind, Link, LinkUpdate, NewLink};
use crate::validate::{self, MAX_NOTE, MAX_TITLE};

const MAX_QUERY: usize = 200;
const SEARCH_LIMIT: i64 = 100;
use crate::{Error, Result, lock};

const SELECT: &str = "SELECT id, potli_id, url, title, note, price, done, position, created_at,
        group_id, price_at, EXISTS(SELECT 1 FROM link_images i WHERE i.link_id = links.id), kind
    FROM links";

fn from_row(r: &Row) -> rusqlite::Result<Link> {
    Ok(Link {
        id: r.get(0)?,
        potli_id: r.get(1)?,
        url: r.get(2)?,
        title: r.get(3)?,
        note: r.get(4)?,
        price: r.get(5)?,
        done: r.get(6)?,
        position: r.get(7)?,
        created_at: r.get(8)?,
        group_id: r.get(9)?,
        price_at: r.get(10)?,
        has_image: r.get(11)?,
        kind: r.get(12)?,
    })
}

pub fn list(conn: &Connection, potli_id: i64) -> Result<Vec<Link>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE potli_id = ?1 ORDER BY position, id"
    ))?;
    let rows = stmt.query_map(params![potli_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<Link> {
    let mut stmt = conn.prepare(&format!("{SELECT} WHERE id = ?1"))?;
    match stmt.query_row(params![id], from_row) {
        Ok(l) => Ok(l),
        Err(rusqlite::Error::QueryReturnedNoRows) => Err(Error::NotFound),
        Err(e) => Err(e.into()),
    }
}

/// Checked fields as stored: (url, title, note, price). Each kind keeps only
/// what it has, so a note can never carry a price into the totals.
pub(crate) type Fields = (String, Option<String>, Option<String>, Option<String>);

pub(crate) fn fields(
    kind: Kind,
    url: &str,
    title: Option<&str>,
    note: Option<&str>,
    price: Option<&str>,
) -> Result<Fields> {
    let title = validate::optional("Title", title, MAX_TITLE)?;
    let note = validate::optional("Note", note, MAX_NOTE)?;
    match kind {
        Kind::Link => Ok((validate::url(url)?, title, note, validate::price(price)?)),
        Kind::Photo => Ok((String::new(), title, note, validate::price(price)?)),
        Kind::Note => {
            if title.is_none() && note.is_none() {
                return Err(Error::Invalid("A note needs a title or some text".into()));
            }
            Ok((String::new(), title, note, None))
        }
    }
}

pub fn add(conn: &Connection, input: &NewLink) -> Result<Link> {
    let (url, title, note, price) = fields(
        input.kind,
        &input.url,
        input.title.as_deref(),
        input.note.as_deref(),
        input.price.as_deref(),
    )?;
    require_potli(conn, input.potli_id)?;
    lock::require_unlocked(conn, input.potli_id)?;
    require_group(conn, input.group_id, input.potli_id)?;
    let now = now()?;
    let price_at = price.as_ref().map(|_| now);
    conn.execute(
        "INSERT INTO links (potli_id, url, title, note, price, position, created_at, group_id, price_at, kind)
         VALUES (?1, ?2, ?3, ?4, ?5,
                 (SELECT COALESCE(MAX(position), -1) + 1 FROM links WHERE potli_id = ?1), ?6, ?7, ?8, ?9)",
        params![input.potli_id, url, title, note, price, now, input.group_id, price_at, input.kind],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn update(conn: &Connection, id: i64, input: &LinkUpdate) -> Result<Link> {
    // The kind is fixed at creation; the stored one decides the rules.
    let current = get(conn, id)?;
    lock::require_unlocked(conn, current.potli_id)?;
    lock::require_unlocked(conn, input.potli_id)?;
    let kind = current.kind;
    let (url, title, note, price) = fields(
        kind,
        &input.url,
        input.title.as_deref(),
        input.note.as_deref(),
        input.price.as_deref(),
    )?;
    require_potli(conn, input.potli_id)?;
    require_group(conn, input.group_id, input.potli_id)?;
    // SET expressions read the old row, so `potli_id = ?6` in the CASE compares
    // against where the link was: a moved link goes to the end of its new potli.
    // `price IS ?4` also matches two NULLs, so an unchanged price keeps its date.
    let n = conn.execute(
        "UPDATE links SET url = ?1, title = ?2, note = ?3, done = ?5,
            price_at = CASE WHEN price IS ?4 THEN price_at
                WHEN ?4 IS NULL THEN NULL ELSE ?8 END,
            price = ?4,
            position = CASE WHEN potli_id = ?6 THEN position
                ELSE (SELECT COALESCE(MAX(position), -1) + 1 FROM links WHERE potli_id = ?6) END,
            potli_id = ?6,
            group_id = ?9
         WHERE id = ?7",
        params![
            url,
            title,
            note,
            price,
            input.done,
            input.potli_id,
            id,
            now()?,
            input.group_id
        ],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    get(conn, id)
}

/// Case-insensitive substring match on title, URL and note, newest first.
pub fn search(conn: &Connection, query: &str) -> Result<Vec<Link>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    if q.chars().count() > MAX_QUERY {
        return Err(Error::Invalid(format!(
            "Search is longer than {MAX_QUERY} characters"
        )));
    }
    // Escape LIKE wildcards so "50%" means the text, not a pattern.
    let escaped = q
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let pattern = format!("%{escaped}%");
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE sealed IS NULL
            AND (title LIKE ?1 ESCAPE '\\' OR url LIKE ?1 ESCAPE '\\' OR note LIKE ?1 ESCAPE '\\')
         ORDER BY created_at DESC, id DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![pattern, SEARCH_LIMIT], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A link's group must sit in the same potli as the link.
pub(crate) fn require_group(conn: &Connection, group_id: Option<i64>, potli_id: i64) -> Result<()> {
    let Some(gid) = group_id else { return Ok(()) };
    let ok: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM link_groups WHERE id = ?1 AND potli_id = ?2)",
        params![gid, potli_id],
        |r| r.get(0),
    )?;
    if ok { Ok(()) } else { Err(Error::NotFound) }
}

/// Checked up front so the user gets "not found" rather than a raw FK error.
pub(crate) fn require_potli(conn: &Connection, potli_id: i64) -> Result<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM potlis WHERE id = ?1)",
        params![potli_id],
        |r| r.get(0),
    )?;
    if exists { Ok(()) } else { Err(Error::NotFound) }
}

pub fn set_done(conn: &Connection, id: i64, done: bool) -> Result<Link> {
    lock::require_unlocked(conn, get(conn, id)?.potli_id)?;
    let n = conn.execute(
        "UPDATE links SET done = ?1 WHERE id = ?2",
        params![done, id],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    lock::require_unlocked(conn, get(conn, id)?.potli_id)?;
    let n = conn.execute("DELETE FROM links WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::potlis::INBOX_ID;

    fn new(url: &str) -> NewLink {
        NewLink {
            kind: crate::models::Kind::Link,
            potli_id: INBOX_ID,
            group_id: None,
            url: url.into(),
            title: Some(" Stay ".into()),
            note: None,
            price: None,
        }
    }

    #[test]
    fn each_kind_keeps_only_its_fields() {
        let conn = open_in_memory().unwrap();
        let mut photo = new("not a url at all");
        photo.kind = Kind::Photo;
        photo.price = Some("250".into());
        let p = add(&conn, &photo).unwrap();
        assert_eq!(
            (p.kind, p.url.as_str(), p.price.as_deref()),
            (Kind::Photo, "", Some("250"))
        );

        let mut note = new("");
        note.kind = Kind::Note;
        note.title = None;
        note.note = Some("milk, eggs".into());
        note.price = Some("10".into());
        let n = add(&conn, &note).unwrap();
        assert_eq!((n.url.as_str(), n.price), ("", None));

        note.note = Some("   ".into());
        assert!(matches!(add(&conn, &note), Err(Error::Invalid(_))));

        // Editing keeps the kind: a photo does not become a link.
        let update = LinkUpdate {
            potli_id: INBOX_ID,
            group_id: None,
            url: "https://x.com".into(),
            title: Some("caption".into()),
            note: None,
            price: None,
            done: true,
        };
        let edited = super::update(&conn, p.id, &update).unwrap();
        assert_eq!((edited.kind, edited.url.as_str()), (Kind::Photo, ""));
    }

    #[test]
    fn add_list_done_delete() {
        let conn = open_in_memory().unwrap();
        let a = add(&conn, &new("https://a.com")).unwrap();
        let b = add(&conn, &new("https://b.com")).unwrap();
        assert_eq!(a.title.as_deref(), Some("Stay"));
        assert_eq!((a.position, b.position), (0, 1));
        assert_eq!(list(&conn, INBOX_ID).unwrap().len(), 2);
        assert!(set_done(&conn, a.id, true).unwrap().done);
        delete(&conn, a.id).unwrap();
        assert_eq!(list(&conn, INBOX_ID).unwrap(), vec![b]);
    }

    #[test]
    fn rejects_bad_url_and_saves_nothing() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(
            add(&conn, &new("javascript:alert(1)")),
            Err(Error::Invalid(_))
        ));
        assert!(list(&conn, INBOX_ID).unwrap().is_empty());
    }

    #[test]
    fn rejects_missing_potli() {
        let conn = open_in_memory().unwrap();
        let mut l = new("https://a.com");
        l.potli_id = 999;
        assert!(matches!(add(&conn, &l), Err(Error::NotFound)));
    }

    #[test]
    fn missing_link_is_not_found() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(set_done(&conn, 42, true), Err(Error::NotFound)));
        assert!(matches!(delete(&conn, 42), Err(Error::NotFound)));
    }

    #[test]
    fn update_edits_and_moves() {
        let conn = open_in_memory().unwrap();
        let goa = crate::potlis::create(
            &conn,
            &crate::models::NewPotli {
                name: "Goa".into(),
                emoji: None,
                color: None,
            },
        )
        .unwrap();
        let a = add(&conn, &new("https://a.com")).unwrap();
        let edit = LinkUpdate {
            potli_id: goa.id,
            group_id: None,
            url: "https://b.com".into(),
            title: Some("B".into()),
            note: Some("check rates".into()),
            price: Some("1,799".into()),
            done: true,
        };
        let b = update(&conn, a.id, &edit).unwrap();
        assert_eq!(b.potli_id, goa.id);
        assert_eq!(b.url, "https://b.com");
        assert_eq!(b.price.as_deref(), Some("1799"));
        assert!(b.price_at.is_some());
        assert!(b.done);
        assert_eq!(b.position, 0);
        assert!(list(&conn, INBOX_ID).unwrap().is_empty());
    }

    #[test]
    fn update_rejects_bad_input_and_keeps_row() {
        let conn = open_in_memory().unwrap();
        let a = add(&conn, &new("https://a.com")).unwrap();
        let mut edit = LinkUpdate {
            potli_id: INBOX_ID,
            group_id: None,
            url: "javascript:x".into(),
            title: None,
            note: None,
            price: None,
            done: false,
        };
        assert!(matches!(update(&conn, a.id, &edit), Err(Error::Invalid(_))));
        edit.url = "https://a.com".into();
        edit.potli_id = 999;
        assert!(matches!(update(&conn, a.id, &edit), Err(Error::NotFound)));
        assert_eq!(get(&conn, a.id).unwrap(), a);
    }

    #[test]
    fn search_matches_title_url_note_and_escapes() {
        let conn = open_in_memory().unwrap();
        add(&conn, &new("https://airbnb.co.in/rooms/1")).unwrap();
        let mut n = new("https://shop.com/x");
        n.title = Some("50% off shirt".into());
        add(&conn, &n).unwrap();
        let mut m = new("https://maps.com");
        m.note = Some("Scooter in Mapusa".into());
        add(&conn, &m).unwrap();

        assert_eq!(search(&conn, "AIRBNB").unwrap().len(), 1);
        assert_eq!(search(&conn, "mapusa").unwrap().len(), 1);
        assert_eq!(search(&conn, "50%").unwrap().len(), 1);
        assert_eq!(search(&conn, "%").unwrap().len(), 1);
        assert_eq!(search(&conn, "_").unwrap().len(), 0);
        assert!(search(&conn, "  ").unwrap().is_empty());
    }
}
