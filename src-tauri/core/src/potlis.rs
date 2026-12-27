use rusqlite::{Connection, Row, params};

use crate::db::now;
use crate::models::{NewPotli, Potli, Totals};
use crate::validate::{self, MAX_COLOR, MAX_EMOJI, MAX_NAME};
use crate::{Error, Result};

pub const INBOX_ID: i64 = 1;

const SELECT: &str = "SELECT p.id, p.name, p.emoji, p.color, p.position, p.created_at,
        (SELECT COUNT(*) FROM links l WHERE l.potli_id = p.id),
        (SELECT COALESCE(SUM(CAST(l.price AS REAL)), 0.0) FROM links l WHERE l.potli_id = p.id),
        (SELECT COALESCE(SUM(CAST(l.price AS REAL)), 0.0) FROM links l
            WHERE l.potli_id = p.id AND l.done = 1),
        p.show_totals,
        EXISTS(SELECT 1 FROM potli_locks k WHERE k.potli_id = p.id)
    FROM potlis p";

fn from_row(r: &Row) -> rusqlite::Result<Potli> {
    Ok(Potli {
        id: r.get(0)?,
        name: r.get(1)?,
        emoji: r.get(2)?,
        color: r.get(3)?,
        position: r.get(4)?,
        created_at: r.get(5)?,
        link_count: r.get(6)?,
        total: r.get(7)?,
        bought: r.get(8)?,
        show_totals: r.get(9)?,
        locked: r.get(10)?,
    })
}

