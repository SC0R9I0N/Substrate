//! Application configuration, persisted as TOML.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Top-level configuration. Loaded from `%APPDATA%\Ares\config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub window: WindowConfig,
    pub theme: ThemeConfig,
    pub keybindings: KeybindingsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub default_shell: String,
    pub font_family: String,
    pub font_size: f32,
    pub scrollback_lines: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub opacity: f32,
    pub blur: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub active: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeybindingsConfig {
    pub new_tab: String,
    pub close_tab: String,
    pub split_agent: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_shell: "wsl".to_string(),
            font_family: "JetBrains Mono".to_string(),
            font_size: 14.0,
            scrollback_lines: 10_000,
        }
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            blur: false,
        }
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            active: "dark".to_string(),
        }
    }
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            new_tab: "Ctrl+T".to_string(),
            close_tab: "Ctrl+W".to_string(),
            split_agent: "Ctrl+Shift+A".to_string(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            window: WindowConfig::default(),
            theme: ThemeConfig::default(),
            keybindings: KeybindingsConfig::default(),
        }
    }
}

/// Directory holding the Ares config: `%APPDATA%\Ares`.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Ares")
}

/// Full path to `config.toml`.
pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

impl Config {
    /// Load configuration from `config.toml`, creating it with defaults if it
    /// does not yet exist.
    pub fn load_or_create() -> anyhow::Result<Self> {
        let path = config_path();
        if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            let cfg: Config = toml::from_str(&text)?;
            Ok(cfg)
        } else {
            let cfg = Config::default();
            cfg.save()?;
            Ok(cfg)
        }
    }

    /// Persist the configuration to `config.toml`.
    pub fn save(&self) -> anyhow::Result<()> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        let text = toml::to_string_pretty(self)?;
        std::fs::write(config_path(), text)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let cfg = Config::default();
        assert_eq!(cfg.general.default_shell, "wsl");
        assert_eq!(cfg.general.scrollback_lines, 10_000);
        assert_eq!(cfg.theme.active, "dark");
        assert_eq!(cfg.keybindings.new_tab, "Ctrl+T");
    }

    #[test]
    fn roundtrips_through_toml() {
        let cfg = Config::default();
        let text = toml::to_string_pretty(&cfg).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.general.font_size, cfg.general.font_size);
    }

    #[test]
    fn partial_toml_fills_defaults() {
        let text = "[general]\nfont_size = 18.0\n";
        let parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.general.font_size, 18.0);
        // Missing fields fall back to defaults.
        assert_eq!(parsed.general.default_shell, "wsl");
        assert_eq!(parsed.theme.active, "dark");
    }
}
