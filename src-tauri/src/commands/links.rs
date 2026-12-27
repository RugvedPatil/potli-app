use potli_core::models::{Link, LinkUpdate, NewLink};
use potli_core::{Error, links};
use tauri::State;

use super::lock;
use crate::AppState;

/// A locked potli's items come decrypted while it is open, else Locked.
#[tauri::command]
pub async fn list_links(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    potli_id: i64,
) -> Result<Vec<Link>, Error> {
    super::locks::list_links(&app, &state, potli_id).await
}

#[tauri::command]
pub fn add_link(state: State<'_, AppState>, input: NewLink) -> Result<Link, Error> {
    links::add(&*lock(&state)?, &input)
}

#[tauri::command]
pub fn set_link_done(state: State<'_, AppState>, id: i64, done: bool) -> Result<Link, Error> {
    links::set_done(&*lock(&state)?, id, done)
}

#[tauri::command]
pub fn delete_link(state: State<'_, AppState>, id: i64) -> Result<(), Error> {
    links::delete(&*lock(&state)?, id)
}

#[tauri::command]
pub fn update_link(state: State<'_, AppState>, id: i64, input: LinkUpdate) -> Result<Link, Error> {
    links::update(&*lock(&state)?, id, &input)
}

#[tauri::command]
pub fn search_links(state: State<'_, AppState>, query: String) -> Result<Vec<Link>, Error> {
    links::search(&*lock(&state)?, &query)
}
