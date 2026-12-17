mod ai_generator;
mod autostart;
mod commands;
mod dir_scanner;
mod engine;
mod models;
mod nl_parser;
mod sample_analyzer;
mod storage;
#[cfg(test)]
mod stress_tests;
mod templates;
mod tray;
mod watcher;

use std::sync::{Arc, Mutex};

use tauri::Manager;

use crate::commands::AppState;
use crate::storage::Storage;
use crate::watcher::{spawn_watcher, RuntimeStats};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let storage = Arc::new(Storage::open_default().expect("Failed to initialize Filo storage"));
    crate::engine::text_extract::set_text_cache(Arc::clone(&storage));
    let initial_config = storage.load_config().unwrap_or_default();
    let config = Arc::new(Mutex::new(initial_config));
    let stats = Arc::new(Mutex::new(RuntimeStats::default()));

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let watcher = spawn_watcher(
                handle.clone(),
                Arc::clone(&config),
                Arc::clone(&storage),
                Arc::clone(&stats),
            );
            app.manage(AppState {
                config: Arc::clone(&config),
                storage: Arc::clone(&storage),
                watcher,
                stats: Arc::clone(&stats),
            });
            tray::setup_tray(&handle)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            tray::handle_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::update_settings,
            commands::set_paused,
            commands::get_engine_status,
            commands::get_templates,
            commands::get_default_folders,
            commands::export_rules_json,
            commands::import_rules_json,
            commands::preview_folder,
            commands::test_rule_on_file,
            commands::list_folder_sample_files,
            commands::run_folder_now,
            commands::run_all_now,
            commands::get_activity,
            commands::undo_activity,
            commands::clear_activity,
            commands::reveal_in_explorer,
            commands::generate_rules_from_text,
            commands::analyze_sample_files,
            commands::list_ai_models,
            commands::scan_directory_recommendations,
            commands::recommend_rules_with_ai,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Filo");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            tray::cleanup_tray(app_handle);
        }
    });
}
