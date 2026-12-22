use potli_core::models::{NewPotli, Potli};
use potli_core::{Error, potlis};
use tauri::State;

use super::lock;
use crate::AppState;

#[tauri::command]
pub fn list_potlis(state: State<'_, AppState>) -> Result<Vec<Potli>, Error> {
    potlis::list(&*lock(&state)?)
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
pub fn delete_potli(state: State<'_, AppState>, id: i64) -> Result<(), Error> {
    potlis::delete(&*lock(&state)?, id)
}

#[tauri::command]
pub fn delete_all_data(state: State<'_, AppState>) -> Result<(), Error> {
    potlis::delete_all(&mut *lock(&state)?)
}
