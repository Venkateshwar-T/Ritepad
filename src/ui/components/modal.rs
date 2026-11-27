//! Reusable modal overlay components and dialog templates for Marklet.

use gpui::*;
use crate::theme::ThemePalette;

/// Renders a centered modal overlay backdrop with darkened background.
pub fn modal_backdrop(content: AnyElement) -> Stateful<Div> {
    div()
        .id("modal-overlay")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x00000050))
        .px_4()
        .py_4()
        .flex()
        .items_center()
        .justify_center()
        .child(content)
}

/// Renders a responsive modal container panel with theme-matched borders and sheet styling.
pub fn modal_panel(id: &'static str, max_width: Pixels, p: &ThemePalette) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .max_w(max_width)
        .bg(p.bg_sheet)
        .border_1()
        .border_color(p.border)
        .rounded_lg()
        .shadow_lg()
        .p_6()
        .flex()
        .flex_col()
        .gap_3()
}
