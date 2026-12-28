mod commands;
mod native;
mod staged;

use std::sync::Mutex;

use potli_core::db::{self, Connection};
use tauri::Manager;

/// One connection behind a mutex: the app is single-user and writes are tiny,
/// so a pool would add weight without benefit.
pub struct AppState {
    pub db: Mutex<Connection>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(native::plugin());
    let result = builder
        .manage(staged::Staged::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("potli.db"))?;
            app.manage(AppState {
                db: Mutex::new(conn),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::potlis::list_potlis,
            commands::potlis::get_potli,
            commands::potlis::potli_totals,
            commands::locks::potli_lock_state,
            commands::locks::lock_potli,
            commands::locks::unlock_potli,
            commands::locks::unlock_potli_passphrase,
            commands::locks::relock_potli,
            commands::locks::touch_lock,
            commands::locks::remove_potli_lock,
            commands::potlis::set_potli_show_totals,
            commands::groups::reorder_groups,
            commands::potlis::create_potli,
            commands::potlis::rename_potli,
            commands::potlis::delete_potli,
            commands::potlis::delete_all_data,
            commands::links::list_links,
            commands::links::add_link,
            commands::links::set_link_done,
            commands::links::delete_link,
            commands::links::update_link,
            commands::links::search_links,
            commands::previews::fetch_preview,
            commands::previews::get_link_image,
            commands::previews::preview_stats,
            commands::previews::missing_previews,
            commands::previews::clear_link_images,
            commands::previews::preview_page,
            commands::previews::staged_picture,
            commands::previews::set_link_picture,
            commands::previews::add_photo,
            commands::groups::list_groups,
            commands::groups::create_group,
            commands::groups::rename_group,
            commands::groups::set_group_collapsed,
            commands::groups::delete_group,
            commands::groups::move_links,
            commands::groups::arrange_potli,
            commands::groups::reorder_potlis,
            commands::device::take_shared_text,
            commands::device::read_clipboard,
            commands::device::copy_text,
            commands::device::share_text,
            commands::device::potli_text,
            commands::device::pick_picture,
            commands::device::export_backup,
            commands::device::restore_backup,
            commands::device::share_photo,
            commands::device::copy_photo,
        ])
        .run(tauri::generate_context!());

    // The mobile entry point cannot return a Result, so report and exit non-zero.
    if let Err(e) = result {
        eprintln!("potli failed to start: {e}");
        std::process::exit(1);
    }
}
