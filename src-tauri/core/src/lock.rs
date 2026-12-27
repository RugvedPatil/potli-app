//! Locked potlis, the database side.
//!
//! Rust never holds a key. Kotlin does the crypto (Android Keystore and
//! javax.crypto: AES-256-GCM, a fresh nonce per piece). This module gathers
//! the plain pieces to encrypt, swaps the encrypted pieces in all at once,
//! and rebuilds items from what Kotlin decrypted.
//!
//! While a potli is locked its rows keep only id, potli, group and position.
//! Every other field sits in `sealed`; each picture's bytes are ciphertext.
//! Nothing in a locked potli can change: writes fail with `Error::Locked`
//! until the lock is turned off.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::now;
use crate::models::{Group, Kind, Link};
use crate::potlis::INBOX_ID;
use crate::preview::store;
use crate::{Error, Result, groups, links};

pub const MIN_PASSPHRASE: usize = 8;
pub const MAX_PASSPHRASE: usize = 256;
/// PBKDF2-HMAC-SHA256 rounds for the passphrase key (OWASP's 2023 floor).
pub const ROUNDS: u32 = 600_000;

/// What a piece is. Kotlin binds it into the encryption, so a group name
/// cannot be passed off as an item or a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tag {
    Item,
    Group,
    Image,
}

/// One piece to encrypt or decrypt: an item's fields, a group, or a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub tag: Tag,
    /// The link or group id it belongs to.
    pub row: i64,
    pub data: Vec<u8>,
}

/// The stored lock: never the key itself, only its two wrapped copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockRecord {
    pub lock_id: Vec<u8>,
    pub salt: Vec<u8>,
    pub rounds: u32,
    pub pass_wrapped: Vec<u8>,
    /// None once the fingerprint key is gone: a new fingerprint, or another phone.
    pub bio_wrapped: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SealedItem {
    kind: Kind,
    url: String,
    title: Option<String>,
    note: Option<String>,
    price: Option<String>,
    price_at: Option<i64>,
    done: bool,
    created_at: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SealedGroup {
    name: String,
    created_at: i64,
}

pub fn is_locked(conn: &Connection, potli_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM potli_locks WHERE potli_id = ?1)",
        params![potli_id],
        |r| r.get(0),
    )?)
}

/// Every write into a potli checks this first.
pub fn require_unlocked(conn: &Connection, potli_id: i64) -> Result<()> {
    if is_locked(conn, potli_id)? {
        Err(Error::Locked)
    } else {
        Ok(())
    }
}

pub fn record(conn: &Connection, potli_id: i64) -> Result<Option<LockRecord>> {
    Ok(conn
        .query_row(
            "SELECT lock_id, salt, rounds, pass_wrapped, bio_wrapped FROM potli_locks WHERE potli_id = ?1",
            params![potli_id],
            |r| {
                Ok(LockRecord {
                    lock_id: r.get(0)?,
                    salt: r.get(1)?,
                    rounds: r.get(2)?,
                    pass_wrapped: r.get(3)?,
                    bio_wrapped: r.get(4)?,
                })
            },
        )
        .optional()?)
}

/// Checks a new passphrase: long enough to be worth the rounds.
pub fn check_passphrase(passphrase: &str) -> Result<()> {
    let n = passphrase.chars().count();
    if n < MIN_PASSPHRASE {
        return Err(Error::Invalid(format!(
            "The passphrase needs at least {MIN_PASSPHRASE} characters"
        )));
    }
    if n > MAX_PASSPHRASE {
        return Err(Error::Invalid(format!(
            "The passphrase can have at most {MAX_PASSPHRASE} characters"
        )));
    }
    Ok(())
}

/// Checks a potli can be locked, before any key is made.
pub fn check_lockable(conn: &Connection, potli_id: i64) -> Result<()> {
    if potli_id == INBOX_ID {
        return Err(Error::Invalid(
            "Inbox can't be locked: links shared from other apps land there".into(),
        ));
    }
    links::require_potli(conn, potli_id)?;
    if is_locked(conn, potli_id)? {
        return Err(Error::Invalid("This potli is already locked".into()));
    }
    Ok(())
}

