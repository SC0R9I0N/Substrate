//! Shared application state managed by Tauri.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ares_config::Config;
use ares_core::{SessionManager, ShellLauncher};

use crate::usage::UsageStats;

/// Global state shared across all Tauri commands and background tasks.
///
/// Everything mutable lives behind `Arc`/`Mutex` so commands (which may run on
/// arbitrary threads) and async tasks can share it safely.
pub struct AppState {
    pub sessions: Arc<SessionManager>,
    pub launcher: Arc<ShellLauncher>,
    pub config: Arc<Mutex<Config>>,
    pub usage: Arc<Mutex<UsageStats>>,
    /// Last known working directory per tab id.
    pub cwds: Arc<Mutex<HashMap<String, String>>>,
}

impl AppState {
    /// Build the initial state: load config, detect shells.
    pub fn new() -> Self {
        let config = Config::load_or_create().unwrap_or_default();
        let launcher = ShellLauncher::detect();
        if let Some(warning) = &launcher.warning {
            tracing::warn!("{warning}");
        }
        AppState {
            sessions: Arc::new(SessionManager::new()),
            launcher: Arc::new(launcher),
            config: Arc::new(Mutex::new(config)),
            usage: Arc::new(Mutex::new(UsageStats::default())),
            cwds: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
