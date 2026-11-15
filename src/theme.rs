//! Minimalist editorial theme and warm monochrome color palettes.

use gpui::{rgb, rgba, Rgba};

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
    pub accent: Rgba,
    pub caret: Rgba,
    pub active_pill: Rgba,
}

impl ThemeMode {
    pub fn palette(&self) -> Palette {
        match self {
            ThemeMode::Light => Palette {
                bg_canvas: rgb(0xfbfbfa),        // Warm bone / off-white
                bg_sheet: rgb(0xffffff),         // Pure sheet white
                bg_toolbar: rgb(0xf7f7f5),       // Subtle top bar
                bg_surface: rgb(0xf1f0eb),       // Muted surface/hover
                bg_code: rgb(0xf4f4f2),          // Inline code pill background
                text_main: rgb(0x1a1a1a),        // Off-black charcoal
                text_muted: rgb(0x787774),       // Editorial gray
                text_code: rgb(0x0f766e),        // Muted teal/cyan code
                border: rgba(0x00000010),        // Ultra-light 1px divider
                accent: rgb(0x111111),           // Charcoal accent
                caret: rgb(0x2563eb),            // Crisp blue/charcoal caret
                active_pill: rgb(0x1a1a1a),      // Active pill background
            },
            ThemeMode::Dark => Palette {
                bg_canvas: rgb(0x121214),        // Warm obsidian
                bg_sheet: rgb(0x18181c),         // Graphite sheet
                bg_toolbar: rgb(0x151518),       // Minimal top bar
                bg_surface: rgb(0x222226),       // Surface/hover
                bg_code: rgb(0x1f1f23),          // Code box background
                text_main: rgb(0xededed),        // Crisp off-white
                text_muted: rgb(0x8e8d96),       // Muted graphite
                text_code: rgb(0x38bdf8),        // Sky blue code
                border: rgba(0xffffff14),        // 8% white border
                accent: rgb(0xf4f4f5),           // Warm white accent
                caret: rgb(0x38bdf8),            // Glowing sky caret
                active_pill: rgb(0x2c2c32),      // Active pill background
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
        assert_eq!(light.text_main, rgb(0x1a1a1a));

        let dark = ThemeMode::Dark.palette();
        assert_eq!(dark.text_main, rgb(0xededed));
    }
}
