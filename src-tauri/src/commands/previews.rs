use potli_core::models::{Kind, Link, NewLink};
use potli_core::preview::fetch;
use potli_core::preview::parse::MAX_IMAGES;
use potli_core::preview::store::{self, PreviewStats};
use potli_core::{Error, links};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Response;

use super::lock;
use crate::AppState;
use crate::staged::Staged;

/// Raw bytes, not JSON: a picture as a JSON number array would be ~4x larger.
/// A locked potli's pictures are decrypted on the way out, while it is open.
#[tauri::command]
pub async fn get_link_image(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<Response, Error> {
    Ok(Response::new(super::locks::image(&app, &state, id).await?))
}

#[tauri::command]
pub fn preview_stats(state: State<'_, AppState>) -> Result<PreviewStats, Error> {
    store::stats(&*lock(&state)?)
}

#[tauri::command]
pub fn missing_previews(state: State<'_, AppState>) -> Result<Vec<i64>, Error> {
    store::missing(&*lock(&state)?)
}

#[tauri::command]
pub fn clear_link_images(state: State<'_, AppState>) -> Result<(), Error> {
    store::clear(&*lock(&state)?)
}

/// Async so the network wait runs off the main thread. The database lock is
/// held only to read the URL and to save the result, never during the fetch.
/// `currency` is the user's, e.g. "INR": a price in another currency is skipped.
#[tauri::command]
pub async fn fetch_preview(
    state: State<'_, AppState>,
    id: i64,
    currency: String,
) -> Result<Link, Error> {
    let link = links::get(&*lock(&state)?, id)?;
    if link.kind != Kind::Link {
        return Err(Error::Invalid("Only links have previews".into()));
    }
    let url = link.url;
    let found = tauri::async_runtime::spawn_blocking(move || fetch::fetch(&url, 1))
        .await
        .map_err(|e| Error::Internal(format!("preview task failed: {e}")))??;
    store::save(&mut *lock(&state)?, id, &found, &currency)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagePreview {
    pub title: Option<String>,
    /// Only when the page's currency is the user's.
    pub price: Option<String>,
    /// Staged picture ids, best first.
    pub pictures: Vec<u32>,
}

/// Reads a page before its link is saved, so the form can show what it found.
#[tauri::command]
pub async fn preview_page(
    staged: State<'_, Staged>,
    url: String,
    currency: String,
) -> Result<PagePreview, Error> {
    let found = tauri::async_runtime::spawn_blocking(move || fetch::fetch(&url, MAX_IMAGES))
        .await
        .map_err(|e| Error::Internal(format!("preview task failed: {e}")))??;
    let price = match (&found.currency, found.price) {
        (Some(c), Some(p)) if c.eq_ignore_ascii_case(&currency) => Some(p),
        _ => None,
    };
    let mut pictures = Vec::new();
    for bytes in found.images {
        pictures.push(staged.put(bytes)?);
    }
    Ok(PagePreview {
        title: found.title,
        price,
        pictures,
    })
}

#[tauri::command]
pub fn staged_picture(staged: State<'_, Staged>, id: u32) -> Result<Response, Error> {
    Ok(Response::new(staged.get(id)?))
}

/// Saves a new photo item with its staged picture, in one transaction.
#[tauri::command]
pub fn add_photo(
    state: State<'_, AppState>,
    staged: State<'_, Staged>,
    input: NewLink,
    picture: u32,
) -> Result<Link, Error> {
    let bytes = staged.get(picture)?;
    store::add_photo(&mut *lock(&state)?, &input, &bytes)
}

/// Gives a link a staged picture, or removes its picture with `picture: null`.
#[tauri::command]
pub fn set_link_picture(
    state: State<'_, AppState>,
    staged: State<'_, Staged>,
    link_id: i64,
    picture: Option<u32>,
) -> Result<Link, Error> {
    let bytes = picture.map(|id| staged.get(id)).transpose()?;
    store::set_image(&*lock(&state)?, link_id, bytes.as_deref())
}
