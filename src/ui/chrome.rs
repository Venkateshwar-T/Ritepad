//! Minimalist window chrome, toolbar, menus, and status bar for Marklet.

use gpui::prelude::*;
use gpui::*;

use crate::theme::ThemePalette;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EditorMode {
    #[default]
    Rendered,
    Source,
    Split,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ViewMode {
    #[default]
    Compact,
    FullWidth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActiveMenu {
    None,
    File,
    Edit,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActiveModal {
    None,
    About,
    Help,
    FontSize,
    DefaultApps,
    ConfirmCloseTab { tab_index: usize },
    ConfirmCloseWindow { tab_index: usize },
}

/// Renders a sleek toolbar button with exact width.
pub fn toolbar_button(
    id: &'static str,
    label: &'static str,
    width: Pixels,
    palette: &ThemePalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    toolbar_button_with_hover(id, label, width, false, palette, on_click, |_, _, _| ())
}

/// Renders a sleek toolbar button with exact width, open state, click handler, and hover notification.
pub fn toolbar_button_with_hover(
    id: &'static str,
    label: &'static str,
    width: Pixels,
    is_open: bool,
    palette: &ThemePalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_hover: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .w(width)
        .h(px(26.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .text_xs()
        .cursor_pointer()
        .when(is_open, |s| s.bg(palette.bg_surface).font_weight(gpui::FontWeight::MEDIUM))
        .when(!is_open, |s| s.hover(|h| h.bg(palette.bg_surface)))
        .on_click(on_click)
        .on_hover(on_hover)
        .child(label)
        .into_any_element()
}

/// Renders the segmented mode pill for Rendered vs Source mode.
pub fn mode_pill_item(
    label: &'static str,
    is_active: bool,
    palette: &ThemePalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(label)
        .px_3()
        .py_0p5()
        .rounded_sm()
        .text_xs()
        .cursor_pointer()
        .when(is_active, |el| {
            el.bg(palette.active_pill)
                .text_color(palette.text_on_active_pill)
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!is_active, |el| {
            el.text_color(palette.text_muted)
                .hover(|s| s.text_color(palette.text_main))
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
