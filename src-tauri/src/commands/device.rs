//! Android features: share in and out, clipboard, pictures, backup files.

use potli_core::backup::{self, MAX_BACKUP_BYTES, RestoreSummary};
use potli_core::models::Kind;
use potli_core::preview::image::MAX_IMAGE_BYTES;
use potli_core::{Error, share};
use serde_json::json;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

use super::{lock, locks};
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
#[tauri::command]
pub async fn share_photo(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), Error> {
    let (path, mime, caption) = photo_file(&app, &state, id, "photo").await?;
    native::call::<serde_json::Value>(
        &app,
        "shareImage",
        json!({ "path": path, "mime": mime, "text": caption }),
    )
    .await?;
    Ok(())
}

/// Puts a photo item's picture on the clipboard, for pasting into another app.
#[tauri::command]
pub async fn copy_photo(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), Error> {
    let (path, mime, _caption) = photo_file(&app, &state, id, "clip").await?;
    native::call::<serde_json::Value>(&app, "copyImage", json!({ "path": path, "mime": mime }))
        .await?;
    Ok(())
}

/// Writes a photo's picture to `cache/share/<name>.<ext>`, the one folder
/// FileProvider hands out. Share and copy use different names so a share does
/// not pull the picture out from under a pending paste. Each write first clears
/// the older copies under that name, so at most one of each is left on disk:
/// for a locked potli that copy is plain, which is what sharing it means.
async fn photo_file(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    name: &str,
) -> Result<(PathBuf, String, Option<String>), Error> {
    let item = locks::item(app, state, id).await?;
    if item.kind != Kind::Photo {
        return Err(Error::Invalid(
            "Only photos can be shared as a picture".into(),
        ));
    }
    let (mime, bytes) = locks::picture(app, state, id).await?;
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
    let prepare = |e: std::io::Error| Error::Internal(format!("could not prepare the photo: {e}"));
    std::fs::create_dir_all(&dir).map_err(prepare)?;
    for old in ["png", "webp", "gif", "jpg"] {
        let old = dir.join(format!("{name}.{old}"));
        if old.exists() {
            std::fs::remove_file(&old).map_err(prepare)?;
        }
    }
    let path = dir.join(format!("{name}.{ext}"));
    std::fs::write(&path, &bytes).map_err(prepare)?;
    Ok((path, mime, item.title))
}
