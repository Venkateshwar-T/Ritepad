//! Reusable toolbar dropdown menu components.

use gpui::*;
use crate::theme::ThemePalette;

/// Renders a dropdown menu panel container.
pub fn dropdown_panel(left: Pixels, top: Pixels, width: Pixels, p: &ThemePalette) -> Stateful<Div> {
    div()
        .id("menu-panel")
        .absolute()
        .top(top)
        .left(left)
        .w(width)
        .p(px(5.0))
        .bg(p.bg_canvas)
        .border_1()
        .border_color(p.border)
        .rounded_md()
        .shadow_sm()
        .flex()
        .flex_col()
        .gap(px(1.0))
}

/// Renders a horizontal divider separator within a dropdown menu.
pub fn menu_divider(id: ElementId, p: &ThemePalette) -> AnyElement {
    div()
        .id(id)
        .h(px(1.0))
        .my(px(3.0))
        .w_full()
        .bg(p.border)
        .into_any_element()
}
