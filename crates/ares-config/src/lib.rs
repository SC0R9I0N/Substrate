//! Ares configuration and theme system.
//!
//! Loads `config.toml` from `%APPDATA%\Ares\config.toml` (created with defaults
//! if missing) and theme files from a `themes/` directory. Supports hot-reload
//! via the `notify` crate.

mod config;
mod theme;
mod watcher;

pub use config::{
    Config, GeneralConfig, KeybindingsConfig, ThemeConfig, WindowConfig, config_dir, config_path,
};
pub use theme::{Theme, ThemeColors};
pub use watcher::{ConfigWatcher, WatchEvent};