/// Every plain piece of a potli, in a fixed order: items, groups, pictures.
pub fn gather(conn: &Connection, potli_id: i64) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    for l in links::list(conn, potli_id)? {
        let item = SealedItem {
            kind: l.kind,
            url: l.url,
            title: l.title,
            note: l.note,
            price: l.price,
            price_at: l.price_at,
            done: l.done,
            created_at: l.created_at,
        };
        parts.push(Part {
            tag: Tag::Item,
            row: l.id,
            data: to_json(&item)?,
        });
    }
    for g in groups::list(conn, potli_id)? {
        let group = SealedGroup {
            name: g.name,
            created_at: g.created_at,
        };
        parts.push(Part {
            tag: Tag::Group,
            row: g.id,
            data: to_json(&group)?,
        });
    }
    let mut stmt = conn.prepare(
        "SELECT i.link_id, i.mime, i.bytes FROM link_images i JOIN links l ON l.id = i.link_id
         WHERE l.potli_id = ?1 ORDER BY i.link_id",
    )?;
    let rows = stmt.query_map(params![potli_id], |r| {
        let mime: String = r.get(1)?;
        let bytes: Vec<u8> = r.get(2)?;
        // The type travels inside the ciphertext too: "image/jpeg\0<bytes>".
        let mut data = mime.into_bytes();
        data.push(0);
        data.extend_from_slice(&bytes);
        Ok(Part {
            tag: Tag::Image,
            row: r.get(0)?,
            data,
        })
    })?;
    for p in rows {
        parts.push(p?);
    }
    Ok(parts)
}

/// Swaps a potli's plain pieces for their encrypted copies in one
/// transaction. `plain` is what was gathered and sent to be sealed; if the
/// potli changed since, nothing is written.
pub fn apply_lock(
    conn: &mut Connection,
    potli_id: i64,
    record: &LockRecord,
    plain: &[Part],
    sealed: &[Vec<u8>],
) -> Result<()> {
    if plain.len() != sealed.len() {
        return Err(Error::Internal("sealed pieces do not match".into()));
    }
    let tx = conn.transaction()?;
    check_lockable(&tx, potli_id)?;
    if gather(&tx, potli_id)? != plain {
        return Err(changed());
    }
    tx.execute(
        "INSERT INTO potli_locks (potli_id, lock_id, salt, rounds, pass_wrapped, bio_wrapped, locked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            potli_id,
            record.lock_id,
            record.salt,
            record.rounds,
            record.pass_wrapped,
            record.bio_wrapped,
            now()?
        ],
    )?;
    for (part, blob) in plain.iter().zip(sealed) {
        // kind goes back to the column default: the real kind is sealed, and
        // every query that reads kind also skips sealed rows.
        let sql = match part.tag {
            Tag::Item => {
                "UPDATE links SET url = '', title = NULL, note = NULL, price = NULL, price_at = NULL,
                    done = 0, created_at = 0, kind = 'link', sealed = ?1
                 WHERE id = ?2 AND potli_id = ?3"
            }
            Tag::Group => {
                "UPDATE link_groups SET name = '', created_at = 0, sealed = ?1
                 WHERE id = ?2 AND potli_id = ?3"
            }
            Tag::Image => {
                "UPDATE link_images SET mime = 'application/octet-stream', bytes = ?1
                 WHERE link_id = ?2 AND link_id IN (SELECT id FROM links WHERE potli_id = ?3)"
            }
        };
        if tx.execute(sql, params![blob, part.row, potli_id])? != 1 {
            return Err(changed());
        }
    }
    tx.commit()?;
    Ok(())
}

