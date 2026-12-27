use potli_core::models::{NewPotli, Potli, Totals};
use potli_core::{Error, potlis};
use tauri::State;

use super::lock;
use crate::AppState;

#[tauri::command]
pub fn list_potlis(state: State<'_, AppState>) -> Result<Vec<Potli>, Error> {
    potlis::list(&*lock(&state)?)
}

/// Total, Bought and Left for one gallery tab; no `group_id` is All.
#[tauri::command]
pub fn potli_totals(
    state: State<'_, AppState>,
    potli_id: i64,
    group_id: Option<i64>,
) -> Result<Totals, Error> {
    potlis::totals(&*lock(&state)?, potli_id, group_id)
}

#[tauri::command]
pub fn get_potli(state: State<'_, AppState>, id: i64) -> Result<Potli, Error> {
    potlis::get(&*lock(&state)?, id)
}

#[tauri::command]
pub fn create_potli(state: State<'_, AppState>, input: NewPotli) -> Result<Potli, Error> {
    potlis::create(&*lock(&state)?, &input)
}

#[tauri::command]
pub fn rename_potli(state: State<'_, AppState>, id: i64, name: String) -> Result<Potli, Error> {
    potlis::rename(&*lock(&state)?, id, &name)
}

#[tauri::command]
pub async fn delete_potli(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), Error> {
    let was_locked = {
        let conn = lock(&state)?;
        let locked = potli_core::lock::is_locked(&conn, id)?;
        potlis::delete(&conn, id)?;
        locked
    };
    if was_locked {
        super::locks::forget(&app, id).await?;
    }
    Ok(())
}

#[tauri::command]
pub fn delete_all_data(state: State<'_, AppState>) -> Result<(), Error> {
    potlis::delete_all(&mut *lock(&state)?)
}

#[tauri::command]
pub fn set_potli_show_totals(
    state: State<'_, AppState>,
    id: i64,
    show: bool,
) -> Result<Potli, Error> {
    potlis::set_show_totals(&*lock(&state)?, id, show)
}
