//! The photo vault. Kotlin holds the keys and the encrypted files; SQLite
//! holds only facts about each photo. Every call asks Kotlin first, so a
//! locked vault answers nothing.

use potli_core::Error;
use potli_core::vault::{self, VaultItem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::ipc::Response;
use tauri::{AppHandle, State};

use super::lock;
use crate::AppState;
use crate::native;

const LOCKED: &str = "The vault is locked";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultState {
    pub set_up: bool,
    pub unlocked: bool,
    pub wait_seconds: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockResult {
    pub ok: bool,
    pub wait_seconds: u64,
    pub tries_left: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub added: usize,
    pub failed: u32,
    /// Originals removed from the phone, and those still there.
    pub deleted: u32,
    pub kept: u32,
}

#[derive(Deserialize)]
struct ImportReply {
    items: Vec<VaultItem>,
    failed: u32,
}

#[derive(Deserialize)]
struct DeleteReply {
    deleted: u32,
    kept: u32,
}

#[derive(Deserialize)]
struct DataReply {
    data: String,
}

fn check_pin(pin: &str) -> Result<(), Error> {
    if (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(Error::Invalid("The PIN must be 4 to 8 digits".into()))
    }
}

async fn require_unlocked(app: &AppHandle) -> Result<(), Error> {
    let s: VaultState = native::call(app, "vaultState", json!({})).await?;
    if s.unlocked {
        Ok(())
    } else {
        Err(Error::Invalid(LOCKED.into()))
    }
}

#[tauri::command]
pub async fn vault_state(app: AppHandle) -> Result<VaultState, Error> {
    native::call(&app, "vaultState", json!({})).await
}

#[tauri::command]
pub async fn vault_set_up(app: AppHandle, pin: String) -> Result<(), Error> {
    check_pin(&pin)?;
    native::call::<Value>(&app, "vaultSetUp", json!({ "pin": pin })).await?;
    Ok(())
}

#[tauri::command]
pub async fn vault_unlock(app: AppHandle, pin: String) -> Result<UnlockResult, Error> {
    check_pin(&pin)?;
    native::call(&app, "vaultUnlock", json!({ "pin": pin })).await
}

#[tauri::command]
pub async fn vault_lock(app: AppHandle) -> Result<(), Error> {
    native::call::<Value>(&app, "vaultLock", json!({})).await?;
    Ok(())
}

/// Screenshots off while the vault screen is open.
#[tauri::command]
pub async fn vault_secure(app: AppHandle, on: bool) -> Result<(), Error> {
    native::call::<Value>(&app, "vaultSecure", json!({ "on": on })).await?;
    Ok(())
}

#[tauri::command]
pub async fn vault_list(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<VaultItem>, Error> {
    require_unlocked(&app).await?;
    vault::list(&*lock(&state)?)
}

/// Pick, encrypt, record, then delete the originals, in that order: an
/// original goes only after its encrypted copy and its record are saved.
#[tauri::command]
pub async fn vault_import(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ImportSummary, Error> {
    let reply: ImportReply = native::call(&app, "vaultImport", json!({})).await?;
    if reply.items.is_empty() {
        return Ok(ImportSummary {
            added: 0,
            failed: reply.failed,
            deleted: 0,
            kept: 0,
        });
    }
    let saved = vault::add(&mut *lock(&state)?, &reply.items);
    if let Err(e) = saved {
        let ids: Vec<&str> = reply.items.iter().map(|i| i.id.as_str()).collect();
        // Best effort: the import already failed, and the user hears that.
        let _ = native::call::<Value>(&app, "vaultRemove", json!({ "ids": ids })).await;
        return Err(e);
    }
    let del: DeleteReply = native::call(&app, "vaultDeleteOriginals", json!({})).await?;
    Ok(ImportSummary {
        added: reply.items.len(),
        failed: reply.failed,
        deleted: del.deleted,
        kept: del.kept,
    })
}

/// `kind`: thumb (small JPEG) or view (full photo the WebView can draw).
#[tauri::command]
pub async fn vault_photo(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    kind: String,
) -> Result<Response, Error> {
    if !matches!(kind.as_str(), "thumb" | "view") {
        return Err(Error::Invalid("Unknown kind".into()));
    }
    let item = vault::get(&*lock(&state)?, &id)?;
    let r: DataReply = native::call(
        &app,
        "vaultRead",
        json!({ "id": item.id, "kind": kind, "mime": item.mime }),
    )
    .await?;
    Ok(Response::new(native::base64_decode(&r.data)?))
}

/// Saves a plain copy to Pictures/Potli; the vault keeps its own.
#[tauri::command]
pub async fn vault_export(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), Error> {
    let item = vault::get(&*lock(&state)?, &id)?;
    native::call::<Value>(
        &app,
        "vaultExport",
        json!({ "id": item.id, "mime": item.mime }),
    )
    .await?;
    Ok(())
}

/// Records first, files second: a leftover encrypted file is harmless, a
/// record without its file is a broken tile.
#[tauri::command]
pub async fn vault_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), Error> {
    require_unlocked(&app).await?;
    vault::delete(&mut *lock(&state)?, &ids)?;
    native::call::<Value>(&app, "vaultRemove", json!({ "ids": ids })).await?;
    Ok(())
}

/// Forgotten PIN: deletes every vault photo and the key. No way back.
#[tauri::command]
pub async fn vault_erase(app: AppHandle, state: State<'_, AppState>) -> Result<(), Error> {
    native::call::<Value>(&app, "vaultErase", json!({})).await?;
    vault::clear(&*lock(&state)?)
}
