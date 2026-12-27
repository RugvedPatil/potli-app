//! Whole-database backup as JSON. A stopgap until the custom file format:
//! pictures are left out, since they can be fetched again.
//!
//! Restore replaces everything, in one transaction, and only after the whole
//! file has been read and checked: a bad file changes nothing.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::db::now;
use crate::models::Kind;
use crate::potlis::INBOX_ID;
use crate::validate::{self, MAX_COLOR, MAX_EMOJI, MAX_NAME};
use crate::{Error, Result, groups, links, potlis};

const APP: &str = "potli";
const VERSION: u32 = 1;
pub const MAX_BACKUP_BYTES: usize = 32 * 1024 * 1024;
const MAX_POTLIS: usize = 1_000;
const MAX_LINKS: usize = 100_000;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub app: String,
    pub version: u32,
    pub exported_at: i64,
    pub potlis: Vec<BackupPotli>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupPotli {
    pub name: String,
    pub emoji: Option<String>,
    pub color: Option<String>,
    /// The one potli that restores into Inbox.
    #[serde(default)]
    pub inbox: bool,
    pub created_at: i64,
    /// Links above every group, in order.
    pub links: Vec<BackupLink>,
    pub groups: Vec<BackupGroup>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupGroup {
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
    pub created_at: i64,
    pub links: Vec<BackupLink>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupLink {
    /// Backups from before photos and notes have none: those are links.
    #[serde(default)]
    pub kind: Kind,
    pub url: String,
    pub title: Option<String>,
    pub note: Option<String>,
    pub price: Option<String>,
    pub price_at: Option<i64>,
    #[serde(default)]
    pub done: bool,
    pub created_at: i64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSummary {
    pub potlis: usize,
    pub links: usize,
}

pub fn export(conn: &Connection) -> Result<String> {
    let backup = snapshot(conn)?;
    serde_json::to_string_pretty(&backup).map_err(|e| Error::Internal(e.to_string()))
}

fn snapshot(conn: &Connection) -> Result<Backup> {
    let mut out = Vec::new();
    for p in potlis::list(conn)? {
        let all = links::list(conn, p.id)?;
        let to_backup = |l: &crate::models::Link| BackupLink {
            kind: l.kind,
            url: l.url.clone(),
            title: l.title.clone(),
            note: l.note.clone(),
            price: l.price.clone(),
            price_at: l.price_at,
            done: l.done,
            created_at: l.created_at,
        };
        let groups = groups::list(conn, p.id)?
            .into_iter()
            .map(|g| BackupGroup {
                links: all
                    .iter()
                    .filter(|l| l.group_id == Some(g.id))
                    .map(to_backup)
                    .collect(),
                name: g.name,
                collapsed: g.collapsed,
                created_at: g.created_at,
            })
            .collect();
        out.push(BackupPotli {
            inbox: p.id == INBOX_ID,
            links: all
                .iter()
                .filter(|l| l.group_id.is_none())
                .map(to_backup)
                .collect(),
            groups,
            name: p.name,
            emoji: p.emoji,
            color: p.color,
            created_at: p.created_at,
        });
    }
    Ok(Backup {
        app: APP.into(),
        version: VERSION,
        exported_at: now()?,
        potlis: out,
    })
}

/// Checks `json` completely, then swaps it in for everything in the database.
pub fn restore(conn: &mut Connection, json: &str) -> Result<RestoreSummary> {
    if json.len() > MAX_BACKUP_BYTES {
        return Err(Error::Invalid("That backup file is too large".into()));
    }
    let backup: Backup = serde_json::from_str(json)
        .map_err(|e| Error::Invalid(format!("That is not a Potli backup ({e})")))?;
    let backup = checked(backup)?;

    let tx = conn.transaction()?;
    tx.execute("DELETE FROM links", [])?;
    tx.execute("DELETE FROM link_groups", [])?;
    tx.execute("DELETE FROM potlis WHERE id != ?1", params![INBOX_ID])?;
    tx.execute(
        "UPDATE potlis SET name = 'Inbox', emoji = '📥', color = NULL, position = 0 WHERE id = ?1",
        params![INBOX_ID],
    )?;

    let mut link_total = 0;
    let mut position = 1i64;
    for p in &backup.potlis {
        let potli_id = if p.inbox {
            tx.execute(
                "UPDATE potlis SET name = ?1, emoji = ?2, color = ?3, created_at = ?4 WHERE id = ?5",
                params![p.name, p.emoji, p.color, p.created_at, INBOX_ID],
            )?;
            INBOX_ID
        } else {
            tx.execute(
                "INSERT INTO potlis (name, emoji, color, position, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![p.name, p.emoji, p.color, position, p.created_at],
            )?;
            position += 1;
            tx.last_insert_rowid()
        };
        let mut link_pos = 0i64;
        let mut insert = |l: &BackupLink, group_id: Option<i64>| -> Result<()> {
            tx.execute(
                "INSERT INTO links (potli_id, group_id, url, title, note, price, price_at, done, position, created_at, kind)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    potli_id, group_id, l.url, l.title, l.note, l.price, l.price_at, l.done, link_pos,
                    l.created_at, l.kind
                ],
            )?;
            link_pos += 1;
            Ok(())
        };
        for l in &p.links {
            insert(l, None)?;
        }
        for (gi, g) in p.groups.iter().enumerate() {
            tx.execute(
                "INSERT INTO link_groups (potli_id, name, position, collapsed, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![potli_id, g.name, gi as i64, g.collapsed, g.created_at],
            )?;
            let gid = tx.last_insert_rowid();
            for l in &g.links {
                insert(l, Some(gid))?;
            }
        }
        link_total += p.links.len() + p.groups.iter().map(|g| g.links.len()).sum::<usize>();
    }
    tx.commit()?;
    Ok(RestoreSummary {
        potlis: backup.potlis.len(),
        links: link_total,
    })
}

/// Validates every field the same way typed input is, and normalises it.
fn checked(mut b: Backup) -> Result<Backup> {
    if b.app != APP {
        return Err(Error::Invalid("That is not a Potli backup".into()));
    }
    if b.version != VERSION {
        return Err(Error::Invalid(format!(
            "This backup is version {}; this Potli reads version {VERSION}",
            b.version
        )));
    }
    if b.potlis.len() > MAX_POTLIS {
        return Err(Error::Invalid("That backup has too many potlis".into()));
    }
    if b.potlis.iter().filter(|p| p.inbox).count() > 1 {
        return Err(Error::Invalid("That backup has two Inboxes".into()));
    }
    let mut total = 0;
    for p in &mut b.potlis {
        p.name = validate::required("Potli name", &p.name, MAX_NAME)?;
        p.emoji = validate::optional("Emoji", p.emoji.as_deref(), MAX_EMOJI)?;
        p.color = validate::optional("Colour", p.color.as_deref(), MAX_COLOR)?;
        for l in &mut p.links {
            check_link(l)?;
        }
        for g in &mut p.groups {
            g.name = validate::required("Group name", &g.name, MAX_NAME)?;
            for l in &mut g.links {
                check_link(l)?;
            }
            total += g.links.len();
        }
        total += p.links.len();
        if total > MAX_LINKS {
            return Err(Error::Invalid("That backup has too many links".into()));
        }
    }
    Ok(b)
}

fn check_link(l: &mut BackupLink) -> Result<()> {
    // The same rules as saving an item of that kind.
    (l.url, l.title, l.note, l.price) = links::fields(
        l.kind,
        &l.url,
        l.title.as_deref(),
        l.note.as_deref(),
        l.price.as_deref(),
    )?;
    if l.price.is_none() {
        l.price_at = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::models::{NewLink, NewPotli};

    fn fill(conn: &mut Connection) {
        let goa = potlis::create(
            conn,
            &NewPotli {
                name: "Goa".into(),
                emoji: Some("🏖️".into()),
                color: None,
            },
        )
        .unwrap();
        let add = |conn: &Connection, potli_id: i64, url: &str, price: Option<&str>| {
            links::add(
                conn,
                &NewLink {
                    kind: crate::models::Kind::Link,
                    potli_id,
                    group_id: None,
                    url: url.into(),
                    title: Some(format!("T {url}")),
                    note: Some("n".into()),
                    price: price.map(Into::into),
                },
            )
            .unwrap()
            .id
        };
        add(conn, INBOX_ID, "https://inbox.com", None);
        let a = add(conn, goa.id, "https://a.com", Some("6400"));
        add(conn, goa.id, "https://b.com", None);
        links::set_done(conn, a, true).unwrap();
        for (kind, title, price) in [
            (Kind::Photo, "Beach hut", Some("1200")),
            (Kind::Note, "Packing", None),
        ] {
            links::add(
                conn,
                &NewLink {
                    kind,
                    potli_id: goa.id,
                    group_id: None,
                    url: String::new(),
                    title: Some(title.into()),
                    note: Some("towel, hat".into()),
                    price: price.map(Into::into),
                },
            )
            .unwrap();
        }
        let g = groups::create(conn, goa.id, "Stay", &[a]).unwrap();
        groups::set_collapsed(conn, g.id, true).unwrap();
        potlis::rename(conn, INBOX_ID, "My inbox").unwrap();
    }

    #[test]
    fn backups_from_before_items_restore_as_links() {
        let mut src = open_in_memory().unwrap();
        fill(&mut src);
        let mut old: serde_json::Value = serde_json::from_str(&export(&src).unwrap()).unwrap();
        for p in old["potlis"].as_array_mut().unwrap() {
            let links = p["links"].as_array_mut().unwrap();
            links.retain(|l| l["kind"] == "link");
            for l in links {
                l.as_object_mut().unwrap().remove("kind");
            }
        }
        let mut dst = open_in_memory().unwrap();
        restore(&mut dst, &old.to_string()).unwrap();
        let restored = snapshot(&dst).unwrap();
        let kinds: Vec<Kind> = restored
            .potlis
            .iter()
            .flat_map(|p| p.links.iter().chain(p.groups.iter().flat_map(|g| &g.links)))
            .map(|l| l.kind)
            .collect();
        assert_eq!(kinds, vec![Kind::Link; 3]);
    }

    #[test]
    fn export_then_restore_round_trip() {
        let mut src = open_in_memory().unwrap();
        fill(&mut src);
        let json = export(&src).unwrap();

        let mut dst = open_in_memory().unwrap();
        links::add(
            &dst,
            &NewLink {
                kind: crate::models::Kind::Link,
                potli_id: INBOX_ID,
                group_id: None,
                url: "https://old.com".into(),
                title: None,
                note: None,
                price: None,
            },
        )
        .unwrap();
        let summary = restore(&mut dst, &json).unwrap();
        assert_eq!(
            summary,
            RestoreSummary {
                potlis: 2,
                links: 5
            }
        );

        let mut a = snapshot(&src).unwrap();
        let mut b = snapshot(&dst).unwrap();
        a.exported_at = 0;
        b.exported_at = 0;
        assert_eq!(a, b);
    }

    #[test]
    fn bad_backups_change_nothing() {
        let mut conn = open_in_memory().unwrap();
        fill(&mut conn);
        let before = export(&conn).unwrap();
        let good: serde_json::Value = serde_json::from_str(&before).unwrap();

        let mut bad_url = good.clone();
        bad_url["potlis"][1]["links"][0]["url"] = "javascript:alert(1)".into();
        let mut wrong_app = good.clone();
        wrong_app["app"] = "other".into();
        let mut future = good.clone();
        future["version"] = 99.into();
        let mut two_inboxes = good.clone();
        two_inboxes["potlis"][1]["inbox"] = true.into();

        for bad in [
            "not json".to_string(),
            "{}".to_string(),
            bad_url.to_string(),
            wrong_app.to_string(),
            future.to_string(),
            two_inboxes.to_string(),
        ] {
            assert!(
                matches!(restore(&mut conn, &bad), Err(Error::Invalid(_))),
                "{bad:.60}"
            );
        }
        let mut after: Backup = serde_json::from_str(&export(&conn).unwrap()).unwrap();
        let mut orig: Backup = serde_json::from_str(&before).unwrap();
        after.exported_at = 0;
        orig.exported_at = 0;
        assert_eq!(after, orig);
    }
}
