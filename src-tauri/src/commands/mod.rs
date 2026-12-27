//! Thin wrappers: lock the connection, call potli-core, return its result.
//! No logic lives here so the core stays testable without Tauri.

pub mod device;
pub mod groups;
pub mod links;
pub mod locks;
pub mod potlis;
pub mod previews;

use std::sync::MutexGuard;

use potli_core::Error;
use potli_core::db::Connection;

use crate::AppState;

pub(crate) fn lock(state: &AppState) -> Result<MutexGuard<'_, Connection>, Error> {
    state
        .db
        .lock()
        .map_err(|_| Error::Internal("database lock poisoned".into()))
}
