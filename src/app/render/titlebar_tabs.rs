//! Custom titlebar, responsive tab strip, and formatting/file toolbar.

use gpui::prelude::*;
use gpui::*;

use crate::app::state::{CLOSE_ICON_SVG, PLUS_ICON_SVG, RitepadApp};
use crate::engine::state::DocumentKind;
use crate::theme::{Palette, ThemeMode};
use crate::ui::chrome::{mode_pill_item, toolbar_button, toolbar_button_with_hover, ActiveMenu, ActiveModal, EditorMode};

impl RitepadApp {
    pub(crate) fn render_tab_strip(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let tab_count = self.tab_manager.tabs.len();
        let (tab_width, max_title_chars) = if tab_count <= 3 {
            (px(200.0), 24)
        } else if tab_count <= 6 {
            (px(160.0), 16)
        } else if tab_count <= 10 {
            (px(120.0), 10)
        } else if tab_count <= 15 {
            (px(90.0), 6)
        } else {
            (px(70.0), 4)
        };

        div()
            .id("titlebar-tabs-strip")
            .flex_1()
            .flex()
            .items_end()
            .h_full()
            .overflow_x_scroll()
            .gap(px(2.0))
            .pl_2()
            .children(self.tab_manager.tabs.iter().enumerate().map(|(idx, tab)| {
                let is_active = idx == self.tab_manager.active_tab_index;
                let raw_title = tab.display_title();
                let display_title = if raw_title.chars().count() > max_title_chars {
                    let truncated: String = raw_title.chars().take(max_title_chars.saturating_sub(1)).collect();
                    format!("{}…", truncated)
                } else {
                    raw_title
                };

                div()
                    .id(ElementId::NamedInteger("tab-item".into(), idx as u64))
                    .w(tab_width)
                    .min_w(px(60.0))
                    .max_w(px(220.0))
                    .flex_shrink(1.0)
                    .h(px(32.0))
                    .px_2()
                    .rounded_t(px(6.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .cursor_pointer()
                    .when(is_active, |s| {
                        s.bg(p.bg_toolbar)
                            .text_color(p.text_main)
                            .font_weight(FontWeight::MEDIUM)
                            .border_t_1()
                            .border_l_1()
                            .border_r_1()
                            .border_color(p.border)
                    })
                    .when(!is_active, |s| {
                        s.text_color(p.text_muted)
                            .hover(|h| h.bg(p.bg_toolbar).text_color(p.text_main))
                    })
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(idx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h(px(18.0))
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .child(display_title),
                    )
                    .child({
                        let is_dirty = tab.is_dirty;
                        let is_close_hovered = self.hovered_close_tab == Some(idx);
                        let close_child = if is_dirty && !is_close_hovered {
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(rgba(0xeab308ff))
                                .into_any_element()
                        } else {
                            svg()
                                .data(CLOSE_ICON_SVG.as_bytes())
                                .size(px(12.0))
                                .text_color(if is_active || is_close_hovered {
                                    p.text_main
                                } else {
                                    p.text_muted
                                })
                                .into_any_element()
                        };

                        div()
                            .id(ElementId::NamedInteger("tab-close".into(), idx as u64))
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|h| h.bg(p.border))
                            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                                let new_hover = if *hovered { Some(idx) } else { None };
                                if this.hovered_close_tab != new_hover {
                                    this.hovered_close_tab = new_hover;
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_close_tab(idx, cx);
                            }))
                            .child(close_child)
                    })
            }))
            .child(
                div()
                    .h(px(32.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .pl(px(4.0))
                    .child(
                        div()
                            .id("new-tab-btn")
                            .w(px(18.0))
                            .h(px(18.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|h| h.bg(p.border))
                            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.new_tab();
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .data(PLUS_ICON_SVG.as_bytes())
                                    .size(px(12.0))
                                    .text_color(p.text_muted),
                            ),
                    ),
            )
            .child({
                let drag_spacer = div()
                    .id("tabs-strip-drag-spacer")
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag);
                if cfg!(any(target_os = "linux", target_os = "freebsd")) {
                    drag_spacer.on_mouse_down(MouseButton::Left, |event, window, cx| {
                        if event.click_count >= 2 {
                            crate::ui::titlebar::toggle_maximize_window(window);
                        } else {
                            window.start_window_move();
                        }
                        cx.stop_propagation();
                    })
                } else {
                    drag_spacer
                }
            })
            .into_any_element()
    }

