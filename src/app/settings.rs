//! Persistent cross-platform user settings and window geometry restoration.

use std::fs;
use std::path::{Path, PathBuf};

use gpui::{px, point, size, App, Bounds, Pixels, WindowBounds};
use serde::{Deserialize, Serialize};

use crate::engine::io::write_file_atomic;
use crate::theme::ThemeMode;
use crate::ui::chrome::{EditorMode, ViewMode};

pub const MIN_FONT_SIZE: f32 = 10.0;
pub const MAX_FONT_SIZE: f32 = 36.0;
pub const DEFAULT_FONT_SIZE: f32 = 16.0;
pub const DEFAULT_WINDOW_WIDTH: f32 = 1040.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 720.0;
pub const MIN_WINDOW_WIDTH: f32 = 480.0;
pub const MIN_WINDOW_HEIGHT: f32 = 320.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersistedTheme {
    #[default]
    Light,
    Dark,
}

impl From<ThemeMode> for PersistedTheme {
    fn from(value: ThemeMode) -> Self {
        match value {
            ThemeMode::Light => Self::Light,
            ThemeMode::Dark => Self::Dark,
        }
    }
}

impl From<PersistedTheme> for ThemeMode {
    fn from(value: PersistedTheme) -> Self {
        match value {
            PersistedTheme::Light => Self::Light,
            PersistedTheme::Dark => Self::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersistedViewMode {
    #[default]
    Compact,
    FullWidth,
}

impl From<ViewMode> for PersistedViewMode {
    fn from(value: ViewMode) -> Self {
        match value {
            ViewMode::Compact => Self::Compact,
            ViewMode::FullWidth => Self::FullWidth,
        }
    }
}

impl From<PersistedViewMode> for ViewMode {
    fn from(value: PersistedViewMode) -> Self {
        match value {
            PersistedViewMode::Compact => Self::Compact,
            PersistedViewMode::FullWidth => Self::FullWidth,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersistedEditorMode {
    #[default]
    Rendered,
    Source,
    Split,
}

impl From<EditorMode> for PersistedEditorMode {
    fn from(value: EditorMode) -> Self {
        match value {
            EditorMode::Rendered => Self::Rendered,
            EditorMode::Source => Self::Source,
            EditorMode::Split => Self::Split,
        }
    }
}

impl From<PersistedEditorMode> for EditorMode {
    fn from(value: PersistedEditorMode) -> Self {
        match value {
            PersistedEditorMode::Rendered => Self::Rendered,
            PersistedEditorMode::Source => Self::Source,
            PersistedEditorMode::Split => Self::Split,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersistedWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub is_maximized: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: PersistedTheme,
    pub view_mode: PersistedViewMode,
    pub source_font_size: f32,
    pub is_pinned: bool,
    pub default_editor_mode: PersistedEditorMode,
    pub search_match_case: bool,
    pub search_whole_word: bool,
    pub search_is_regex: bool,
    pub window_bounds: Option<PersistedWindowBounds>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: PersistedTheme::Light,
            view_mode: PersistedViewMode::Compact,
            source_font_size: DEFAULT_FONT_SIZE,
            is_pinned: false,
            default_editor_mode: PersistedEditorMode::Rendered,
            search_match_case: false,
            search_whole_word: false,
            search_is_regex: false,
            window_bounds: None,
        }
    }
}

impl AppSettings {
    /// Normalizes loaded fields so invalid or out-of-range values never corrupt UI layout.
    pub fn sanitized(mut self) -> Self {
        self.source_font_size = if self.source_font_size.is_finite() {
            self.source_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
        } else {
            DEFAULT_FONT_SIZE
        };

        if let Some(bounds) = self.window_bounds {
            let finite = bounds.x.is_finite()
                && bounds.y.is_finite()
                && bounds.width.is_finite()
                && bounds.height.is_finite();
            if !finite || bounds.width < MIN_WINDOW_WIDTH || bounds.height < MIN_WINDOW_HEIGHT {
                self.window_bounds = None;
            }
        }

        self
    }
}

/// Resolves the per-user configuration file path (`settings.json`).
pub fn settings_file_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"));

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

    base.map(|dir| dir.join("Ritepad").join("settings.json"))
        .ok_or_else(|| "Unable to locate settings directory.".to_string())
}

/// Loads persisted settings from the default platform path, falling back cleanly to defaults.
pub fn load_settings() -> AppSettings {
    let Ok(path) = settings_file_path() else {
        return AppSettings::default();
    };
    load_settings_from(&path)
}

/// Loads and sanitizes settings from an explicit path.
pub fn load_settings_from(path: &Path) -> AppSettings {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    serde_json::from_str::<AppSettings>(&raw)
        .map(AppSettings::sanitized)
        .unwrap_or_default()
}

/// Saves settings atomically to the default platform path.
pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path()?;
    save_settings_to(&path, settings)
}

/// Saves settings atomically to an explicit path.
pub fn save_settings_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "Could not create settings folder.".to_string())?;
    }
    let clean = settings.clone().sanitized();
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|_| "Could not serialize settings.".to_string())?;
    write_file_atomic(path, &json).map_err(|_| "Could not save settings.".to_string())
}