/// A locked potli's encrypted pieces, in the same order as `gather`.
/// Pictures only when asked: listing items does not need them.
pub fn sealed(conn: &Connection, potli_id: i64, images: bool) -> Result<Vec<Part>> {
    if !is_locked(conn, potli_id)? {
        return Err(Error::Invalid("This potli is not locked".into()));
    }
    let mut parts = Vec::new();
    let mut read = |sql: &str, tag: Tag| -> Result<()> {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![potli_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))
        })?;
        for row in rows {
            let (id, data) = row?;
            let data =
                data.ok_or_else(|| Error::Internal("a locked potli has a plain row".into()))?;
            parts.push(Part { tag, row: id, data });
        }
        Ok(())
    };
    read(
        "SELECT id, sealed FROM links WHERE potli_id = ?1 ORDER BY position, id",
        Tag::Item,
    )?;
    read(
        "SELECT id, sealed FROM link_groups WHERE potli_id = ?1 ORDER BY position, id",
        Tag::Group,
    )?;
    if images {
        read(
            "SELECT i.link_id, i.bytes FROM link_images i JOIN links l ON l.id = i.link_id
             WHERE l.potli_id = ?1 ORDER BY i.link_id",
            Tag::Image,
        )?;
    }
    Ok(parts)
}

/// One item's encrypted picture, if it is in a locked potli and has one.
pub fn sealed_image(conn: &Connection, link_id: i64) -> Result<Option<(i64, Part)>> {
    Ok(conn
        .query_row(
            "SELECT l.potli_id, i.bytes FROM link_images i JOIN links l ON l.id = i.link_id
             WHERE i.link_id = ?1 AND l.potli_id IN (SELECT potli_id FROM potli_locks)",
            params![link_id],
            |r| {
                Ok((
                    r.get(0)?,
                    Part {
                        tag: Tag::Image,
                        row: link_id,
                        data: r.get(1)?,
                    },
                ))
            },
        )
        .optional()?)
}

/// A locked potli's items, rebuilt from decrypted pieces.
pub fn open_links(conn: &Connection, potli_id: i64, opened: &[Part]) -> Result<Vec<Link>> {
    let plain = by_row(opened, Tag::Item);
    let mut out = Vec::new();
    for l in links::list(conn, potli_id)? {
        let s: SealedItem = from_json(plain.get(&l.id).copied())?;
        out.push(Link {
            kind: s.kind,
            url: s.url,
            title: s.title,
            note: s.note,
            price: s.price,
            price_at: s.price_at,
            done: s.done,
            created_at: s.created_at,
            ..l
        });
    }
    Ok(out)
}

/// A locked potli's groups, rebuilt from decrypted pieces.
pub fn open_groups(conn: &Connection, potli_id: i64, opened: &[Part]) -> Result<Vec<Group>> {
    let plain = by_row(opened, Tag::Group);
    let mut out = Vec::new();
    for g in groups::list(conn, potli_id)? {
        let s: SealedGroup = from_json(plain.get(&g.id).copied())?;
        out.push(Group {
            name: s.name,
            created_at: s.created_at,
            ..g
        });
    }
    Ok(out)
}

/// A decrypted picture: its type and bytes.
pub fn open_image(plain: &[u8]) -> Result<(String, Vec<u8>)> {
    let bad = || Error::Internal("a locked picture is damaged".into());
    let at = plain.iter().position(|&b| b == 0).ok_or_else(bad)?;
    let mime = std::str::from_utf8(&plain[..at]).map_err(|_| bad())?;
    let bytes = &plain[at + 1..];
    // The same check a picture passes on the way in.
    let (sniffed, _) = store::checked(bytes).ok_or_else(bad)?;
    if sniffed != mime {
        return Err(bad());
    }
    Ok((mime.to_string(), bytes.to_vec()))
}

