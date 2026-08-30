//! `ares-app` — the Tauri application layer: IPC commands, app state, and the
//! background tasks (usage polling, config hot-reload) that drive the UI.
//!
//! The binary crate in `src-tauri` calls [`run`] with a generated Tauri context.

mod commands;
mod files;
mod state;
mod usage;
mod window;

use std::sync::{Arc, Mutex};

use ares_config::{Config, ConfigWatcher};
use tauri::{AppHandle, Emitter, Manager};

pub use state::AppState;

/// Build and run the Ares Tauri application with the given context.
pub fn run(context: tauri::Context) {
    tauri::Builder::default()
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::create_tab,
            commands::close_tab,
            commands::send_input,
            commands::resize_terminal,
            commands::get_available_shells,
            commands::get_cwd,
            commands::list_directory,
            commands::get_window_info,
            commands::resize_window,
            commands::launch_agent,
            commands::get_usage_stats,
            commands::get_config,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();

            // Phase 7 — poll Claude/Copilot usage in the background.
            usage::spawn(handle.clone(), state.usage.clone());

            // Phase 5 — hot-reload the config file.
            spawn_config_watcher(handle.clone(), state.config.clone());

            Ok(())
        })
        .run(context)
        .expect("error while running Ares application");
}

/// Watch `config.toml` and emit `config-changed` (with the reloaded config)
/// whenever it changes on disk.
fn spawn_config_watcher(app: AppHandle, config: Arc<Mutex<Config>>) {
    std::thread::spawn(move || {
        let path = ares_config::config_path();
        let watcher = match ConfigWatcher::watch(path) {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!("config watch failed: {e}");
                return;
            }
        };
        loop {
            match watcher.receiver().recv() {
                Ok(_) => {
                    // Debounce a burst of editor save events.
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    while watcher.try_recv().is_some() {}
                    if let Ok(new_cfg) = Config::load_or_create() {
                        if let Ok(mut guard) = config.lock() {
                            *guard = new_cfg.clone();
                        }
                        let _ = app.emit("config-changed", new_cfg);
                    }
                }
                Err(_) => break,
            }
        }
    });
}
