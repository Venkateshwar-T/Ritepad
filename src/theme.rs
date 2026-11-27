//! Minimalist editorial theme and warm monochrome color palettes.

pub use gpui::{rgba, Font, FontWeight, Rgba};

/// Returns the native proportional UI font family for the current OS.
pub fn ui_font_family() -> &'static str {
    if cfg!(target_os = "windows") {
        "Segoe UI"
    } else if cfg!(target_os = "macos") {
        ".SystemUIFont"
    } else {
        "DejaVu Sans"
    }
}

/// Returns the native monospace font family for the current OS.
pub fn mono_font_family() -> &'static str {
    if cfg!(target_os = "windows") {
        "Consolas"
    } else if cfg!(target_os = "macos") {
        "SF Mono"
    } else {
        "DejaVu Sans Mono"
    }
}

/// Constructs a UI font with the specified weight using the platform-native family.
pub fn ui_font(weight: FontWeight) -> Font {
    Font {
        family: ui_font_family().into(),
        weight,
        ..Default::default()
    }
}

/// Constructs a monospace font using the platform-native family.
pub fn mono_font() -> Font {
    Font {
        family: mono_font_family().into(),
        ..Default::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_canvas: Rgba,
    pub bg_sheet: Rgba,
    pub bg_toolbar: Rgba,
    pub bg_surface: Rgba,
    pub bg_code: Rgba,
    pub text_main: Rgba,
    pub text_muted: Rgba,
    pub text_code: Rgba,
    pub border: Rgba,
    pub caret: Rgba,
    pub active_pill: Rgba,
    pub text_on_active_pill: Rgba,
    pub selection: Rgba,
    pub border_quote: Rgba,
    pub text_quote: Rgba,
    pub border_h1: Rgba,
    pub border_h2: Rgba,
    pub text_link: Rgba,
    pub separator_color: Rgba,
    pub status_error: Rgba,
    pub status_warning: Rgba,
    pub status_dirty: Rgba,
    pub syntax_keyword: Rgba,
    pub syntax_type: Rgba,
    pub syntax_string: Rgba,
    pub syntax_number: Rgba,
    pub syntax_comment: Rgba,
    pub syntax_function: Rgba,
    pub syntax_operator: Rgba,
}

pub type ThemePalette = Palette;

impl ThemeMode {
    pub fn palette(&self) -> Palette {
        match self {
            ThemeMode::Light => Palette {
                bg_canvas: rgba(0xf7f8fbff),     // Velotype light editor background
                bg_sheet: rgba(0xffffffff),      // Pure white sheet
                bg_toolbar: rgba(0xf7f8fbff),    // Seamless top bar matching canvas
                bg_surface: rgba(0xeef2f7ff),    // Surface hover
                bg_code: rgba(0xf1f5f9ff),       // Velotype subtle slate-100 code background
                text_main: rgba(0x1f2937ff),     // Velotype default dark gray-900 text
                text_muted: rgba(0x6b7280ff),    // Editorial gray
                text_code: rgba(0x0f766eff),     // Prominent teal-700 code text
                border: rgba(0x00000010),        // Divider
                caret: rgba(0x2563ebff),         // Crisp royal blue caret
                active_pill: rgba(0x1f2937ff),   // Active pill background
                text_on_active_pill: rgba(0xffffffff),
                selection: rgba(0x2563eb60),     // Deep, rich royal blue selection highlight
                border_quote: rgba(0x94a3b8ff),  // Velotype quote border slate-400
                text_quote: rgba(0x475569ff),    // Velotype quote text slate-600
                border_h1: rgba(0xcbd5e1ff),     // Velotype H1 bottom border
                border_h2: rgba(0xdbe3efff),     // Velotype H2 bottom border
                text_link: rgba(0x2563ebff),     // Velotype interactive link blue
                separator_color: rgba(0xcbd5e1ff), // Velotype divider slate-300
                status_error: rgba(0xdc2626ff),
                status_warning: rgba(0xd97706ff),
                status_dirty: rgba(0xeab308ff),
                syntax_keyword: rgba(0x7c3aedff),  // Purple
                syntax_type: rgba(0x0284c7ff),     // Sky-600
                syntax_string: rgba(0x16a34aff),   // Green-600
                syntax_number: rgba(0xd97706ff),   // Amber-600
                syntax_comment: rgba(0x9ca3afaa),  // Gray-400
                syntax_function: rgba(0x2563ebff), // Blue-600
                syntax_operator: rgba(0xd97706ff), // Warm amber
            },
            ThemeMode::Dark => Palette {
                bg_canvas: rgba(0x191919ff),     // Velotype dark editor background
                bg_sheet: rgba(0x191919ff),      // Seamless dark canvas
                bg_toolbar: rgba(0x1c1c1fff),    // Minimal status/top bar
                bg_surface: rgba(0x222226ff),    // Surface/hover
                bg_code: rgba(0x23272eff),       // Velotype subtle dark slate code background
                text_main: rgba(0xf0efedff),     // Velotype default light text
                text_muted: rgba(0x9ca3afcc),    // Muted graphite
                text_code: rgba(0x38bdf8ff),     // Vivid sky-blue code text
                border: rgba(0xffffff14),        // Border
                caret: rgba(0xf0efedff),         // Glowing caret
                active_pill: rgba(0x3f3f46ff),   // Active pill background with clean contrast
                text_on_active_pill: rgba(0xffffffff),
                selection: rgba(0x38bdf866),     // Rich glowing sky-blue selection highlight
                border_quote: rgba(0x6b7280ff),  // Velotype quote border gray-500
                text_quote: rgba(0xd1d5dbff),    // Velotype quote text gray-300
                border_h1: rgba(0xe0e0e0ff),     // Velotype H1 bottom border
                border_h2: rgba(0xe0e0e0cc),     // Velotype H2 bottom border
                text_link: rgba(0x60a5faff),     // Velotype interactive link light blue
                separator_color: rgba(0x71717aff), // Velotype divider zinc-500
                status_error: rgba(0xf87171ff),
                status_warning: rgba(0xfbbf24ff),
                status_dirty: rgba(0xeab308ff),
                syntax_keyword: rgba(0xc084fcff),  // Light purple
                syntax_type: rgba(0x38bdf8ff),     // Sky-400
                syntax_string: rgba(0x4ade80ff),   // Green-400
                syntax_number: rgba(0xfbbf24ff),   // Amber-400
                syntax_comment: rgba(0x6b7280cc),  // Gray-500
                syntax_function: rgba(0x60a5faff), // Blue-400
                syntax_operator: rgba(0xfbbf24ff), // Amber-400
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_palette_colors() {
        let light = ThemeMode::Light.palette();
        assert_eq!(light.text_main, rgba(0x1f2937ff));
        assert_eq!(light.text_link, rgba(0x2563ebff));
        assert_eq!(light.separator_color, rgba(0xcbd5e1ff));
        assert_eq!(light.bg_code, rgba(0xf1f5f9ff));

        let dark = ThemeMode::Dark.palette();
        assert_eq!(dark.text_main, rgba(0xf0efedff));
        assert_eq!(dark.text_link, rgba(0x60a5faff));
        assert_eq!(dark.separator_color, rgba(0x71717aff));
        assert_eq!(dark.bg_code, rgba(0x23272eff));
    }
}