/// Converts GPUI `WindowBounds` into serializable coordinates + maximized flag.
pub fn window_bounds_to_persisted(wb: WindowBounds) -> PersistedWindowBounds {
    let is_maximized = matches!(wb, WindowBounds::Maximized(_));
    let b = wb.get_bounds();
    PersistedWindowBounds {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        width: f32::from(b.size.width).max(MIN_WINDOW_WIDTH),
        height: f32::from(b.size.height).max(MIN_WINDOW_HEIGHT),
        is_maximized,
    }
}

/// Restores saved window bounds when visible on at least one active display, or centers default bounds.
pub fn resolve_initial_window_bounds(settings: &AppSettings, cx: &App) -> WindowBounds {
    let default_bounds = Bounds::centered(
        None,
        size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)),
        cx,
    );

    let Some(saved) = settings.window_bounds else {
        return WindowBounds::Windowed(default_bounds);
    };

    let candidate: Bounds<Pixels> = Bounds {
        origin: point(px(saved.x), px(saved.y)),
        size: size(px(saved.width), px(saved.height)),
    };

    let displays = cx.displays();
    let visible_on_display = displays.is_empty()
        || displays.iter().any(|display| {
            let db = display.bounds();
            let left = f32::from(db.origin.x);
            let top = f32::from(db.origin.y);
            let right = left + f32::from(db.size.width);
            let bottom = top + f32::from(db.size.height);

            let overlap_w = (saved.x + saved.width).min(right) - saved.x.max(left);
            let overlap_h = (saved.y + saved.height).min(bottom) - saved.y.max(top);
            overlap_w >= 80.0 && overlap_h >= 60.0
        });

    let chosen = if visible_on_display {
        candidate
    } else {
        default_bounds
    };

    if saved.is_maximized {
        WindowBounds::Maximized(chosen)
    } else {
        WindowBounds::Windowed(chosen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_path(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "ritepad-settings-test-{label}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    #[test]
    fn settings_roundtrip_and_sanitization() {
        let path = unique_test_path("roundtrip");
        let original = AppSettings {
            theme: PersistedTheme::Dark,
            view_mode: PersistedViewMode::FullWidth,
            source_font_size: 22.0,
            is_pinned: true,
            default_editor_mode: PersistedEditorMode::Split,
            search_match_case: true,
            search_whole_word: true,
            search_is_regex: true,
            window_bounds: Some(PersistedWindowBounds {
                x: 120.0,
                y: 80.0,
                width: 1280.0,
                height: 820.0,
                is_maximized: false,
            }),
        };

        save_settings_to(&path, &original).expect("save settings");
        let loaded = load_settings_from(&path);
        assert_eq!(loaded, original);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn settings_clamp_out_of_range_and_handle_corrupt_json() {
        let clamped = AppSettings {
            source_font_size: 99.0,
            window_bounds: Some(PersistedWindowBounds {
                x: 10.0,
                y: 10.0,
                width: 100.0,
                height: 100.0,
                is_maximized: false,
            }),
            ..AppSettings::default()
        }
        .sanitized();

        assert_eq!(clamped.source_font_size, MAX_FONT_SIZE);
        assert_eq!(clamped.window_bounds, None);

        let low = AppSettings {
            source_font_size: 2.0,
            ..AppSettings::default()
        }
        .sanitized();
        assert_eq!(low.source_font_size, MIN_FONT_SIZE);

        let bad_path = unique_test_path("corrupt");
        fs::write(&bad_path, "{ not valid json").expect("write corrupt json");
        assert_eq!(load_settings_from(&bad_path), AppSettings::default());
        let _ = fs::remove_file(&bad_path);
    }
}
