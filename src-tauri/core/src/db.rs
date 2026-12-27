use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub use rusqlite::Connection;

use crate::{Error, Result};

/// Applied in order. Index + 1 is the schema version stored in `user_version`.
/// Never edit a shipped entry: add a new one.
const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/001_init.sql"),
    include_str!("../../migrations/002_link_images.sql"),
    include_str!("../../migrations/003_groups.sql"),
    include_str!("../../migrations/004_vault.sql"),
    include_str!("../../migrations/005_items.sql"),
    include_str!("../../migrations/006_potli_settings.sql"),
    include_str!("../../migrations/007_locks.sql"),
];

pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    prepare(conn)
}

pub fn open_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    prepare(conn)
}

fn prepare(mut conn: Connection) -> Result<Connection> {
    // secure_delete zeroes freed pages, so text a lock replaced is not left
    // in the file. temp_store keeps sorts and VACUUM's copy in memory, never
    // in a temp file. The journal stays the default rollback journal, which
    // is deleted after each commit (no WAL holding old pages).
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON; PRAGMA temp_store = MEMORY;",
    )?;
    // The pragma is a silent no-op inside a transaction or on builds without
    // FK support, so check it really took.
    let on: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    if on != 1 {
        return Err(Error::Internal("could not enable foreign keys".into()));
    }
    migrate(&mut conn)?;
    Ok(conn)
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let target = MIGRATIONS.len() as i64;
    if current > target {
        return Err(Error::Internal(format!(
            "database version {current} is newer than this app ({target})"
        )));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        // PRAGMA cannot take bound parameters; the value is our own integer.
        tx.execute_batch(&format!("PRAGMA user_version = {};", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}

pub fn now() -> Result<i64> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Error::Internal(format!("clock before 1970: {e}")))?
        .as_secs();
    i64::try_from(secs).map_err(|e| Error::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_and_seeds_inbox() {
        let conn = open_in_memory().unwrap();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
        let name: String = conn
            .query_row("SELECT name FROM potlis WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Inbox");
    }

    /// A version-4 database (links only) upgraded to now: every link, price,
    /// price date, bought state, group, order and picture is kept, as a link.
    #[test]
    fn items_migration_keeps_existing_links() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for sql in &MIGRATIONS[..4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            "PRAGMA user_version = 4;
             INSERT INTO potlis (id, name, position, created_at) VALUES (2, 'Wishlist', 1, 10);
             INSERT INTO link_groups (id, potli_id, name, position, collapsed, created_at)
                 VALUES (7, 2, 'Shoes', 0, 1, 11);
             INSERT INTO links (id, potli_id, url, title, note, price, done, position, created_at, group_id, price_at)
                 VALUES (1, 1, 'https://a.com', 'A', 'note a', '6400', 0, 0, 100, NULL, 100),
                        (2, 2, 'https://b.com', 'B', NULL, '549.5', 1, 1, 101, 7, 150),
                        (3, 2, 'https://c.com', NULL, NULL, NULL, 0, 0, 102, NULL, NULL);
             INSERT INTO link_images (link_id, mime, bytes, fetched_at)
                 VALUES (2, 'image/png', x'89504e47', 160);",
        )
        .unwrap();
        let before: Vec<String> = dump(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(dump(&conn), before);
        let kinds: Vec<String> = conn
            .prepare("SELECT kind FROM links ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(kinds, ["link", "link", "link"]);
        let pictures: i64 = conn
            .query_row("SELECT COUNT(*) FROM link_images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(pictures, 1);
        let collapsed: bool = conn
            .query_row("SELECT collapsed FROM link_groups WHERE id = 7", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(collapsed);
    }

    fn dump(conn: &Connection) -> Vec<String> {
        conn.prepare(
            "SELECT id, potli_id, url, title, note, price, done, position, created_at,
                    group_id, price_at FROM links ORDER BY id",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((0..11)
                .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                .collect::<Vec<_>>()
                .join("|"))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    #[test]
    fn reopening_does_not_rerun_migrations() {
        let dir = std::env::temp_dir().join(format!("potli-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("reopen.db");
        let _ = std::fs::remove_file(&path);
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM potlis", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        drop(conn);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