pub fn list(conn: &Connection) -> Result<Vec<Potli>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY p.position, p.id"))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Sums for one gallery tab: `group_id` None is the All tab. Priced photos
/// count like links; notes never carry a price.
pub fn totals(conn: &Connection, potli_id: i64, group_id: Option<i64>) -> Result<Totals> {
    let (total, bought): (f64, f64) = conn.query_row(
        "SELECT COALESCE(SUM(CAST(price AS REAL)), 0.0),
                COALESCE(SUM(CASE WHEN done = 1 THEN CAST(price AS REAL) END), 0.0)
         FROM links WHERE potli_id = ?1 AND (?2 IS NULL OR group_id = ?2)",
        params![potli_id, group_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Totals {
        total,
        bought,
        left: total - bought,
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Potli> {
    let mut stmt = conn.prepare(&format!("{SELECT} WHERE p.id = ?1"))?;
    match stmt.query_row(params![id], from_row) {
        Ok(p) => Ok(p),
        Err(rusqlite::Error::QueryReturnedNoRows) => Err(Error::NotFound),
        Err(e) => Err(e.into()),
    }
}

pub fn create(conn: &Connection, input: &NewPotli) -> Result<Potli> {
    let name = validate::required("Name", &input.name, MAX_NAME)?;
    let emoji = validate::optional("Emoji", input.emoji.as_deref(), MAX_EMOJI)?;
    let color = validate::optional("Colour", input.color.as_deref(), MAX_COLOR)?;
    conn.execute(
        "INSERT INTO potlis (name, emoji, color, position, created_at)
         VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position), -1) + 1 FROM potlis), ?4)",
        params![name, emoji, color, now()?],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn rename(conn: &Connection, id: i64, name: &str) -> Result<Potli> {
    let name = validate::required("Name", name, MAX_NAME)?;
    let n = conn.execute(
        "UPDATE potlis SET name = ?1 WHERE id = ?2",
        params![name, id],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    get(conn, id)
}

/// Deletes the potli and, by cascade, its links.
pub fn set_show_totals(conn: &Connection, id: i64, show: bool) -> Result<Potli> {
    let n = conn.execute(
        "UPDATE potlis SET show_totals = ?1 WHERE id = ?2",
        params![show, id],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    if id == INBOX_ID {
        return Err(Error::Invalid("Inbox cannot be deleted".into()));
    }
    let n = conn.execute("DELETE FROM potlis WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Saves the Home order. Inbox always stays first, so it is not in `ids`;
/// every other potli must be named exactly once.
pub fn reorder(conn: &mut Connection, ids: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    let total: i64 = tx.query_row(
        "SELECT COUNT(*) FROM potlis WHERE id != ?1",
        params![INBOX_ID],
        |r| r.get(0),
    )?;
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    if unique.len() != ids.len() || ids.len() as i64 != total || unique.contains(&INBOX_ID) {
        return Err(Error::Invalid(
            "The list changed while rearranging. Try again.".into(),
        ));
    }
    tx.execute(
        "UPDATE potlis SET position = 0 WHERE id = ?1",
        params![INBOX_ID],
    )?;
    for (i, id) in ids.iter().enumerate() {
        let n = tx.execute(
            "UPDATE potlis SET position = ?1 WHERE id = ?2",
            params![i as i64 + 1, id],
        )?;
        if n == 0 {
            return Err(Error::NotFound);
        }
    }
    tx.commit()?;
    Ok(())
}

/// Wipes every link and potli, and resets Inbox to its first-run state.
/// One transaction, so a failure leaves the data as it was.
pub fn delete_all(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM links", [])?;
    tx.execute("DELETE FROM link_groups", [])?;
    tx.execute("DELETE FROM potlis WHERE id != ?1", params![INBOX_ID])?;
    tx.execute(
        "UPDATE potlis SET name = 'Inbox', emoji = '📥', color = NULL, position = 0 WHERE id = ?1",
        params![INBOX_ID],
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::links;
    use crate::models::{Kind, NewLink};

    fn new(name: &str) -> NewPotli {
        NewPotli {
            name: name.into(),
            emoji: Some("🏖️".into()),
            color: None,
        }
    }

    #[test]
    fn create_list_rename() {
        let conn = open_in_memory().unwrap();
        let goa = create(&conn, &new("  Goa trip ")).unwrap();
        assert_eq!(goa.name, "Goa trip");
        assert_eq!(goa.position, 1);
        let all = list(&conn).unwrap();
        assert_eq!(
            all.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![INBOX_ID, goa.id]
        );
        assert_eq!(rename(&conn, goa.id, "Goa").unwrap().name, "Goa");
    }

    #[test]
    fn show_totals_is_per_potli_and_on_by_default() {
        let conn = open_in_memory().unwrap();
        let goa = create(
            &conn,
            &NewPotli {
                name: "Goa".into(),
                emoji: None,
                color: None,
            },
        )
        .unwrap();
        assert!(goa.show_totals);
        assert!(!set_show_totals(&conn, goa.id, false).unwrap().show_totals);
        assert!(get(&conn, INBOX_ID).unwrap().show_totals);
        assert!(matches!(
            set_show_totals(&conn, 999, true),
            Err(Error::NotFound)
        ));
    }

    #[test]
    fn rejects_blank_name() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(create(&conn, &new("  ")), Err(Error::Invalid(_))));
    }

    #[test]
    fn inbox_is_protected() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(delete(&conn, INBOX_ID), Err(Error::Invalid(_))));
    }

    #[test]
    fn delete_cascades_to_links() {
        let conn = open_in_memory().unwrap();
        let p = create(&conn, &new("Temp")).unwrap();
        links::add(
            &conn,
            &NewLink {
                kind: crate::models::Kind::Link,
                potli_id: p.id,
                group_id: None,
                url: "https://a.com".into(),
                title: None,
                note: None,
                price: None,
            },
        )
        .unwrap();
        delete(&conn, p.id).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM links", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        assert!(matches!(delete(&conn, p.id), Err(Error::NotFound)));
    }

    #[test]
    fn totals_sum_prices_and_bought() {
        let conn = open_in_memory().unwrap();
        let mk = |url: &str, price: Option<&str>| NewLink {
            kind: crate::models::Kind::Link,
            potli_id: INBOX_ID,
            group_id: None,
            url: url.into(),
            title: None,
            note: None,
            price: price.map(Into::into),
        };
        links::add(&conn, &mk("https://a.com", Some("6400"))).unwrap();
        let b = links::add(&conn, &mk("https://b.com", Some("549.50"))).unwrap();
        links::add(&conn, &mk("https://c.com", None)).unwrap();
        links::set_done(&conn, b.id, true).unwrap();
        let inbox = get(&conn, INBOX_ID).unwrap();
        assert_eq!(inbox.total, 6949.5);
        assert_eq!(inbox.bought, 549.5);
        assert_eq!(inbox.link_count, 3);
    }

    #[test]
    fn totals_per_tab_count_priced_photos_not_notes() {
        let mut conn = open_in_memory().unwrap();
        let item = |kind, price: Option<&str>, group_id| NewLink {
            kind,
            potli_id: INBOX_ID,
            group_id,
            url: "https://a.com".into(),
            title: Some("t".into()),
            note: Some("text".into()),
            price: price.map(Into::into),
        };
        let g = crate::groups::create(&mut conn, INBOX_ID, "Gifts", &[]).unwrap();
        links::add(&conn, &item(Kind::Link, Some("100"), None)).unwrap();
        let photo = links::add(&conn, &item(Kind::Photo, Some("40"), Some(g.id))).unwrap();
        links::add(&conn, &item(Kind::Photo, None, Some(g.id))).unwrap();
        // A price sent with a note is dropped, never totalled.
        let note = links::add(&conn, &item(Kind::Note, Some("999"), Some(g.id))).unwrap();
        assert_eq!(note.price, None);
        links::set_done(&conn, photo.id, true).unwrap();

        let all = totals(&conn, INBOX_ID, None).unwrap();
        assert_eq!((all.total, all.bought, all.left), (140.0, 40.0, 100.0));
        let gifts = totals(&conn, INBOX_ID, Some(g.id)).unwrap();
        assert_eq!((gifts.total, gifts.bought, gifts.left), (40.0, 40.0, 0.0));
        // Home's totals agree with the All tab.
        let inbox = get(&conn, INBOX_ID).unwrap();
        assert_eq!((inbox.total, inbox.bought), (140.0, 40.0));
    }

    #[test]
    fn reorder_keeps_inbox_first_and_checks_ids() {
        let mut conn = open_in_memory().unwrap();
        let a = create(&conn, &new("A")).unwrap();
        let b = create(&conn, &new("B")).unwrap();
        reorder(&mut conn, &[b.id, a.id]).unwrap();
        let ids: Vec<i64> = list(&conn).unwrap().iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![INBOX_ID, b.id, a.id]);
        for bad in [vec![a.id], vec![a.id, a.id], vec![INBOX_ID, a.id, b.id]] {
            assert!(matches!(reorder(&mut conn, &bad), Err(Error::Invalid(_))));
        }
    }

    #[test]
    fn delete_all_keeps_a_fresh_inbox() {
        let mut conn = open_in_memory().unwrap();
        let p = create(&conn, &new("Temp")).unwrap();
        rename(&conn, INBOX_ID, "Renamed").unwrap();
        links::add(
            &conn,
            &NewLink {
                kind: crate::models::Kind::Link,
                potli_id: p.id,
                group_id: None,
                url: "https://a.com".into(),
                title: None,
                note: None,
                price: None,
            },
        )
        .unwrap();
        delete_all(&mut conn).unwrap();
        let all = list(&conn).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "Inbox");
        assert_eq!(all[0].link_count, 0);
    }
}
