//! Floating palettes, dropdown menus, modals, and overlay elements.

pub mod menus;
pub mod modals;
pub mod search_palette;
pub mod update_ui;

use gpui::prelude::*;
use gpui::*;
use crate::app::state::{RitepadApp, UP_ARROW_SVG};

impl RitepadApp {
    pub(crate) fn render_scroll_to_top_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let max_scroll = f32::from(self.scroll_handle.max_offset().y);
        let current_scroll = (-f32::from(self.scroll_handle.offset().y)).clamp(0.0, max_scroll);
        if current_scroll <= 80.0 {
            return None;
        }

        let p = self.theme.palette();
        Some(
            div()
                .id("scroll-to-top-btn")
                .absolute()
                .bottom(px(24.0))
                .right(px(28.0))
                .size(px(32.0))
                .rounded_full()
                .bg(p.bg_surface)
                .border_1()
                .border_color(p.border)
                .shadow_sm()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.bg_toolbar).border_color(p.border))
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut offset = this.scroll_handle.offset();
                    offset.y = px(0.0);
                    this.scroll_handle.set_offset(offset);
                    cx.notify();
                }))
                .child(
                    svg()
                        .data(UP_ARROW_SVG.as_bytes())
                        .size(px(14.0))
                        .text_color(p.text_muted),
                )
                .into_any_element(),
        )
    }

}
