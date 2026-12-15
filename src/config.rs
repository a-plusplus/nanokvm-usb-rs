use crate::protocol::{Keycode, Modifiers};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const APP_DIR_NAME: &str = "nanokvm-usb-rs";
const CONFIG_FILE_NAME: &str = "config.toml";

/// User-defined shortcut entry in `config.toml` (`[[shortcuts]]`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutConfig {
    pub label: String,
    #[serde(default)]
    pub modifiers: Vec<String>,
    #[serde(default)]
    pub key: String,
}

impl ShortcutConfig {
    /// Convert configured modifier names and key name into HID `(Keycode, Modifiers)`.
    /// Returns `None` if any modifier or key name is unrecognized or if both are empty.
    pub fn to_hid(&self) -> Option<(Keycode, Modifiers)> {
        let mut mods = Modifiers::NONE;
        for m in &self.modifiers {
            mods.insert(Modifiers::from_name(m)?);
        }
        let keycode = Keycode::from_name(&self.key)?;
        if keycode == Keycode::None && mods == Modifiers::NONE {
            return None;
        }
        Some((keycode, mods))
    }
}

/// Persistent user configuration stored as TOML
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub port_name: Option<String>,
    pub baud_rate: u32,
    pub camera_name: Option<String>,
    pub resolution: String,
    pub target_fps: u32,
    pub host_keymap: String,
    pub keymap: String,
    pub auto_capture_on_connect: bool,
    pub paste_ime_off: bool,
    pub jiggler_enabled: bool,
    pub jiggler_interval_secs: u64,
    pub delay_3s: bool,
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub shortcuts: Vec<ShortcutConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            port_name: None,
            baud_rate: 57600,
            camera_name: None,
            resolution: "1920x1080".to_string(),
            target_fps: 30,
            host_keymap: "us".to_string(),
            keymap: "jis".to_string(),
            auto_capture_on_connect: true,
            paste_ime_off: false,
            jiggler_enabled: false,
            jiggler_interval_secs: 60,
            delay_3s: false,
            window_width: None,
            window_height: None,
            shortcuts: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Resolve OS-standard configuration file path:
    /// - Windows: `%APPDATA%\nanokvm-usb-rs\config.toml`
    /// - macOS:   `$HOME/Library/Application Support/nanokvm-usb-rs/config.toml`
    /// - Linux:   `$XDG_CONFIG_HOME/nanokvm-usb-rs/config.toml` or `$HOME/.config/nanokvm-usb-rs/config.toml`
    pub fn default_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return PathBuf::from(appdata)
                    .join(APP_DIR_NAME)
                    .join(CONFIG_FILE_NAME);
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join(APP_DIR_NAME)
                    .join(CONFIG_FILE_NAME);
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
                if !xdg.is_empty() {
                    return PathBuf::from(xdg).join(APP_DIR_NAME).join(CONFIG_FILE_NAME);
                }
            }
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home)
                    .join(".config")
                    .join(APP_DIR_NAME)
                    .join(CONFIG_FILE_NAME);
            }
        }
        PathBuf::from(CONFIG_FILE_NAME)
    }

    /// Load configuration from a specific path, returning defaults if missing
    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read config file: {}", path.display()))?;
        let parsed: Self = toml::from_str(&content)
            .with_context(|| format!("Failed to parse TOML config: {}", path.display()))?;
        Ok(parsed)
    }

    /// Load configuration from the default OS path, falling back to defaults on error
    pub fn load_or_default() -> Self {
        let path = Self::default_path();
        match Self::load_from(&path) {
            Ok(cfg) => cfg,
            Err(e) => {
                tracing::warn!("Could not load config from {}: {e}", path.display());
                Self::default()
            }
        }
    }

    /// Save configuration to a specific path (creates parent directories if needed)
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("Failed to create config directory: {}", parent.display())
                })?;
            }
        }
        let toml_str =
            toml::to_string_pretty(self).context("Failed to serialize config to TOML")?;
        fs::write(path, toml_str)
            .with_context(|| format!("Failed to write config file: {}", path.display()))?;
        Ok(())
    }

    /// Save configuration to the default OS path
    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::default_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_toml_roundtrip() {
        let cfg = AppConfig {
            port_name: Some("COM7".to_string()),
            baud_rate: 57600,
            camera_name: Some("USB3.0 Capture".to_string()),
            resolution: "1280x720".to_string(),
            target_fps: 60,
            host_keymap: "jis".to_string(),
            keymap: "us".to_string(),
            auto_capture_on_connect: false,
            paste_ime_off: true,
            jiggler_enabled: true,
            jiggler_interval_secs: 120,
            delay_3s: true,
            window_width: Some(1280),
            window_height: Some(800),
            shortcuts: vec![ShortcutConfig {
                label: "Win + L (Lock)".to_string(),
                modifiers: vec!["win".to_string()],
                key: "L".to_string(),
            }],
        };

        let serialized = toml::to_string_pretty(&cfg).expect("serialize");
        let deserialized: AppConfig = toml::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }

    #[test]
    fn test_shortcut_config_to_hid() {
        let s = ShortcutConfig {
            label: "Ctrl + Shift + Esc".to_string(),
            modifiers: vec!["ctrl".to_string(), "shift".to_string()],
            key: "Escape".to_string(),
        };
        assert_eq!(
            s.to_hid(),
            Some((
                Keycode::Escape,
                Modifiers::LEFT_CTRL.union(Modifiers::LEFT_SHIFT)
            ))
        );

        let win_only = ShortcutConfig {
            label: "Win".to_string(),
            modifiers: vec!["win".to_string()],
            key: String::new(),
        };
        assert_eq!(win_only.to_hid(), Some((Keycode::None, Modifiers::LEFT_GUI)));

        let invalid = ShortcutConfig {
            label: "Bad".to_string(),
            modifiers: vec!["ctrl".to_string()],
            key: "NoSuchKey".to_string(),
        };
        assert_eq!(invalid.to_hid(), None);
    }

    #[test]
    fn test_config_partial_toml_uses_defaults() {
        let partial = r#"
port_name = "COM3"
target_fps = 15
"#;
        let parsed: AppConfig = toml::from_str(partial).expect("parse partial");
        assert_eq!(parsed.port_name.as_deref(), Some("COM3"));
        assert_eq!(parsed.target_fps, 15);
        assert_eq!(parsed.baud_rate, 57600);
        assert_eq!(parsed.resolution, "1920x1080");
        assert_eq!(parsed.host_keymap, "us");
        assert_eq!(parsed.keymap, "jis");
        assert!(parsed.auto_capture_on_connect);
        assert!(!parsed.paste_ime_off);
    }
}
