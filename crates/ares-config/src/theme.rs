//! Color themes loaded from `themes/*.toml`.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// A named color theme.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    #[serde(default)]
    pub name: String,
    pub colors: ThemeColors,
}

/// The 16 ANSI colors plus UI colors, stored as `#rrggbb` strings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeColors {
    pub background: String,
    pub foreground: String,
    pub cursor: String,
    pub selection_bg: String,
    pub black: String,
    pub red: String,
    pub green: String,
    pub yellow: String,
    pub blue: String,
    pub magenta: String,
    pub cyan: String,
    pub white: String,
    pub bright_black: String,
    pub bright_red: String,
    pub bright_green: String,
    pub bright_yellow: String,
    pub bright_blue: String,
    pub bright_magenta: String,
    pub bright_cyan: String,
    pub bright_white: String,
}

impl Theme {
    /// Load a theme from a TOML file.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let mut theme: Theme = toml::from_str(&text)?;
        if theme.name.is_empty() {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                theme.name = stem.to_string();
            }
        }
        Ok(theme)
    }

    /// The built-in Catppuccin-Mocha-ish dark theme used as a fallback.
    pub fn default_dark() -> Self {
        Theme {
            name: "dark".to_string(),
            colors: ThemeColors {
                background: "#1e1e2e".into(),
                foreground: "#cdd6f4".into(),
                cursor: "#f5e0dc".into(),
                selection_bg: "#313244".into(),
                black: "#45475a".into(),
                red: "#f38ba8".into(),
                green: "#a6e3a1".into(),
                yellow: "#f9e2af".into(),
                blue: "#89b4fa".into(),
                magenta: "#f5c2e7".into(),
                cyan: "#94e2d5".into(),
                white: "#bac2de".into(),
                bright_black: "#585b70".into(),
                bright_red: "#f38ba8".into(),
                bright_green: "#a6e3a1".into(),
                bright_yellow: "#f9e2af".into(),
                bright_blue: "#89b4fa".into(),
                bright_magenta: "#f5c2e7".into(),
                bright_cyan: "#94e2d5".into(),
                bright_white: "#a6adc8".into(),
            },
        }
    }
}

impl ThemeColors {
    /// Parse a `#rrggbb` string into an `(r, g, b)` byte triple.
    pub fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
        let s = s.trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some((r, g, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_colors() {
        assert_eq!(ThemeColors::parse_hex("#1e1e2e"), Some((30, 30, 46)));
        assert_eq!(ThemeColors::parse_hex("ffffff"), Some((255, 255, 255)));
        assert_eq!(ThemeColors::parse_hex("#xyz"), None);
        assert_eq!(ThemeColors::parse_hex("#12345"), None);
    }

    #[test]
    fn default_dark_is_valid() {
        let t = Theme::default_dark();
        assert_eq!(t.name, "dark");
        assert!(ThemeColors::parse_hex(&t.colors.background).is_some());
    }
}
