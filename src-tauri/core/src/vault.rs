//! Facts about the photos in the vault. Encryption and the files themselves
//! live in Kotlin (Android Keystore); SQLite only knows ids, sizes and dates,
//! so a copied database reveals how many photos there are, never what.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::db::now;
use crate::{Error, Result};

/// Kotlin names files with 32 lowercase hex characters (a random UUID).
pub const ID_LEN: usize = 32;
/// Matches the Kotlin cap on one original.
pub const MAX_PHOTO_BYTES: i64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItem {
    pub id: String,
    pub mime: String,
    pub bytes: i64,
    pub width: i64,
    pub height: i64,
    #[serde(default)]
    pub added_at: i64,
}

pub fn valid_id(id: &str) -> bool {
    id.len() == ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn check(item: &VaultItem) -> Result<()> {
    let mime_ok = item.mime.len() <= 64
        && item.mime.starts_with("image/")
        && item.mime[6..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'));
    if !valid_id(&item.id)
        || !mime_ok
        || !(1..=MAX_PHOTO_BYTES).contains(&item.bytes)
        || !(1..=100_000).contains(&item.width)
        || !(1..=100_000).contains(&item.height)
    {
        return Err(Error::Internal(
            "the vault sent a malformed photo record".into(),
        ));
    }
    Ok(())
}

/// All or nothing: a record without its file, or the reverse, is worse than
/// a failed import the user can retry.
pub fn add(conn: &mut Connection, items: &[VaultItem]) -> Result<()> {
    for item in items {
        check(item)?;
    }
    let at = now()?;
    let tx = conn.transaction()?;
    for item in items {
        tx.execute(
            "INSERT INTO vault_items (id, mime, bytes, width, height, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![item.id, item.mime, item.bytes, item.width, item.height, at],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Newest first, like a phone gallery.
pub fn list(conn: &Connection) -> Result<Vec<VaultItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, mime, bytes, width, height, added_at FROM vault_items
         ORDER BY added_at DESC, rowid DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(VaultItem {
            id: r.get(0)?,
            mime: r.get(1)?,
            bytes: r.get(2)?,
            width: r.get(3)?,
            height: r.get(4)?,
            added_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: &str) -> Result<VaultItem> {
    list(conn)?
        .into_iter()
        .find(|i| i.id == id)
        .ok_or(Error::NotFound)
}

pub fn delete(conn: &mut Connection, ids: &[String]) -> Result<()> {
    if ids.iter().any(|id| !valid_id(id)) {
        return Err(Error::Invalid("Unknown photo".into()));
    }
    let tx = conn.transaction()?;
    for id in ids {
        tx.execute("DELETE FROM vault_items WHERE id = ?1", params![id])?;
    }
    tx.commit()?;
    Ok(())
}

/// Used when the vault is erased (a forgotten PIN).
pub fn clear(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM vault_items", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    fn item(id: char) -> VaultItem {
        VaultItem {
            id: id.to_string().repeat(ID_LEN),
            mime: "image/jpeg".into(),
            bytes: 1000,
            width: 40,
            height: 30,
            added_at: 0,
        }
    }

    #[test]
    fn adds_lists_and_deletes() {
        let mut conn = open_in_memory().unwrap();
        add(&mut conn, &[item('a'), item('b')]).unwrap();
        let ids: Vec<String> = list(&conn).unwrap().into_iter().map(|i| i.id).collect();
        // Same second, so newest-first falls back to insert order reversed.
        assert_eq!(ids, vec!["b".repeat(32), "a".repeat(32)]);
        assert_eq!(get(&conn, &"a".repeat(32)).unwrap().width, 40);
        delete(&mut conn, &["a".repeat(32)]).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        clear(&conn).unwrap();
        assert!(list(&conn).unwrap().is_empty());
    }

    #[test]
    fn one_bad_record_adds_nothing() {
        let mut conn = open_in_memory().unwrap();
        let mut bad = item('c');
        bad.mime = "text/html".into();
        assert!(add(&mut conn, &[item('a'), bad]).is_err());
        assert!(add(&mut conn, &[item('a'), item('a')]).is_err());
        assert!(list(&conn).unwrap().is_empty());
    }

    #[test]
    fn ids_must_be_lowercase_hex() {
        assert!(valid_id(&"0f".repeat(16)));
        assert!(!valid_id(&"0F".repeat(16)));
        assert!(!valid_id("../../etc/passwd"));
        assert!(!valid_id(&"a".repeat(31)));
        let mut conn = open_in_memory().unwrap();
        assert!(delete(&mut conn, &["../x".into()]).is_err());
    }
}