/// Turns the lock off: writes the decrypted pieces back in one transaction
/// and forgets the lock. `seen` is what was sent to be decrypted; if the
/// potli changed since, nothing is written.
pub fn remove_lock(
    conn: &mut Connection,
    potli_id: i64,
    seen: &[Part],
    plain: &[Vec<u8>],
) -> Result<()> {
    if seen.len() != plain.len() {
        return Err(Error::Internal("decrypted pieces do not match".into()));
    }
    let tx = conn.transaction()?;
    if sealed(&tx, potli_id, true)? != seen {
        return Err(changed());
    }
    for (part, data) in seen.iter().zip(plain) {
        let n = match part.tag {
            Tag::Item => {
                let s: SealedItem = from_json(Some(data))?;
                tx.execute(
                    "UPDATE links SET kind = ?1, url = ?2, title = ?3, note = ?4, price = ?5,
                        price_at = ?6, done = ?7, created_at = ?8, sealed = NULL
                     WHERE id = ?9 AND potli_id = ?10",
                    params![
                        s.kind,
                        s.url,
                        s.title,
                        s.note,
                        s.price,
                        s.price_at,
                        s.done,
                        s.created_at,
                        part.row,
                        potli_id
                    ],
                )?
            }
            Tag::Group => {
                let s: SealedGroup = from_json(Some(data))?;
                tx.execute(
                    "UPDATE link_groups SET name = ?1, created_at = ?2, sealed = NULL
                     WHERE id = ?3 AND potli_id = ?4",
                    params![s.name, s.created_at, part.row, potli_id],
                )?
            }
            Tag::Image => {
                let (mime, bytes) = open_image(data)?;
                tx.execute(
                    "UPDATE link_images SET mime = ?1, bytes = ?2 WHERE link_id = ?3",
                    params![mime, bytes, part.row],
                )?
            }
        };
        if n != 1 {
            return Err(changed());
        }
    }
    tx.execute(
        "DELETE FROM potli_locks WHERE potli_id = ?1",
        params![potli_id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Stores a new fingerprint-wrapped key, or None when the old one stopped working.
pub fn set_bio(conn: &Connection, potli_id: i64, bio_wrapped: Option<&[u8]>) -> Result<()> {
    let n = conn.execute(
        "UPDATE potli_locks SET bio_wrapped = ?1 WHERE potli_id = ?2",
        params![bio_wrapped, potli_id],
    )?;
    if n == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Rewrites the file so the pages a lock replaced are gone, not just free.
/// Cannot run inside a transaction.
pub fn compact(conn: &Connection) -> Result<()> {
    conn.execute_batch("VACUUM")?;
    Ok(())
}

fn changed() -> Error {
    Error::Invalid("The potli changed while this ran. Nothing was changed; try again.".into())
}

fn by_row(parts: &[Part], tag: Tag) -> HashMap<i64, &[u8]> {
    parts
        .iter()
        .filter(|p| p.tag == tag)
        .map(|p| (p.row, p.data.as_slice()))
        .collect()
}

fn to_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|e| Error::Internal(format!("could not pack a piece: {e}")))
}

fn from_json<'a, T: Deserialize<'a>>(data: Option<&'a [u8]>) -> Result<T> {
    let bad = || Error::Internal("a locked piece is missing or damaged".into());
    serde_json::from_slice(data.ok_or_else(bad)?).map_err(|_| bad())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, open_in_memory};
    use crate::models::{LinkUpdate, NewLink, NewPotli};
    use crate::{backup, potlis, share};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest-of-the-picture";
    const SECRET: &str = "zebra-cabana-7731";

    // Stands in for Kotlin's AES-GCM: reversible, and the plain text is gone.
    fn fake_seal(parts: &[Part]) -> Vec<Vec<u8>> {
        parts
            .iter()
            .map(|p| p.data.iter().map(|b| b ^ 0xA5).collect())
            .collect()
    }

    fn fake_open(parts: &[Part]) -> Vec<Part> {
        parts
            .iter()
            .map(|p| Part {
                data: p.data.iter().map(|b| b ^ 0xA5).collect(),
                ..p.clone()
            })
            .collect()
    }

    fn test_record() -> LockRecord {
        LockRecord {
            lock_id: vec![7; 16],
            salt: vec![9; 16],
            rounds: ROUNDS,
            pass_wrapped: vec![1; 60],
            bio_wrapped: Some(vec![2; 60]),
        }
    }

    fn new_item(potli_id: i64, kind: Kind, url: &str, title: &str, price: Option<&str>) -> NewLink {
        NewLink {
            kind,
            potli_id,
            group_id: None,
            url: url.into(),
            title: Some(title.into()),
            note: Some(format!("{title} {SECRET}")),
            price: price.map(Into::into),
        }
    }

    /// A potli with a priced link, a photo with its picture, a note and a group.
    fn goa(conn: &mut Connection) -> i64 {
        let id = potlis::create(
            conn,
            &NewPotli {
                name: "Goa".into(),
                emoji: None,
                color: None,
            },
        )
        .unwrap()
        .id;
        let g = groups::create(conn, id, &format!("Stay {SECRET}"), &[]).unwrap();
        let mut link = new_item(
            id,
            Kind::Link,
            &format!("https://{SECRET}.example/"),
            "Villa",
            Some("4500"),
        );
        link.group_id = Some(g.id);
        links::add(conn, &link).unwrap();
        store::add_photo(
            conn,
            &new_item(id, Kind::Photo, "", "Sandals", Some("450")),
            PNG,
        )
        .unwrap();
        links::add(conn, &new_item(id, Kind::Note, "", "Packing", None)).unwrap();
        id
    }

    fn lock_now(conn: &mut Connection, id: i64) {
        let plain = gather(conn, id).unwrap();
        apply_lock(conn, id, &test_record(), &plain, &fake_seal(&plain)).unwrap();
    }

    #[test]
    fn lock_hides_every_field_and_turning_it_off_restores_them() {
        let mut conn = open_in_memory().unwrap();
        let id = goa(&mut conn);
        let before_links = links::list(&conn, id).unwrap();
        let before_groups = groups::list(&conn, id).unwrap();
        let photo = before_links
            .iter()
            .find(|l| l.kind == Kind::Photo)
            .unwrap()
            .id;

        lock_now(&mut conn, id);
        assert!(potlis::get(&conn, id).unwrap().locked);

        // What is stored says nothing: no text, kind, price, date or picture.
        for l in links::list(&conn, id).unwrap() {
            assert_eq!(
                (l.url.as_str(), l.title.as_deref(), l.note.as_deref()),
                ("", None, None)
            );
            assert_eq!(
                (l.price.as_deref(), l.price_at, l.created_at, l.done),
                (None, None, 0, false)
            );
        }
        assert!(
            groups::list(&conn, id)
                .unwrap()
                .iter()
                .all(|g| g.name.is_empty())
        );
        assert_ne!(store::image(&conn, photo).unwrap().unwrap().1, PNG);
        assert_eq!(potlis::get(&conn, id).unwrap().total, 0.0);

        // Decrypting gives back exactly what was there.
        let opened = fake_open(&sealed(&conn, id, false).unwrap());
        assert_eq!(open_links(&conn, id, &opened).unwrap(), before_links);
        assert_eq!(open_groups(&conn, id, &opened).unwrap(), before_groups);
        let (_, pic) = sealed_image(&conn, photo).unwrap().unwrap();
        let pic = fake_open(&[pic]);
        assert_eq!(
            open_image(&pic[0].data).unwrap(),
            ("image/png".to_string(), PNG.to_vec())
        );

        // Turning the lock off writes everything back and forgets the lock.
        let seen = sealed(&conn, id, true).unwrap();
        let plain: Vec<Vec<u8>> = fake_open(&seen).into_iter().map(|p| p.data).collect();
        remove_lock(&mut conn, id, &seen, &plain).unwrap();
        assert!(!potlis::get(&conn, id).unwrap().locked);
        assert_eq!(links::list(&conn, id).unwrap(), before_links);
        assert_eq!(groups::list(&conn, id).unwrap(), before_groups);
        assert_eq!(store::image(&conn, photo).unwrap().unwrap().1, PNG);
        assert!(record(&conn, id).unwrap().is_none());
    }

    #[test]
    fn nothing_reads_or_writes_a_locked_potli() {
        let mut conn = open_in_memory().unwrap();
        let id = goa(&mut conn);
        let item = links::list(&conn, id).unwrap()[0].clone();
        let group = groups::list(&conn, id).unwrap()[0].id;
        lock_now(&mut conn, id);

        assert!(links::search(&conn, "Villa").unwrap().is_empty());
        assert!(links::search(&conn, SECRET).unwrap().is_empty());
        assert!(matches!(
            share::potli_text(&conn, id, "₹"),
            Err(Error::Locked)
        ));
        assert_eq!(potlis::totals(&conn, id, None).unwrap().total, 0.0);
        assert!(store::missing(&conn).unwrap().is_empty());
        assert_eq!(store::stats(&conn).unwrap().bytes, 0);
        // "Clear saved pictures" must not touch a locked photo.
        store::clear(&conn).unwrap();
        assert_eq!(
            sealed(&conn, id, true)
                .unwrap()
                .iter()
                .filter(|p| p.tag == Tag::Image)
                .count(),
            1
        );

        let locked = |r: Result<()>| assert!(matches!(r, Err(Error::Locked)), "{r:?}");
        locked(links::add(&conn, &new_item(id, Kind::Note, "", "More", None)).map(|_| ()));
        locked(
            store::add_photo(&mut conn, &new_item(id, Kind::Photo, "", "P", None), PNG).map(|_| ()),
        );
        let update = LinkUpdate {
            potli_id: id,
            group_id: None,
            url: "https://a.com".into(),
            title: None,
            note: None,
            price: None,
            done: true,
        };
        locked(links::update(&conn, item.id, &update).map(|_| ()));
        locked(links::set_done(&conn, item.id, true).map(|_| ()));
        locked(links::delete(&conn, item.id));
        locked(store::set_image(&conn, item.id, Some(PNG)).map(|_| ()));
        locked(groups::create(&mut conn, id, "New", &[]).map(|_| ()));
        locked(groups::rename(&conn, group, "New").map(|_| ()));
        locked(groups::delete(&conn, group));
        locked(groups::reorder(&mut conn, id, &[group]));
        locked(groups::move_links(&mut conn, id, None, &[item.id]));

        // Moving an Inbox item into the locked potli is a write into it too.
        let inbox = links::add(
            &conn,
            &new_item(potlis::INBOX_ID, Kind::Note, "", "In", None),
        )
        .unwrap();
        let into = LinkUpdate {
            potli_id: id,
            group_id: None,
            url: String::new(),
            title: Some("In".into()),
            note: None,
            price: None,
            done: false,
        };
        locked(links::update(&conn, inbox.id, &into).map(|_| ()));
    }

    #[test]
    fn a_lock_is_all_or_nothing() {
        let mut conn = open_in_memory().unwrap();
        let id = goa(&mut conn);
        let before = links::list(&conn, id).unwrap();
        let plain = gather(&conn, id).unwrap();
        // The potli changes while Kotlin is encrypting: nothing gets locked.
        links::set_done(&conn, before[0].id, true).unwrap();
        assert!(apply_lock(&mut conn, id, &test_record(), &plain, &fake_seal(&plain)).is_err());
        assert!(!is_locked(&conn, id).unwrap());
        assert!(
            links::list(&conn, id)
                .unwrap()
                .iter()
                .all(|l| l.title.is_some())
        );

        // Inbox, an unknown potli, or locking twice.
        assert!(check_lockable(&conn, potlis::INBOX_ID).is_err());
        assert!(matches!(check_lockable(&conn, 999), Err(Error::NotFound)));
        lock_now(&mut conn, id);
        assert!(check_lockable(&conn, id).is_err());

        // Turning it off after a change also writes nothing.
        let seen = sealed(&conn, id, true).unwrap();
        let mut plain: Vec<Vec<u8>> = fake_open(&seen).into_iter().map(|p| p.data).collect();
        plain.pop();
        assert!(remove_lock(&mut conn, id, &seen, &plain).is_err());
        assert!(is_locked(&conn, id).unwrap());
    }

    #[test]
    fn passphrase_needs_eight_characters() {
        assert!(check_passphrase("seven77").is_err());
        assert!(check_passphrase("eight888").is_ok());
        assert!(
            check_passphrase("ąęśćżźńł").is_ok(),
            "counts characters, not bytes"
        );
        assert!(check_passphrase(&"x".repeat(MAX_PASSPHRASE + 1)).is_err());
    }

    #[test]
    fn no_plain_text_is_left_in_the_database_file() {
        let path = std::env::temp_dir().join(format!("potli-lock-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let mut conn = open(&path).unwrap();
            let id = goa(&mut conn);
            // Edits leave old copies in free pages; those must go too.
            for l in links::list(&conn, id).unwrap() {
                links::set_done(&conn, l.id, true).unwrap();
            }
            lock_now(&mut conn, id);
            compact(&conn).unwrap();
        }
        let raw = std::fs::read(&path).unwrap();
        let journal = path.with_extension("db-journal");
        let found = |needle: &[u8]| raw.windows(needle.len()).any(|w| w == needle);
        let leaks: Vec<&str> = [SECRET, "Villa", "Sandals", "Packing", "rest-of-the-picture"]
            .into_iter()
            .filter(|s| found(s.as_bytes()))
            .collect();
        let _ = std::fs::remove_file(&path);
        assert!(leaks.is_empty(), "plain text left in the file: {leaks:?}");
        assert!(
            !journal.exists(),
            "the rollback journal is deleted after commit"
        );
    }

    #[test]
    fn a_locked_potli_survives_a_backup_still_locked() {
        let mut src = open_in_memory().unwrap();
        let id = goa(&mut src);
        let original = links::list(&src, id).unwrap();
        lock_now(&mut src, id);
        let json = backup::export(&src).unwrap();
        assert!(!json.contains(SECRET) && !json.contains("Villa"));

        let mut dst = open_in_memory().unwrap();
        backup::restore(&mut dst, &json).unwrap();
        let goa = potlis::list(&dst)
            .unwrap()
            .into_iter()
            .find(|p| p.name == "Goa")
            .unwrap();
        assert!(goa.locked);
        let rec = record(&dst, goa.id).unwrap().unwrap();
        // Same lock and passphrase copy; the fingerprint key stays behind.
        assert_eq!(
            (rec.lock_id, rec.salt, rec.pass_wrapped),
            (
                test_record().lock_id,
                test_record().salt,
                test_record().pass_wrapped
            )
        );
        assert_eq!(rec.bio_wrapped, None);

        let opened = fake_open(&sealed(&dst, goa.id, false).unwrap());
        let restored = open_links(&dst, goa.id, &opened).unwrap();
        let strip = |l: &Link| {
            (
                l.kind,
                l.url.clone(),
                l.title.clone(),
                l.note.clone(),
                l.price.clone(),
                l.done,
            )
        };
        // Restore puts ungrouped items first, as it does for any potli.
        let sorted = |ls: &[Link]| {
            let mut v: Vec<_> = ls.iter().map(strip).collect();
            v.sort_by(|a, b| a.2.cmp(&b.2));
            v
        };
        assert_eq!(sorted(&restored), sorted(&original));
    }

    #[test]
    fn a_backup_cannot_smuggle_plain_or_damaged_locked_data() {
        let mut src = open_in_memory().unwrap();
        let id = goa(&mut src);
        lock_now(&mut src, id);
        let json: serde_json::Value = serde_json::from_str(&backup::export(&src).unwrap()).unwrap();
        let goa_at = json["potlis"]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p["name"] == "Goa")
            .unwrap();

        let mut tries: Vec<serde_json::Value> = Vec::new();
        let mut t = json.clone();
        t["potlis"][goa_at]["links"][0]
            .as_object_mut()
            .unwrap()
            .remove("sealed");
        tries.push(t);
        let mut t = json.clone();
        t["potlis"][goa_at]["lock"]["rounds"] = 1000.into();
        tries.push(t);
        let mut t = json.clone();
        t["potlis"][0]["lock"] = json["potlis"][goa_at]["lock"].clone();
        t["potlis"][0]["inbox"] = true.into();
        tries.push(t);
        let mut t = json.clone();
        t["potlis"][goa_at].as_object_mut().unwrap().remove("lock");
        tries.push(t);
        for bad in tries {
            let mut dst = open_in_memory().unwrap();
            assert!(backup::restore(&mut dst, &bad.to_string()).is_err());
        }
    }
}
