mod commands;
mod engines;
mod library;
mod models;
mod mpv;
mod player;
mod store;
mod vlc;
mod win;

use crate::store::AppState;
use std::sync::atomic::Ordering;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // The second instance forwards its command line to this instance.
            let cleaned: Vec<String> = args
                .into_iter()
                .filter(|a| !a.to_lowercase().ends_with(".exe"))
                .collect();
            let handle = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(350));
                player::open_external_args(&handle, &cleaned);
            });
        }))
        .setup(|app| {
            let resource_dir = app
                .path()
                .resource_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            let engines = engines::detect_engines(&resource_dir);
            let state = AppState::new(engines);

            if let Some(win) = app.get_webview_window("main") {
                if let Ok(hwnd) = win.hwnd() {
                    let raw = hwnd.0 as isize;
                    state.hwnd.store(raw, Ordering::SeqCst);
                    win::ensure_clip_children(raw);
                }
                let on_top = state.settings.lock().always_on_top;
                let _ = win.set_always_on_top(on_top);
            }

            app.manage(state);

            // Open files/URLs passed on the first launch command line after the
            // window and frontend have had time to initialise.
            let args: Vec<String> = std::env::args().skip(1).collect();
            if !args.is_empty() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    player::open_external_args(&handle, &args);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::get_engines,
            commands::get_library,
            commands::get_playlists,
            commands::get_paths,
            commands::pick_files,
            commands::pick_folder,
            commands::pick_save_path,
            commands::rescan_library,
            commands::add_library_folders,
            commands::remove_library_folder,
            commands::toggle_favorite,
            commands::remove_from_library,
            commands::forget_folder_items,
            commands::reveal_in_explorer,
            commands::open_folder,
            commands::play_paths,
            commands::play_media,
            commands::open_url,
            commands::open_disc,
            commands::open_screen_capture,
            commands::stop_playback,
            commands::toggle_pause,
            commands::set_paused,
            commands::seek,
            commands::set_volume,
            commands::set_muted,
            commands::set_rate,
            commands::play_next,
            commands::play_previous,
            commands::set_shuffle,
            commands::set_repeat,
            commands::set_track,
            commands::add_subtitle,
            commands::set_delay,
            commands::set_aspect,
            commands::goto_chapter,
            commands::step_chapter,
            commands::set_ab_loop,
            commands::frame_step,
            commands::screenshot,
            commands::set_fullscreen,
            commands::set_always_on_top,
            commands::queue_add,
            commands::queue_remove,
            commands::queue_move,
            commands::queue_clear,
            commands::queue_play_index,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::reorder_playlist,
            commands::import_playlist,
            commands::export_playlist,
            commands::update_settings,
            commands::get_settings,
            commands::read_mpv_conf,
            commands::write_mpv_conf,
            commands::read_mpv_input_conf,
            commands::write_mpv_input_conf,
            commands::reset_mpv_conf,
            commands::window_action,
            commands::window_is_maximized,
            commands::window_is_fullscreen,
            commands::frontend_ready,
        ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building Max Player");
    app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { .. } => {
            commands::cleanup(app_handle);
        }
        tauri::RunEvent::Exit => {
            commands::cleanup(app_handle);
        }
        _ => {}
    });
}
