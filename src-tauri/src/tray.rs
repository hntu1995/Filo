use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

use crate::commands::AppState;

pub const TRAY_ID: &str = "filo-tray";

pub fn cleanup_tray(app: &AppHandle) {
    if let Some(tray) = app.remove_tray_by_id(TRAY_ID) {
        let _ = tray.set_visible(false);
        drop(tray);
    }
}

pub fn setup_tray(app: &AppHandle) -> Result<(), String> {
    cleanup_tray(app);

    let open_item = MenuItem::with_id(app, "open", "Open Filo", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let toggle_pause_item =
        MenuItem::with_id(app, "toggle_pause", "Pause / Resume Watching", true, None::<&str>)
            .map_err(|e| e.to_string())?;
    let run_now_item = MenuItem::with_id(app, "run_now", "Run All Rules Now", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Filo", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let menu = Menu::with_items(app, &[&open_item, &toggle_pause_item, &run_now_item, &quit_item])
        .map_err(|e| e.to_string())?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Filo — Visual File Organizer")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "toggle_pause" => {
                if let Some(state) = app.try_state::<AppState>() {
                    let mut paused_now = false;
                    if let Ok(mut cfg) = state.config.lock() {
                        cfg.settings.paused = !cfg.settings.paused;
                        paused_now = cfg.settings.paused;
                        let _ = state.storage.save_config(&cfg);
                    }
                    state.watcher.reload();
                    state.emit_status(app, paused_now);
                }
            }
            "run_now" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.watcher.run_all_now();
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.watcher.shutdown();
                }
                cleanup_tray(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn handle_window_event(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        let app = window.app_handle();
        if let Some(state) = app.try_state::<AppState>() {
            let close_to_tray = state
                .config
                .lock()
                .map(|c| c.settings.close_to_tray)
                .unwrap_or(true);
            if close_to_tray {
                api.prevent_close();
                let _ = window.hide();
            } else {
                state.watcher.shutdown();
                cleanup_tray(app);
            }
        }
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}
