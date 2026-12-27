//! Android features: share in and out, clipboard, pictures, backup files.

use potli_core::backup::{self, MAX_BACKUP_BYTES, RestoreSummary};
use potli_core::models::Kind;
use potli_core::preview::image::MAX_IMAGE_BYTES;
use potli_core::preview::store;
use potli_core::{Error, links, share};
use serde_json::json;
use tauri::{AppHandle, Manager, State};

use super::lock;
use crate::AppState;
use crate::native::{self, PathReply, SavedReply, TextReply};
use crate::staged::Staged;

/// Text shared into Potli from another app, handed out once.
#[tauri::command]
pub async fn take_shared_text(app: AppHandle) -> Result<Option<String>, Error> {
    let r: TextReply = native::call(&app, "takeShared", json!({})).await?;
    Ok(r.text)
}

#[tauri::command]
pub async fn read_clipboard(app: AppHandle) -> Result<Option<String>, Error> {
    let r: TextReply = native::call(&app, "readClipboard", json!({})).await?;
    Ok(r.text)
}

#[tauri::command]
pub async fn copy_text(app: AppHandle, text: String) -> Result<(), Error> {
    native::call::<serde_json::Value>(&app, "writeClipboard", json!({ "text": text })).await?;
    Ok(())
}

#[tauri::command]
pub async fn share_text(app: AppHandle, text: String) -> Result<(), Error> {
    native::call::<serde_json::Value>(&app, "shareText", json!({ "text": text })).await?;
    Ok(())
}

/// The potli in the share format. `currency` is the symbol, e.g. "₹".
#[tauri::command]
pub fn potli_text(
    state: State<'_, AppState>,
    potli_id: i64,
    currency: String,
) -> Result<String, Error> {
    share::potli_text(&*lock(&state)?, potli_id, &currency)
}

/// `source`: gallery, camera or clipboard. Returns a staged picture id, or
/// null if the user backed out.
#[tauri::command]
pub async fn pick_picture(
    app: AppHandle,
    staged: State<'_, Staged>,
    source: String,
) -> Result<Option<u32>, Error> {
    if !matches!(source.as_str(), "gallery" | "camera" | "clipboard") {
        return Err(Error::Invalid("Unknown picture source".into()));
    }
    let r: PathReply = native::call(&app, "pickImage", json!({ "source": source })).await?;
    let Some(path) = r.path else { return Ok(None) };
    let bytes = native::take_file(&path, MAX_IMAGE_BYTES)?;
    staged.put(bytes).map(Some)
}

/// Asks where to save, then writes the backup there. False if cancelled.
/// `name` is only the suggested file name; the user can change it.
#[tauri::command]
pub async fn export_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<bool, Error> {
    let text = backup::export(&*lock(&state)?)?;
    let name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(64)
        .collect();
    let r: SavedReply =
        native::call(&app, "saveDocument", json!({ "name": name, "text": text })).await?;
    Ok(r.saved)
}

/// Asks for a backup file and replaces everything with it. Null if cancelled.
#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<RestoreSummary>, Error> {
    let r: PathReply = native::call(&app, "openDocument", json!({})).await?;
    let Some(path) = r.path else { return Ok(None) };
    let bytes = native::take_file(&path, MAX_BACKUP_BYTES)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| Error::Invalid("That is not a Potli backup".into()))?;
    backup::restore(&mut *lock(&state)?, &text).map(Some)
}

/// Hands a photo item's picture to Android's share sheet, with its caption.
/// The copy goes to `cache/share/`, the one folder FileProvider exposes for
/// sharing; it is replaced on the next share.
#[tauri::command]
pub async fn share_photo(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), Error> {
    let (caption, mime, bytes) = {
        let conn = lock(&state)?;
        let item = links::get(&conn, id)?;
        if item.kind != Kind::Photo {
            return Err(Error::Invalid(
                "Only photos can be shared as a picture".into(),
            ));
        }
        let (mime, bytes) = store::image(&conn, id)?.ok_or(Error::NotFound)?;
        (item.title, mime, bytes)
    };
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    };
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| Error::Internal(format!("no cache folder: {e}")))?
        .join("share");
    let path = dir.join(format!("photo.{ext}"));
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, &bytes))
        .map_err(|e| Error::Internal(format!("could not prepare the photo: {e}")))?;
    native::call::<serde_json::Value>(
        &app,
        "shareImage",
        json!({ "path": path, "mime": mime, "text": caption }),
    )
    .await?;
    Ok(())
}
