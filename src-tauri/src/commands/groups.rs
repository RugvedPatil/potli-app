use potli_core::models::{Group, Section};
use potli_core::{Error, groups, potlis};
use tauri::State;

use super::lock;
use crate::AppState;

#[tauri::command]
pub fn list_groups(state: State<'_, AppState>, potli_id: i64) -> Result<Vec<Group>, Error> {
    groups::list(&*lock(&state)?, potli_id)
}

#[tauri::command]
pub fn create_group(
    state: State<'_, AppState>,
    potli_id: i64,
    name: String,
    link_ids: Vec<i64>,
) -> Result<Group, Error> {
    groups::create(&mut *lock(&state)?, potli_id, &name, &link_ids)
}

#[tauri::command]
pub fn rename_group(state: State<'_, AppState>, id: i64, name: String) -> Result<Group, Error> {
    groups::rename(&*lock(&state)?, id, &name)
}

#[tauri::command]
pub fn set_group_collapsed(
    state: State<'_, AppState>,
    id: i64,
    collapsed: bool,
) -> Result<Group, Error> {
    groups::set_collapsed(&*lock(&state)?, id, collapsed)
}

#[tauri::command]
pub fn delete_group(state: State<'_, AppState>, id: i64) -> Result<(), Error> {
    groups::delete(&*lock(&state)?, id)
}

#[tauri::command]
pub fn move_links(
    state: State<'_, AppState>,
    potli_id: i64,
    group_id: Option<i64>,
    link_ids: Vec<i64>,
) -> Result<(), Error> {
    groups::move_links(&mut *lock(&state)?, potli_id, group_id, &link_ids)
}

#[tauri::command]
pub fn arrange_potli(
    state: State<'_, AppState>,
    potli_id: i64,
    sections: Vec<Section>,
) -> Result<(), Error> {
    groups::arrange(&mut *lock(&state)?, potli_id, &sections)
}

#[tauri::command]
pub fn reorder_potlis(state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), Error> {
    potlis::reorder(&mut *lock(&state)?, &ids)
}
