mod commands;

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
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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
            commands::previews::get_link_image,
            commands::previews::preview_stats,
            commands::previews::missing_previews,
            commands::previews::clear_link_images,
        ])
        .run(tauri::generate_context!());

    // The mobile entry point cannot return a Result, so report and exit non-zero.
    if let Err(e) = result {
        eprintln!("potli failed to start: {e}");
        std::process::exit(1);
    }
}
