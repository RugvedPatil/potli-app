//! Groups inside a potli, and the order of everything in it.

use std::collections::HashSet;

use rusqlite::{Connection, Row, params};

use crate::db::now;
use crate::links::{require_group, require_potli};
use crate::models::{Group, Section};
use crate::validate::{self, MAX_NAME};
use crate::{Error, Result, lock};

const SELECT: &str = "SELECT id, potli_id, name, position, collapsed, created_at FROM link_groups";

fn from_row(r: &Row) -> rusqlite::Result<Group> {
    Ok(Group {
        id: r.get(0)?,
        potli_id: r.get(1)?,
        name: r.get(2)?,
        position: r.get(3)?,
        collapsed: r.get(4)?,
        created_at: r.get(5)?,
    })
}

pub fn list(conn: &Connection, potli_id: i64) -> Result<Vec<Group>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE potli_id = ?1 ORDER BY position, id"
    ))?;
    let rows = stmt.query_map(params![potli_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<Group> {
    let mut stmt = conn.prepare(&format!("{SELECT} WHERE id = ?1"))?;
    match stmt.query_row(params![id], from_row) {
        Ok(g) => Ok(g),
        Err(rusqlite::Error::QueryReturnedNoRows) => Err(Error::NotFound),
        Err(e) => Err(e.into()),
    }
}

/// Creates a group at the end of the potli and moves `link_ids` into it,
/// all or nothing.
pub fn create(conn: &mut Connection, potli_id: i64, name: &str, link_ids: &[i64]) -> Result<Group> {
    let name = validate::required("Group name", name, MAX_NAME)?;
    let tx = conn.transaction()?;
    require_potli(&tx, potli_id)?;
    lock::require_unlocked(&tx, potli_id)?;
    tx.execute(
        "INSERT INTO link_groups (potli_id, name, position, created_at)
         VALUES (?1, ?2, (SELECT COALESCE(MAX(position), -1) + 1 FROM link_groups WHERE potli_id = ?1), ?3)",
        params![potli_id, name, now()?],
    )?;
    let id = tx.last_insert_rowid();
    set_group(&tx, potli_id, Some(id), link_ids)?;
    tx.commit()?;
    get(conn, id)
}

pub fn rename(conn: &Connection, id: i64, name: &str) -> Result<Group> {
    let name = validate::required("Group name", name, MAX_NAME)?;
    lock::require_unlocked(conn, get(conn, id)?.potli_id)?;
    let n = conn.execute(
        "UPDATE link_groups SET name = ?1 WHERE id = ?2",
        params![name, id],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    get(conn, id)
}

pub fn set_collapsed(conn: &Connection, id: i64, collapsed: bool) -> Result<Group> {
    lock::require_unlocked(conn, get(conn, id)?.potli_id)?;
    let n = conn.execute(
        "UPDATE link_groups SET collapsed = ?1 WHERE id = ?2",
        params![collapsed, id],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    get(conn, id)
}

/// Deletes the group only; its links stay in the potli, ungrouped.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    lock::require_unlocked(conn, get(conn, id)?.potli_id)?;
    let n = conn.execute("DELETE FROM link_groups WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Sets the order of a potli's groups. `ids` must be exactly its groups.
pub fn reorder(conn: &mut Connection, potli_id: i64, ids_in_order: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    require_potli(&tx, potli_id)?;
    lock::require_unlocked(&tx, potli_id)?;
    let have: HashSet<i64> = ids(
        &tx,
        "SELECT id FROM link_groups WHERE potli_id = ?1",
        potli_id,
    )?;
    let given: HashSet<i64> = ids_in_order.iter().copied().collect();
    if given.len() != ids_in_order.len() || given != have {
        return Err(stale());
    }
    for (pos, id) in ids_in_order.iter().enumerate() {
        tx.execute(
            "UPDATE link_groups SET position = ?1 WHERE id = ?2",
            params![pos as i64, id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Moves links into a group of their potli, or out of any group with None.
pub fn move_links(
    conn: &mut Connection,
    potli_id: i64,
    group_id: Option<i64>,
    link_ids: &[i64],
) -> Result<()> {
    let tx = conn.transaction()?;
    require_potli(&tx, potli_id)?;
    lock::require_unlocked(&tx, potli_id)?;
    require_group(&tx, group_id, potli_id)?;
    set_group(&tx, potli_id, group_id, link_ids)?;
    tx.commit()?;
    Ok(())
}

fn set_group(
    conn: &Connection,
    potli_id: i64,
    group_id: Option<i64>,
    link_ids: &[i64],
) -> Result<()> {
    for id in link_ids {
        let n = conn.execute(
            "UPDATE links SET group_id = ?1 WHERE id = ?2 AND potli_id = ?3",
            params![group_id, id, potli_id],
        )?;
        if n == 0 {
            return Err(Error::Invalid("A link is not in this potli".into()));
        }
    }
    Ok(())
}

/// Saves a whole new layout from the rearrange screen: group order, link
/// order and which group each link is in. The layout must name every group
/// and link of the potli exactly once, so a stale screen cannot lose a link.
pub fn arrange(conn: &mut Connection, potli_id: i64, sections: &[Section]) -> Result<()> {
    let tx = conn.transaction()?;
    require_potli(&tx, potli_id)?;
    lock::require_unlocked(&tx, potli_id)?;

    let group_ids: HashSet<i64> = ids(
        &tx,
        "SELECT id FROM link_groups WHERE potli_id = ?1",
        potli_id,
    )?;
    let link_ids: HashSet<i64> = ids(&tx, "SELECT id FROM links WHERE potli_id = ?1", potli_id)?;

    let mut seen_groups = HashSet::new();
    let mut seen_links = HashSet::new();
    for s in sections {
        if let Some(g) = s.group_id
            && (!group_ids.contains(&g) || !seen_groups.insert(g))
        {
            return Err(stale());
        }
        for l in &s.link_ids {
            if !link_ids.contains(l) || !seen_links.insert(*l) {
                return Err(stale());
            }
        }
    }
    if seen_groups.len() != group_ids.len() || seen_links.len() != link_ids.len() {
        return Err(stale());
    }

    let mut group_pos = 0i64;
    let mut link_pos = 0i64;
    for s in sections {
        if let Some(g) = s.group_id {
            tx.execute(
                "UPDATE link_groups SET position = ?1 WHERE id = ?2",
                params![group_pos, g],
            )?;
            group_pos += 1;
        }
        for l in &s.link_ids {
            tx.execute(
                "UPDATE links SET position = ?1, group_id = ?2 WHERE id = ?3",
                params![link_pos, s.group_id, l],
            )?;
            link_pos += 1;
        }
    }
    tx.commit()?;
    Ok(())
}

fn stale() -> Error {
    Error::Invalid("The list changed while rearranging. Try again.".into())
}

fn ids(conn: &Connection, sql: &str, potli_id: i64) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![potli_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::links;
    use crate::models::{LinkUpdate, NewLink, NewPotli};
    use crate::potlis::{self, INBOX_ID};

    fn link(conn: &Connection, potli_id: i64, url: &str) -> i64 {
        links::add(
            conn,
            &NewLink {
                kind: crate::models::Kind::Link,
                potli_id,
                group_id: None,
                url: url.into(),
                title: None,
                note: None,
                price: None,
            },
        )
        .unwrap()
        .id
    }

    fn potli(conn: &Connection) -> i64 {
        potlis::create(
            conn,
            &NewPotli {
                name: "Goa".into(),
                emoji: None,
                color: None,
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn create_with_links_rename_collapse_delete() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, INBOX_ID, "https://a.com");
        let b = link(&conn, INBOX_ID, "https://b.com");
        let g = create(&mut conn, INBOX_ID, " Stay ", &[a]).unwrap();
        assert_eq!(g.name, "Stay");
        assert_eq!(links::get(&conn, a).unwrap().group_id, Some(g.id));
        assert_eq!(links::get(&conn, b).unwrap().group_id, None);
        assert_eq!(rename(&conn, g.id, "Travel").unwrap().name, "Travel");
        assert!(set_collapsed(&conn, g.id, true).unwrap().collapsed);
        delete(&conn, g.id).unwrap();
        // The link survives, ungrouped.
        assert_eq!(links::get(&conn, a).unwrap().group_id, None);
    }

    #[test]
    fn deleting_a_group_keeps_every_kind_of_item() {
        let mut conn = open_in_memory().unwrap();
        let g = create(&mut conn, INBOX_ID, "Ideas", &[]).unwrap();
        let mut ids = vec![];
        for (kind, url, title) in [
            (crate::models::Kind::Link, "https://a.com", None),
            (crate::models::Kind::Photo, "", Some("Sunset")),
            (crate::models::Kind::Note, "", Some("Packing")),
        ] {
            let input = NewLink {
                kind,
                potli_id: INBOX_ID,
                group_id: Some(g.id),
                url: url.into(),
                title: title.map(Into::into),
                note: None,
                price: None,
            };
            ids.push(links::add(&conn, &input).unwrap().id);
        }
        delete(&conn, g.id).unwrap();
        for id in ids {
            let item = links::get(&conn, id).unwrap();
            assert_eq!(item.group_id, None, "item {id} moved to No group");
        }
    }

    #[test]
    fn reorder_sets_group_order_and_refuses_a_stale_list() {
        let mut conn = open_in_memory().unwrap();
        let a = create(&mut conn, INBOX_ID, "A", &[]).unwrap().id;
        let b = create(&mut conn, INBOX_ID, "B", &[]).unwrap().id;
        let c = create(&mut conn, INBOX_ID, "C", &[]).unwrap().id;
        reorder(&mut conn, INBOX_ID, &[c, a, b]).unwrap();
        let names: Vec<String> = list(&conn, INBOX_ID)
            .unwrap()
            .into_iter()
            .map(|g| g.name)
            .collect();
        assert_eq!(names, ["C", "A", "B"]);
        // Missing, repeated or foreign ids change nothing.
        let other = potli(&conn);
        let d = create(&mut conn, other, "D", &[]).unwrap().id;
        for bad in [vec![a, b], vec![a, a, b, c], vec![a, b, c, d]] {
            assert!(reorder(&mut conn, INBOX_ID, &bad).is_err());
        }
        let names: Vec<String> = list(&conn, INBOX_ID)
            .unwrap()
            .into_iter()
            .map(|g| g.name)
            .collect();
        assert_eq!(names, ["C", "A", "B"]);
    }

    #[test]
    fn create_is_all_or_nothing() {
        let mut conn = open_in_memory().unwrap();
        let other = potli(&conn);
        let foreign = link(&conn, other, "https://x.com");
        assert!(matches!(
            create(&mut conn, INBOX_ID, "Stay", &[foreign]),
            Err(Error::Invalid(_))
        ));
        assert!(list(&conn, INBOX_ID).unwrap().is_empty());
    }

    #[test]
    fn group_must_be_in_the_links_potli() {
        let mut conn = open_in_memory().unwrap();
        let other = potli(&conn);
        let g = create(&mut conn, other, "Elsewhere", &[]).unwrap();
        let a = link(&conn, INBOX_ID, "https://a.com");
        assert!(matches!(
            move_links(&mut conn, INBOX_ID, Some(g.id), &[a]),
            Err(Error::NotFound)
        ));
        let edit = LinkUpdate {
            potli_id: INBOX_ID,
            group_id: Some(g.id),
            url: "https://a.com".into(),
            title: None,
            note: None,
            price: None,
            done: false,
        };
        assert!(matches!(
            links::update(&conn, a, &edit),
            Err(Error::NotFound)
        ));
    }

    #[test]
    fn move_in_and_out() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, INBOX_ID, "https://a.com");
        let g = create(&mut conn, INBOX_ID, "Stay", &[]).unwrap();
        move_links(&mut conn, INBOX_ID, Some(g.id), &[a]).unwrap();
        assert_eq!(links::get(&conn, a).unwrap().group_id, Some(g.id));
        move_links(&mut conn, INBOX_ID, None, &[a]).unwrap();
        assert_eq!(links::get(&conn, a).unwrap().group_id, None);
    }

    #[test]
    fn arrange_sets_order_and_groups() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, INBOX_ID, "https://a.com");
        let b = link(&conn, INBOX_ID, "https://b.com");
        let c = link(&conn, INBOX_ID, "https://c.com");
        let g1 = create(&mut conn, INBOX_ID, "One", &[]).unwrap();
        let g2 = create(&mut conn, INBOX_ID, "Two", &[]).unwrap();
        let layout = [
            Section {
                group_id: None,
                link_ids: vec![c],
            },
            Section {
                group_id: Some(g2.id),
                link_ids: vec![b, a],
            },
            Section {
                group_id: Some(g1.id),
                link_ids: vec![],
            },
        ];
        arrange(&mut conn, INBOX_ID, &layout).unwrap();
        let groups: Vec<i64> = list(&conn, INBOX_ID)
            .unwrap()
            .iter()
            .map(|g| g.id)
            .collect();
        assert_eq!(groups, vec![g2.id, g1.id]);
        let order: Vec<(i64, Option<i64>)> = links::list(&conn, INBOX_ID)
            .unwrap()
            .iter()
            .map(|l| (l.id, l.group_id))
            .collect();
        assert_eq!(order, vec![(c, None), (b, Some(g2.id)), (a, Some(g2.id))]);
    }

    #[test]
    fn arrange_refuses_a_stale_layout() {
        let mut conn = open_in_memory().unwrap();
        let a = link(&conn, INBOX_ID, "https://a.com");
        let b = link(&conn, INBOX_ID, "https://b.com");
        let before = links::list(&conn, INBOX_ID).unwrap();
        for bad in [
            vec![Section {
                group_id: None,
                link_ids: vec![a],
            }],
            vec![Section {
                group_id: None,
                link_ids: vec![a, b, a],
            }],
            vec![Section {
                group_id: Some(999),
                link_ids: vec![a, b],
            }],
        ] {
            assert!(matches!(
                arrange(&mut conn, INBOX_ID, &bad),
                Err(Error::Invalid(_))
            ));
        }
        assert_eq!(links::list(&conn, INBOX_ID).unwrap(), before);
    }

    #[test]
    fn groups_go_with_their_potli() {
        let mut conn = open_in_memory().unwrap();
        let p = potli(&conn);
        create(&mut conn, p, "Stay", &[]).unwrap();
        potlis::delete(&conn, p).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM link_groups", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
