//! Locked potlis: the glue between the database (potli-core) and the keys
//! (PotliPlugin.kt). Rust never sees a key. It sends plain pieces to be
//! sealed and sealed pieces to be opened, and writes the results.
//!
//! The database guard is never held across a call into Kotlin: those wait
//! for the user's fingerprint. Writes check the potli did not change in
//! between (potli-core's `apply_lock` and `remove_lock` compare).

use potli_core::lock::{self as core_lock, LockRecord, Part};
use potli_core::models::{Group, Link, Potli};
use potli_core::{Error, base64, groups, links, potlis};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, State};

use super::lock;
use crate::AppState;
use crate::native;

/// Pieces per call into Kotlin stay under this, so a potli full of photos
/// never builds one giant message.
const BATCH_BYTES: usize = 2 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockState {
    pub locked: bool,
    /// Unlocked for now: items can be read until it relocks.
    pub open: bool,
    /// The fingerprint can open it; otherwise only the passphrase.
    pub fingerprint: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    ok: bool,
    lock_id: Option<String>,
    salt: Option<String>,
    pass_wrapped: Option<String>,
    bio_wrapped: Option<String>,
}

#[derive(Deserialize)]
struct Pieces {
    parts: Vec<String>,
}

#[derive(Deserialize)]
struct Opened {
    open: bool,
    fingerprint: bool,
}

