mod commands;
mod engine;
mod state;

use pulsar_core::{load_settings, AppPaths};
use state::AppState;

fn window_bg(theme: &str) -> tauri::window::Color {
    match theme {
        "graphite" => tauri::window::Color(11, 13, 16, 255),
        "taiga" => tauri::window::Color(8, 16, 13, 255),
        "paper" => tauri::window::Color(244, 239, 228, 255),
        _ => tauri::window::Color(8, 9, 11, 255),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::resolve();
    let _ = paths.ensure();

    // Everything the app writes at runtime stays inside data\.
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &paths.webview_dir);
    std::env::set_var("TMP", &paths.tmp_dir);
    std::env::set_var("TEMP", &paths.tmp_dir);
    let _ = std::env::set_current_dir(&paths.data_dir);

    let settings = load_settings(&paths);
    let _ = pulsar_core::save_settings(&paths, &settings);
    let state = AppState::new(paths, settings);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(|app| {
            use tauri::Manager;
            let theme = app
                .state::<AppState>()
                .settings
                .read()
                .map(|settings| settings.theme.clone())
                .unwrap_or_else(|_| "pulsar".into());
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_background_color(Some(window_bg(&theme)));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_settings,
            commands::save_settings,
            commands::list_models,
            commands::engine_status,
            commands::engine_start,
            commands::engine_stop,
            commands::engine_restart,
            commands::list_sessions,
            commands::get_messages,
            commands::create_session,
            commands::rename_session,
            commands::delete_session,
            commands::search_sessions,
            commands::send_chat,
            commands::cancel_chat,
            commands::search_now,
            commands::library_search,
            commands::library_stats,
            commands::clear_data,
            commands::export_session,
            commands::open_url,
            commands::reveal_data,
            commands::benchmark,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Pulsar")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                let state = app_handle.state::<AppState>();
                state.engine.shutdown();
                state.scout.shutdown();
            }
        });
}