    pub(crate) fn render_titlebar_section(&self, window: &Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let tabs_element = self.render_tab_strip(p, cx);
        crate::ui::titlebar::render_custom_titlebar(
                tabs_element,
                self.is_pinned,
                self.pin_hovered,
                window.is_maximized(),
                self.theme == ThemeMode::Dark,
                p,
                cx,
                |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.is_pinned = !this.is_pinned;
                    crate::ui::titlebar::set_window_always_on_top(window, this.is_pinned);
                    this.save_app_settings();
                    cx.notify();
                },
                |this: &mut Self, hovered: bool, cx: &mut Context<Self>| {
                    if this.pin_hovered != hovered {
                        this.pin_hovered = hovered;
                        cx.notify();
                    }
                },
                |_this: &mut Self, window: &mut Window, _cx: &mut Context<Self>| {
                    window.minimize_window();
                },
                |_this: &mut Self, window: &mut Window, _cx: &mut Context<Self>| {
                    crate::ui::titlebar::toggle_maximize_window(window);
                },
                |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.request_close_window(window, cx);
                },
        )
        .into_any_element()
    }

    pub(crate) fn render_toolbar_section(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        div()
                    .h(px(38.0))
                    .w_full()
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(p.bg_toolbar)
                    .border_b_1()
                    .border_color(p.border)
                    // Left: File, Edit, Settings menus (hover-switching only within menu flow) + Help & About
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .children(
                                [
                                    ("file-btn", "File", px(36.0), ActiveMenu::File),
                                    ("edit-btn", "Edit", px(36.0), ActiveMenu::Edit),
                                    ("settings-btn", "Settings", px(58.0), ActiveMenu::Settings),
                                ]
                                .into_iter()
                                .map(|(id, label, width, menu)| {
                                    toolbar_button_with_hover(
                                        id,
                                        label,
                                        width,
                                        self.active_menu == menu,
                                        p,
                                        cx.listener(move |this, _, _, cx| {
                                            this.toggle_menu(menu, cx);
                                        }),
                                        cx.listener(move |this, hovered: &bool, _, cx| {
                                            if *hovered
                                                && this.active_menu != ActiveMenu::None
                                                && this.active_menu != menu
                                            {
                                                this.active_menu = menu;
                                                this.menu_selected_index = None;
                                                cx.notify();
                                            }
                                        }),
                                    )
                                }),
                            )
                            .child(toolbar_button(
                                "help-btn",
                                "Help",
                                px(42.0),
                                p,
                                cx.listener(|this, _, _, cx| {
                                    if this.active_modal == ActiveModal::Help {
                                        this.active_modal = ActiveModal::None;
                                    } else {
                                        this.active_modal = ActiveModal::Help;
                                        this.about_scroll_handle.set_offset(point(px(0.0), px(0.0)));
                                    }
                                    this.active_menu = ActiveMenu::None;
                                    cx.notify();
                                }),
                            ))
                            .child(toolbar_button(
                                "about-btn",
                                "About",
                                px(46.0),
                                p,
                                cx.listener(|this, _, _, cx| {
                                    if this.active_modal == ActiveModal::About {
                                        this.active_modal = ActiveModal::None;
                                    } else {
                                        this.active_modal = ActiveModal::About;
                                        this.about_scroll_handle.set_offset(point(px(0.0), px(0.0)));
                                    }
                                    this.active_menu = ActiveMenu::None;
                                    cx.notify();
                                }),
                            )),
                    )
                    // Right: Mode Pill (Rendered / Source / Split) - shown for Markdown only
                    .when(self.doc.kind == DocumentKind::Markdown, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .bg(p.bg_surface)
                                        .p_0p5()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(p.border)
                                        .child(mode_pill_item(
                                            "Rendered",
                                            self.mode == EditorMode::Rendered,
                                            p,
                                            cx.listener(|this, _, _, cx| {
                                                this.switch_to_rendered_mode();
                                                this.active_menu = ActiveMenu::None;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(mode_pill_item(
                                            "Source",
                                            self.mode == EditorMode::Source,
                                            p,
                                            cx.listener(|this, _, _, cx| {
                                                this.switch_to_source_mode();
                                                this.active_menu = ActiveMenu::None;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(mode_pill_item(
                                            "Split",
                                            self.mode == EditorMode::Split,
                                            p,
                                            cx.listener(|this, _, _, cx| {
                                                this.switch_to_split_mode();
                                                this.active_menu = ActiveMenu::None;
                                                cx.notify();
                                            }),
                                        )),
                                ),
                        )
                    })
                    .into_any_element()
    }
}
