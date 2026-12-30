//! User settings and their storage.

use std::fmt;
use std::io;
use std::ops::RangeInclusive;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths::write_atomic;

pub const IDLE_SECONDS: RangeInclusive<u32> = 5..=3600;
pub const PIXELS: RangeInclusive<u32> = 1..=100;

/// What to simulate when the computer is idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Mouse,
    Keyboard,
    Both,
    Scroll,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Mouse, Self::Keyboard, Self::Both, Self::Scroll];
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Mouse => "Mouse",
            Self::Keyboard => "Keyboard",
            Self::Both => "Both",
            Self::Scroll => "Scroll",
        })
    }
}

/// Colors of the windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Same as the desktop.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];
}

impl fmt::Display for Theme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub mode: Mode,
    pub idle_seconds: u32,
    pub pixels: u32,
    pub circular: bool,
    pub start_on_launch: bool,
    pub notify: bool,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Mouse,
            idle_seconds: 240,
            pixels: 1,
            circular: false,
            start_on_launch: true,
            notify: false,
            theme: Theme::System,
        }
    }
}

impl Settings {
    /// Loads settings. A missing file gives the defaults, and so does each
    /// field that is missing or invalid.
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(content) => Self::parse(&content),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("cannot read {}: {error}", path.display());
                }
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    fn parse(content: &[u8]) -> Self {
        fn field<T: DeserializeOwned>(root: &Value, name: &str, default: T) -> T {
            root.get(name)
                .and_then(|value| T::deserialize(value).ok())
                .unwrap_or(default)
        }

        let root: Value = serde_json::from_slice(content).unwrap_or_default();
        let default = Self::default();
        Self {
            mode: field(&root, "mode", default.mode),
            idle_seconds: field(&root, "idle_seconds", default.idle_seconds),
            pixels: field(&root, "pixels", default.pixels),
            circular: field(&root, "circular", default.circular),
            start_on_launch: field(&root, "start_on_launch", default.start_on_launch),
            notify: field(&root, "notify", default.notify),
            theme: field(&root, "theme", default.theme),
        }
        .validated()
    }

    /// Replaces out of range numbers with their defaults.
    #[must_use]
    pub fn validated(mut self) -> Self {
        let default = Self::default();
        if !IDLE_SECONDS.contains(&self.idle_seconds) {
            self.idle_seconds = default.idle_seconds;
        }
        if !PIXELS.contains(&self.pixels) {
            self.pixels = default.pixels;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom() -> Settings {
        Settings {
            mode: Mode::Scroll,
            idle_seconds: 60,
            pixels: 7,
            circular: true,
            start_on_launch: false,
            notify: true,
            theme: Theme::Light,
        }
    }

    #[test]
    fn save_then_load_keeps_every_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/config.json");
        custom().save(&path).unwrap();
        assert_eq!(Settings::load(&path), custom());
        Settings::default().save(&path).unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        let files = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(files, 1, "temporary files must not stay behind");
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load(&dir.path().join("none.json")),
            Settings::default()
        );
    }

    #[test]
    fn corrupt_content_gives_defaults() {
        for content in ["", "{", "[1]", "null", "\"text\"", "\u{0}\u{1}"] {
            assert_eq!(Settings::parse(content.as_bytes()), Settings::default());
        }
    }

    #[test]
    fn only_invalid_fields_fall_back() {
        let parsed = Settings::parse(
            br#"{"mode":"dance","idle_seconds":"soon","pixels":9,"circular":1,"notify":true,"extra":0}"#,
        );
        let expected = Settings {
            pixels: 9,
            notify: true,
            ..Settings::default()
        };
        assert_eq!(parsed, expected);
    }

    #[test]
    fn every_theme_is_saved_and_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        for theme in Theme::ALL {
            let settings = Settings { theme, ..custom() };
            settings.save(&path).unwrap();
            assert_eq!(Settings::load(&path), settings);
        }
    }

    #[test]
    fn config_without_a_theme_keeps_the_other_values() {
        let parsed = Settings::parse(
            br#"{"mode":"scroll","idle_seconds":60,"pixels":7,"circular":true,"start_on_launch":false,"notify":true}"#,
        );
        let expected = Settings {
            theme: Theme::System,
            ..custom()
        };
        assert_eq!(parsed, expected);
    }

    #[test]
    fn unknown_theme_falls_back_to_system() {
        for theme in [r#""blue""#, "1", "null"] {
            let parsed = Settings::parse(format!(r#"{{"pixels":9,"theme":{theme}}}"#).as_bytes());
            assert_eq!((parsed.theme, parsed.pixels), (Theme::System, 9));
        }
    }

    #[test]
    fn range_limits() {
        let parse = |idle: i64, pixels: i64| {
            let settings = Settings::parse(
                format!(r#"{{"idle_seconds":{idle},"pixels":{pixels}}}"#).as_bytes(),
            );
            (settings.idle_seconds, settings.pixels)
        };
        assert_eq!(parse(5, 1), (5, 1));
        assert_eq!(parse(3600, 100), (3600, 100));
        assert_eq!(parse(4, 0), (240, 1));
        assert_eq!(parse(3601, 101), (240, 1));
        assert_eq!(parse(-5, -1), (240, 1));
    }
}
