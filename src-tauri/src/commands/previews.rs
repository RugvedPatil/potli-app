use potli_core::Error;
use potli_core::preview::store::{self, PreviewStats};
use tauri::State;
use tauri::ipc::Response;

use super::lock;
use crate::AppState;

/// Raw bytes, not JSON: a picture as a JSON number array would be ~4x larger.
#[tauri::command]
pub fn get_link_image(state: State<'_, AppState>, id: i64) -> Result<Response, Error> {
    match store::image(&*lock(&state)?, id)? {
        Some((_mime, bytes)) => Ok(Response::new(bytes)),
        None => Err(Error::NotFound),
    }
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
