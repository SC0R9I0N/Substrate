//! Tauri IPC commands and the event payloads they emit.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ares_config::Config;
use ares_core::{DEFAULT_COLS, DEFAULT_ROWS, ShellInfo, TermEvent, TerminalGrid, VtParser};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State, Window};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::files::{self, FileEntry};
use crate::state::AppState;
use crate::usage::UsageStats;
use crate::window::{self, WindowInfo};

// ---- Event payloads -------------------------------------------------------

#[derive(Clone, Serialize)]
struct OutputPayload {
    tab_id: String,
    /// base64-encoded raw PTY bytes.
    data: String,
}

#[derive(Clone, Serialize)]
struct CwdPayload {
    tab_id: String,
    path: String,
}

#[derive(Clone, Serialize)]
struct TitlePayload {
    tab_id: String,
    title: String,
}

#[derive(Clone, Serialize)]
struct AgentStartedPayload {
    tab_id: String,
    agent_session_id: String,
    agent: String,
}

// ---- Output forwarding ----------------------------------------------------

/// Spawn the task that streams a session's output to the frontend and tracks
/// title/CWD changes via a backend parser.
fn spawn_forwarder(
    app: AppHandle,
    tab_id: String,
    mut rx: UnboundedReceiver<Vec<u8>>,
    cwds: Arc<Mutex<HashMap<String, String>>>,
    cols: u16,
    rows: u16,
) {
    tauri::async_runtime::spawn(async move {
        let mut parser = VtParser::new();
        let mut grid = TerminalGrid::new(cols as usize, rows as usize, 2000);
        while let Some(chunk) = rx.recv().await {
            let encoded = STANDARD.encode(&chunk);
            let _ = app.emit(
                "terminal-output",
                OutputPayload {
                    tab_id: tab_id.clone(),
                    data: encoded,
                },
            );
            for event in parser.feed(&mut grid, &chunk) {
                match event {
                    TermEvent::TitleChanged(title) => {
                        let _ = app.emit(
                            "title-changed",
                            TitlePayload {
                                tab_id: tab_id.clone(),
                                title,
                            },
                        );
                    }
                    TermEvent::CwdChanged(path) => {
                        if let Ok(mut map) = cwds.lock() {
                            map.insert(tab_id.clone(), path.clone());
                        }
                        let _ = app.emit(
                            "cwd-changed",
                            CwdPayload {
                                tab_id: tab_id.clone(),
                                path,
                            },
                        );
                    }
                    TermEvent::Bell => {}
                }
            }
        }
    });
}

/// Extract the Win32 HWND pointer from a Tauri window, if on Windows.
fn hwnd_ptr(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

// ---- Commands -------------------------------------------------------------

#[tauri::command]
pub async fn create_tab(
    shell: Option<String>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<String, String> {
    let tab_id = state.sessions.next_tab_id();
    let shell_id = shell.unwrap_or_else(|| {
        state
            .config
            .lock()
            .map(|c| c.general.default_shell.clone())
            .unwrap_or_else(|_| "wsl".to_string())
    });
    let spec = state.launcher.launch_spec(&shell_id);

    let rx = state
        .sessions
        .create(&tab_id, &spec, DEFAULT_COLS, DEFAULT_ROWS)
        .map_err(|e| e.to_string())?;

    spawn_forwarder(
        app,
        tab_id.clone(),
        rx,
        state.cwds.clone(),
        DEFAULT_COLS,
        DEFAULT_ROWS,
    );
    Ok(tab_id)
}

#[tauri::command]
pub async fn close_tab(tab_id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.sessions.close(&tab_id);
    if let Ok(mut map) = state.cwds.lock() {
        map.remove(&tab_id);
    }
    Ok(())
}

#[tauri::command]
pub async fn send_input(
    tab_id: String,
    data: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .sessions
        .write(&tab_id, data.as_bytes())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn resize_terminal(
    tab_id: String,
    cols: u16,
    rows: u16,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .sessions
        .resize(&tab_id, cols, rows)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_available_shells(state: State<'_, AppState>) -> Result<Vec<ShellInfo>, String> {
    Ok(state.launcher.available_shells())
}

#[tauri::command]
pub async fn get_cwd(tab_id: String, state: State<'_, AppState>) -> Result<String, String> {
    let map = state.cwds.lock().map_err(|_| "state poisoned")?;
    Ok(map.get(&tab_id).cloned().unwrap_or_default())
}

#[tauri::command]
pub async fn list_directory(path: String) -> Result<Vec<FileEntry>, String> {
    files::list_directory(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_window_info(window: Window) -> Result<WindowInfo, String> {
    match hwnd_ptr(&window) {
        Some(ptr) => Ok(window::window_info(ptr)),
        None => Ok(WindowInfo::default()),
    }
}

#[tauri::command]
pub async fn resize_window(width: u32, height: u32, window: Window) -> Result<(), String> {
    if let Some(ptr) = hwnd_ptr(&window) {
        window::resize(ptr, width as i32, height as i32);
    }
    Ok(())
}

#[tauri::command]
pub async fn launch_agent(
    tab_id: String,
    agent: String,
    window: Window,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    // 1. Determine the working directory for the active tab.
    let cwd = state
        .cwds
        .lock()
        .ok()
        .and_then(|m| m.get(&tab_id).cloned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "~".to_string());

    // 2. Grow the window if it is narrower than half the screen.
    if let Some(ptr) = hwnd_ptr(&window) {
        let info = window::window_info(ptr);
        if let Some(new_width) = window::split_target_width(info.width, info.screen_width) {
            window::resize(ptr, new_width, info.height);
        }
    }

    // 3. Spawn the agent in a new PTY routed to the right pane.
    let agent_tab_id = format!("agent-{}", state.sessions.next_tab_id());
    let spec = state.launcher.agent_spec(&agent, &cwd);
    let rx = state
        .sessions
        .create(&agent_tab_id, &spec, DEFAULT_COLS, DEFAULT_ROWS)
        .map_err(|e| e.to_string())?;
    spawn_forwarder(
        app.clone(),
        agent_tab_id.clone(),
        rx,
        state.cwds.clone(),
        DEFAULT_COLS,
        DEFAULT_ROWS,
    );

    // 4. Notify the frontend so it can mount the split pane.
    let _ = app.emit(
        "agent-started",
        AgentStartedPayload {
            tab_id,
            agent_session_id: agent_tab_id,
            agent,
        },
    );
    Ok(())
}

#[tauri::command]
pub async fn get_usage_stats(state: State<'_, AppState>) -> Result<UsageStats, String> {
    let stats = state.usage.lock().map_err(|_| "state poisoned")?;
    Ok(stats.clone())
}

#[tauri::command]
pub async fn get_config(state: State<'_, AppState>) -> Result<Config, String> {
    let cfg = state.config.lock().map_err(|_| "state poisoned")?;
    Ok(cfg.clone())
}