#[derive(Deserialize)]
struct Unlocked {
    result: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rewrapped {
    ok: bool,
    bio_wrapped: Option<String>,
}

fn record_of(state: &AppState, potli_id: i64) -> Result<LockRecord, Error> {
    core_lock::record(&*lock(state)?, potli_id)?
        .ok_or_else(|| Error::Invalid("This potli is not locked".into()))
}

/// Sends pieces through Kotlin in batches; one result per piece, in order.
async fn through(
    app: &AppHandle,
    command: &str,
    potli_id: i64,
    lock_id: &[u8],
    parts: &[Part],
) -> Result<Vec<Vec<u8>>, Error> {
    let lock_id = base64::encode(lock_id);
    let mut out = Vec::with_capacity(parts.len());
    let mut start = 0;
    while start < parts.len() {
        let mut end = start;
        let mut size = 0;
        while end < parts.len() && (end == start || size + parts[end].data.len() <= BATCH_BYTES) {
            size += parts[end].data.len();
            end += 1;
        }
        let batch: Vec<_> = parts[start..end]
            .iter()
            .map(|p| json!({ "tag": p.tag, "data": base64::encode(&p.data) }))
            .collect();
        let r: Pieces = native::call(
            app,
            command,
            json!({ "potliId": potli_id, "lockId": lock_id, "parts": batch }),
        )
        .await?;
        if r.parts.len() != end - start {
            return Err(Error::Internal(
                "the lock returned the wrong number of pieces".into(),
            ));
        }
        for p in r.parts {
            out.push(base64::decode(&p)?);
        }
        start = end;
    }
    Ok(out)
}

/// Decrypted copies of a locked potli's pieces. Fails with Locked unless
/// the potli is open (Kotlin holds its key only then).
async fn open_parts(
    app: &AppHandle,
    state: &AppState,
    potli_id: i64,
    images: bool,
) -> Result<(Vec<Part>, Vec<Vec<u8>>), Error> {
    let (record, sealed) = {
        let conn = lock(state)?;
        let record = core_lock::record(&conn, potli_id)?.ok_or(Error::Locked)?;
        (record, core_lock::sealed(&conn, potli_id, images)?)
    };
    let plain = through(app, "lockOpen", potli_id, &record.lock_id, &sealed).await?;
    Ok((sealed, plain))
}

fn with_data(sealed: &[Part], plain: Vec<Vec<u8>>) -> Vec<Part> {
    sealed
        .iter()
        .zip(plain)
        .map(|(s, data)| Part {
            tag: s.tag,
            row: s.row,
            data,
        })
        .collect()
}

pub async fn list_links(
    app: &AppHandle,
    state: &AppState,
    potli_id: i64,
) -> Result<Vec<Link>, Error> {
    let locked = core_lock::is_locked(&*lock(state)?, potli_id)?;
    if !locked {
        return links::list(&*lock(state)?, potli_id);
    }
    let (sealed, plain) = open_parts(app, state, potli_id, false).await?;
    core_lock::open_links(&*lock(state)?, potli_id, &with_data(&sealed, plain))
}

pub async fn list_groups(
    app: &AppHandle,
    state: &AppState,
    potli_id: i64,
) -> Result<Vec<Group>, Error> {
    let locked = core_lock::is_locked(&*lock(state)?, potli_id)?;
    if !locked {
        return groups::list(&*lock(state)?, potli_id);
    }
    let (sealed, plain) = open_parts(app, state, potli_id, false).await?;
    core_lock::open_groups(&*lock(state)?, potli_id, &with_data(&sealed, plain))
}

/// A picture's bytes, decrypted first if its potli is locked (and open).
pub async fn image(app: &AppHandle, state: &AppState, link_id: i64) -> Result<Vec<u8>, Error> {
    Ok(picture(app, state, link_id).await?.1)
}

/// A picture's type and bytes, decrypted first if its potli is locked (and open).
pub async fn picture(
    app: &AppHandle,
    state: &AppState,
    link_id: i64,
) -> Result<(String, Vec<u8>), Error> {
    let (sealed, record) = {
        let conn = lock(state)?;
        match core_lock::sealed_image(&conn, link_id)? {
            Some((potli_id, part)) => {
                let record = core_lock::record(&conn, potli_id)?.ok_or(Error::Locked)?;
                (Some((potli_id, part)), Some(record))
            }
            None => {
                return potli_core::preview::store::image(&conn, link_id)?.ok_or(Error::NotFound);
            }
        }
    };
    let (Some((potli_id, part)), Some(record)) = (sealed, record) else {
        return Err(Error::NotFound);
    };
    let plain = through(
        app,
        "lockOpen",
        potli_id,
        &record.lock_id,
        std::slice::from_ref(&part),
    )
    .await?;
    let data = plain.into_iter().next().ok_or(Error::NotFound)?;
    core_lock::open_image(&data)
}

/// One item, opened if its potli is locked: a locked row keeps no kind or title.
pub async fn item(app: &AppHandle, state: &AppState, link_id: i64) -> Result<Link, Error> {
    let (item, locked) = {
        let conn = lock(state)?;
        let item = links::get(&conn, link_id)?;
        let locked = core_lock::is_locked(&conn, item.potli_id)?;
        (item, locked)
    };
    if !locked {
        return Ok(item);
    }
    list_links(app, state, item.potli_id)
        .await?
        .into_iter()
        .find(|l| l.id == link_id)
        .ok_or(Error::NotFound)
}

#[tauri::command]
pub async fn potli_lock_state(
    app: AppHandle,
    state: State<'_, AppState>,
    potli_id: i64,
) -> Result<LockState, Error> {
    let Some(record) = core_lock::record(&*lock(&state)?, potli_id)? else {
        return Ok(LockState {
            locked: false,
            open: true,
            fingerprint: false,
        });
    };
    let r: Opened = native::call(&app, "lockIsOpen", json!({ "potliId": potli_id })).await?;
    Ok(LockState {
        locked: true,
        open: r.open,
        fingerprint: r.fingerprint && record.bio_wrapped.is_some(),
    })
}

/// Encrypts the whole potli: a new key, wrapped by the passphrase and the
/// fingerprint, then every piece sealed and swapped in at once. The potli
/// stays open afterwards, so the user sees it right away.
#[tauri::command]
pub async fn lock_potli(
    app: AppHandle,
    state: State<'_, AppState>,
    potli_id: i64,
    passphrase: String,
) -> Result<Potli, Error> {
    core_lock::check_passphrase(&passphrase)?;
    let plain = {
        let conn = lock(&state)?;
        core_lock::check_lockable(&conn, potli_id)?;
        core_lock::gather(&conn, potli_id)?
    };
    let created: Created = native::call(
        &app,
        "lockCreate",
        json!({ "potliId": potli_id, "passphrase": passphrase, "rounds": core_lock::ROUNDS }),
    )
    .await?;
    drop(passphrase);
    if !created.ok {
        return Err(Error::Invalid(
            "Locking was cancelled. Nothing changed.".into(),
        ));
    }
    let decode = |s: Option<String>| -> Result<Vec<u8>, Error> {
        base64::decode(&s.ok_or_else(|| Error::Internal("the lock sent no key".into()))?)
    };
    let record = LockRecord {
        lock_id: decode(created.lock_id)?,
        salt: decode(created.salt)?,
        rounds: core_lock::ROUNDS,
        pass_wrapped: decode(created.pass_wrapped)?,
        bio_wrapped: created
            .bio_wrapped
            .as_deref()
            .map(base64::decode)
            .transpose()?,
    };

    let result = async {
        let sealed = through(&app, "lockSeal", potli_id, &record.lock_id, &plain).await?;
        let mut conn = lock(&state)?;
        core_lock::apply_lock(&mut conn, potli_id, &record, &plain, &sealed)?;
        core_lock::compact(&conn)?;
        potlis::get(&conn, potli_id)
    }
    .await;
    if result.is_err() {
        // Nothing was written: the new key and its Keystore entry go too.
        native::call::<serde_json::Value>(&app, "lockForget", json!({ "potliId": potli_id }))
            .await?;
    }
    result
}

/// Opens a locked potli with the fingerprint. `result` is "open",
/// "passphrase" (the user asked for it, or the fingerprint key is gone) or
/// "cancelled".
#[tauri::command]
pub async fn unlock_potli(
    app: AppHandle,
    state: State<'_, AppState>,
    potli_id: i64,
) -> Result<String, Error> {
    let record = record_of(&state, potli_id)?;
    let Some(bio) = &record.bio_wrapped else {
        return Ok("passphrase".into());
    };
    let r: Unlocked = native::call(
        &app,
        "lockUnlock",
        json!({
            "potliId": potli_id,
            "lockId": base64::encode(&record.lock_id),
            "bioWrapped": base64::encode(bio),
        }),
    )
    .await?;
    match r.result.as_str() {
        "open" | "passphrase" | "cancelled" => Ok(r.result),
        // A fingerprint was added or removed: Android voided the key. The
        // passphrase opens the potli and makes a new one.
        "invalidated" => {
            core_lock::set_bio(&*lock(&state)?, potli_id, None)?;
            Ok("passphrase".into())
        }
        other => Err(Error::Internal(format!("unexpected unlock result {other}"))),
    }
}

/// Opens a locked potli with the passphrase. If the fingerprint key is gone,
/// offers to make a new one right after.
#[tauri::command]
pub async fn unlock_potli_passphrase(
    app: AppHandle,
    state: State<'_, AppState>,
    potli_id: i64,
    passphrase: String,
) -> Result<(), Error> {
    let record = record_of(&state, potli_id)?;
    let lock_id = base64::encode(&record.lock_id);
    native::call::<serde_json::Value>(
        &app,
        "lockUnlockPass",
        json!({
            "potliId": potli_id,
            "lockId": lock_id,
            "passphrase": passphrase,
            "salt": base64::encode(&record.salt),
            "rounds": record.rounds,
            "passWrapped": base64::encode(&record.pass_wrapped),
        }),
    )
    .await?;
    drop(passphrase);
    if record.bio_wrapped.is_none() {
        let r: Rewrapped = native::call(
            &app,
            "lockRewrap",
            json!({ "potliId": potli_id, "lockId": lock_id }),
        )
        .await?;
        if let (true, Some(bio)) = (r.ok, r.bio_wrapped) {
            core_lock::set_bio(&*lock(&state)?, potli_id, Some(&base64::decode(&bio)?))?;
        }
    }
    Ok(())
}

/// Closes one open potli, or all of them with no id. Its key is wiped.
#[tauri::command]
pub async fn relock_potli(app: AppHandle, potli_id: Option<i64>) -> Result<(), Error> {
    native::call::<serde_json::Value>(&app, "lockClose", json!({ "potliId": potli_id })).await?;
    Ok(())
}

/// A touch inside an open potli: it stays open another minute.
#[tauri::command]
pub async fn touch_lock(app: AppHandle) -> Result<(), Error> {
    native::call::<serde_json::Value>(&app, "lockTouch", json!({})).await?;
    Ok(())
}

/// Turns the lock off: everything is decrypted back in place, at once, and
/// the key is destroyed. The potli must be open.
#[tauri::command]
pub async fn remove_potli_lock(
    app: AppHandle,
    state: State<'_, AppState>,
    potli_id: i64,
) -> Result<Potli, Error> {
    let (sealed, plain) = open_parts(&app, &state, potli_id, true).await?;
    let potli = {
        let mut conn = lock(&state)?;
        core_lock::remove_lock(&mut conn, potli_id, &sealed, &plain)?;
        core_lock::compact(&conn)?;
        potlis::get(&conn, potli_id)?
    };
    native::call::<serde_json::Value>(&app, "lockForget", json!({ "potliId": potli_id })).await?;
    Ok(potli)
}

/// After a locked potli is deleted, its Keystore key has nothing to open.
pub async fn forget(app: &AppHandle, potli_id: i64) -> Result<(), Error> {
    native::call::<serde_json::Value>(app, "lockForget", json!({ "potliId": potli_id })).await?;
    Ok(())
}
