//! Floating Search & Replace palette UI.

use gpui::prelude::*;
use gpui::*;
use crate::app::state::{RitepadApp, CHEVRON_DOWN_SVG, CHEVRON_UP_SVG, CLOSE_ICON_SVG, REPLACE_ICON_SVG, SEARCH_ICON_SVG};
use crate::theme::ThemeMode;
use crate::ui::text_element::BlockTextElement;

impl RitepadApp {
    pub(crate) fn render_floating_search_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let is_dark = self.theme == ThemeMode::Dark;
        let subtle_focus_border = if is_dark { rgba(0xffffff30) } else { rgba(0x00000028) };
        let normal_border = p.border;

        let matches = self.search_state.find_matches_ref_in_doc(&self.doc);
        let total_matches = matches.len();
        let regex_err = self.search_state.compile_regex_ref().err();
        let match_count_text = if self.search_state.query.is_empty() {
            String::new()
        } else if let Some(ref err) = regex_err {
            format!("Regex: {}", err)
        } else if total_matches == 0 {
            "No matches".to_string()
        } else {
            let clamped = self.search_state.active_match_index.min(total_matches.saturating_sub(1));
            format!("{} of {}", clamped + 1, total_matches)
        };

        div()
            .id("floating-search-overlay")
            .absolute()
            .top(px(80.0))
            .left_0()
            .right_0()
            .px_4()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("floating-search-palette")
                    .w_full()
                    .max_w(px(540.0))
                    .occlude()
                    .bg(p.bg_sheet)
                    .border_1()
                    .border_color(p.border)
                    .rounded_xl()
                    .shadow_2xl()
                    .p_2p5()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Row 1: Search Input Box + Filters Pill + Action Buttons
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    // Search Input Box (flex-1, fixed height 30px, stable width)
                    .child(
                        div()
                            .id("search-input-box")
                            .flex_1()
                            .h(px(30.0))
                            .px_2p5()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .rounded_lg()
                            .bg(if self.search_state.has_focus && !self.search_state.focus_replace { p.bg_canvas } else { p.bg_surface })
                            .border_1()
                            .border_color(if self.search_state.has_focus && !self.search_state.focus_replace { subtle_focus_border } else { normal_border })
                            .cursor(gpui::CursorStyle::IBeam)
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.search_state.has_focus = true;
                                this.search_state.focus_replace = false;
                                let hit = this.search_query_layout
                                    .borrow()
                                    .as_ref()
                                    .map(|l| l.index_for_mouse_position(event.position))
                                    .unwrap_or(this.search_state.query.len());
                                this.search_state.query_cursor = crate::engine::str_util::floor_char_boundary(&this.search_state.query, hit);
                                this.cursor_blink_epoch = std::time::Instant::now();
                                this.cursor_visible = true;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .data(SEARCH_ICON_SVG.as_bytes())
                                    .size(px(13.0))
                                    .text_color(p.text_muted)
                                    .flex_none()
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .overflow_hidden()
                                    .text_size(px(12.5))
                                    .child(
                                        if self.search_state.query.is_empty() {
                                            let is_focused = self.search_state.has_focus && !self.search_state.focus_replace;
                                            let cursor_color = if is_focused && self.cursor_visible {
                                                p.text_main
                                            } else {
                                                rgba(0x00000000)
                                            };
                                            div()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .w(px(1.5))
                                                        .h(px(13.0))
                                                        .bg(cursor_color)
                                                        .mr(px(2.0))
                                                )
                                                .child(div().text_color(p.text_muted).child("Find in document..."))
                                                .into_any_element()
                                        } else {
                                            let is_focused = self.search_state.has_focus && !self.search_state.focus_replace;
                                            let cursor_offset = if is_focused {
                                                Some(crate::engine::str_util::floor_char_boundary(
                                                    &self.search_state.query,
                                                    self.search_state.query_cursor,
                                                ))
                                            } else {
                                                None
                                            };
                                            let cursor_color = if is_focused && self.cursor_visible {
                                                p.text_main.into()
                                            } else {
                                                gpui::transparent_black()
                                            };
                                            BlockTextElement::new(
                                                self.search_state.query.clone().into(),
                                                vec![TextRun {
                                                    len: self.search_state.query.len(),
                                                    font: crate::theme::ui_font(FontWeight::NORMAL),
                                                    color: p.text_main.into(),
                                                    background_color: None,
                                                    underline: None,
                                                    strikethrough: None,
                                                }],
                                                px(12.5),
                                                px(18.0),
                                                TextAlign::Left,
                                                cursor_offset,
                                                None,
                                                cursor_color,
                                                p.selection.into(),
                                                px(1.5),
                                                vec![],
                                                p.bg_code.into(),
                                                Some(self.search_query_layout.clone()),
                                            )
                                            .into_any_element()
                                        }
                                    )
                            )
                            // Match Count Badge (nested inside input box on the right so input never jumps)
                            .when(!match_count_text.is_empty(), |el| {
                                let is_error = regex_err.is_some();
                                let is_zero = total_matches == 0 && !is_error;
                                el.child(
                                    div()
                                        .flex_none()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(p.bg_sheet)
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .when(is_error, |s| s.text_color(p.syntax_number))
                                        .when(is_zero, |s| s.text_color(p.text_muted))
                                        .when(!is_error && !is_zero, |s| s.text_color(p.text_main).font_weight(FontWeight::SEMIBOLD))
                                        .child(match_count_text.clone())
                                )
                            })
                            // Clear Query Button (nested inside input box)
                            .when(!self.search_state.query.is_empty(), |el| {
                                el.child(
                                    div()
                                        .id("clear-query-btn")
                                        .flex_none()
                                        .cursor_pointer()
                                        .p_0p5()
                                        .rounded_full()
                                        .hover(|h| h.bg(p.bg_sheet))
                                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.search_state.query.clear();
                                            this.search_state.query_cursor = 0;
                                            this.selection = None;
                                            cx.notify();
                                        }))
                                        .child(
                                            svg()
                                                .data(CLOSE_ICON_SVG.as_bytes())
                                                .size(px(11.0))
                                                .text_color(p.text_muted)
                                        )
                                )
                            })
                    )
                    // Segmented Filter Controls Group (Aa, [W], .*)
                    .child(
                        div()
                            .id("search-filters-group")
                            .flex_none()
                            .flex()
                            .items_center()
                            .h(px(26.0))
                            .p(px(2.0))
                            .rounded_md()
                            .bg(p.bg_surface)
                            .border_1()
                            .border_color(p.border)
                            .gap(px(2.0))
                            // Match Case (Aa)
                            .child(
                                div()
                                    .id("search-case-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(22.0))
                                    .rounded_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .when(self.search_state.match_case, |s| s.bg(p.active_pill).text_color(p.text_on_active_pill).font_weight(FontWeight::BOLD))
                                    .when(!self.search_state.match_case, |s| s.text_color(p.text_muted).hover(|h| h.bg(p.bg_sheet).text_color(p.text_main)))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Match Case (Alt+C)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_state.match_case = !this.search_state.match_case;
                                        this.search_state.active_match_index = 0;
                                        this.select_current_match();
                                        this.save_app_settings();
                                        cx.notify();
                                    }))
                                    .child("Aa")
                            )
                            // Whole Word ([W])
                            .child(
                                div()
                                    .id("search-word-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(22.0))
                                    .rounded_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .when(self.search_state.whole_word, |s| s.bg(p.active_pill).text_color(p.text_on_active_pill).font_weight(FontWeight::BOLD))
                                    .when(!self.search_state.whole_word, |s| s.text_color(p.text_muted).hover(|h| h.bg(p.bg_sheet).text_color(p.text_main)))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Match Whole Word (Alt+W)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_state.whole_word = !this.search_state.whole_word;
                                        this.search_state.active_match_index = 0;
                                        this.select_current_match();
                                        this.save_app_settings();
                                        cx.notify();
                                    }))
                                    .child("[W]")
                            )
                            // Regex (.*)
                            .child(
                                div()
                                    .id("search-regex-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(22.0))
                                    .rounded_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .when(self.search_state.is_regex, |s| s.bg(p.active_pill).text_color(p.text_on_active_pill).font_weight(FontWeight::BOLD))
                                    .when(!self.search_state.is_regex, |s| s.text_color(p.text_muted).hover(|h| h.bg(p.bg_sheet).text_color(p.text_main)))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Use Regular Expression (Alt+R)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_state.is_regex = !this.search_state.is_regex;
                                        this.search_state.active_match_index = 0;
                                        this.select_current_match();
                                        this.save_app_settings();
                                        cx.notify();
                                    }))
                                    .child(".*")
                            )
                    )
                    // Actions Group (Prev, Next, Toggle Replace, Close - all 26x26px)
                    .child(
                        div()
                            .id("search-actions-group")
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_1()
                            // Prev Match Button
                            .child(
                                div()
                                    .id("search-prev-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(p.bg_surface)
                                    .border_1()
                                    .border_color(p.border)
                                    .hover(|h| h.bg(p.bg_toolbar))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Previous match (Shift+Enter)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.prev_search_match();
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .data(CHEVRON_UP_SVG.as_bytes())
                                            .size(px(13.0))
                                            .text_color(p.text_main)
                                    )
                            )
                            // Next Match Button
                            .child(
                                div()
                                    .id("search-next-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(p.bg_surface)
                                    .border_1()
                                    .border_color(p.border)
                                    .hover(|h| h.bg(p.bg_toolbar))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Next match (Enter)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.next_search_match();
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .data(CHEVRON_DOWN_SVG.as_bytes())
                                            .size(px(13.0))
                                            .text_color(p.text_main)
                                    )
                            )
                            // Toggle Replace Row Button
                            .child(
                                div()
                                    .id("search-toggle-replace-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_1()
                                    .border_color(p.border)
                                    .when(self.search_state.is_replace_open, |s| s.bg(p.active_pill))
                                    .when(!self.search_state.is_replace_open, |s| s.bg(p.bg_surface).hover(|h| h.bg(p.bg_toolbar)))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Toggle Replace (Ctrl+H)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_state.toggle_replace();
                                        this.select_current_match();
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .data(REPLACE_ICON_SVG.as_bytes())
                                            .size(px(13.0))
                                            .text_color(if self.search_state.is_replace_open { p.text_on_active_pill } else { p.text_main })
                                    )
                            )
                            // Close Search Button
                            .child(
                                div()
                                    .id("search-close-btn")
                                    .cursor_pointer()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(p.bg_surface)
                                    .border_1()
                                    .border_color(p.border)
                                    .hover(|h| h.bg(p.bg_toolbar))
                                    .on_hover(cx.listener(|this, hovered, _, cx| {
                                        this.search_hovered_tooltip = if *hovered { Some("Close (Esc)") } else { None };
                                        cx.notify();
                                    }))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_state.close();
                                        this.search_hovered_tooltip = None;
                                        this.selection = None;
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .data(CLOSE_ICON_SVG.as_bytes())
                                            .size(px(12.0))
                                            .text_color(p.text_main)
                                    )
                            )
                    )
            )
            // Row 2: Replace Field & Action Buttons (when Replace mode is open)
            .when(self.search_state.is_replace_open, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        // Replace Input Box (h: 30px, subtle focus border, stable layout)
                        .child(
                            div()
                                .id("replace-input-box")
                                .flex_1()
                                .h(px(30.0))
                                .px_2p5()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .rounded_lg()
                                .bg(if self.search_state.has_focus && self.search_state.focus_replace { p.bg_canvas } else { p.bg_surface })
                                .border_1()
                                .border_color(if self.search_state.has_focus && self.search_state.focus_replace { subtle_focus_border } else { normal_border })
                                .cursor(gpui::CursorStyle::IBeam)
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.search_state.has_focus = true;
                                    this.search_state.focus_replace = true;
                                    let hit = this.search_replace_layout
                                        .borrow()
                                        .as_ref()
                                        .map(|l| l.index_for_mouse_position(event.position))
                                        .unwrap_or(this.search_state.replace_text.len());
                                    this.search_state.replace_cursor = crate::engine::str_util::floor_char_boundary(&this.search_state.replace_text, hit);
                                    this.cursor_blink_epoch = std::time::Instant::now();
                                    this.cursor_visible = true;
                                    cx.notify();
                                }))
                                .child(
                                    svg()
                                        .data(REPLACE_ICON_SVG.as_bytes())
                                        .size(px(13.0))
                                        .text_color(p.text_muted)
                                        .flex_none()
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .overflow_hidden()
                                        .text_size(px(12.5))
                                        .child(
                                            if self.search_state.replace_text.is_empty() {
                                                let is_focused = self.search_state.has_focus && self.search_state.focus_replace;
                                                let cursor_color = if is_focused && self.cursor_visible {
                                                    p.text_main
                                                } else {
                                                    rgba(0x00000000)
                                                };
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .w(px(1.5))
                                                            .h(px(13.0))
                                                            .bg(cursor_color)
                                                            .mr(px(2.0))
                                                    )
                                                    .child(div().text_color(p.text_muted).child("Replace with..."))
                                                    .into_any_element()
                                            } else {
                                                let is_focused = self.search_state.has_focus && self.search_state.focus_replace;
                                                let cursor_offset = if is_focused {
                                                    Some(crate::engine::str_util::floor_char_boundary(
                                                        &self.search_state.replace_text,
                                                        self.search_state.replace_cursor,
                                                    ))
                                                } else {
                                                    None
                                                };
                                                let cursor_color = if is_focused && self.cursor_visible {
                                                    p.text_main.into()
                                                } else {
                                                    gpui::transparent_black()
                                                };
                                                BlockTextElement::new(
                                                    self.search_state.replace_text.clone().into(),
                                                    vec![TextRun {
                                                        len: self.search_state.replace_text.len(),
                                                        font: crate::theme::ui_font(FontWeight::NORMAL),
                                                        color: p.text_main.into(),
                                                        background_color: None,
                                                        underline: None,
                                                        strikethrough: None,
                                                    }],
                                                    px(12.5),
                                                    px(18.0),
                                                    TextAlign::Left,
                                                    cursor_offset,
                                                    None,
                                                    cursor_color,
                                                    p.selection.into(),
                                                    px(1.5),
                                                    vec![],
                                                    p.bg_code.into(),
                                                    Some(self.search_replace_layout.clone()),
                                                )
                                                .into_any_element()
                                            }
                                        )
                                )
                                .when(!self.search_state.replace_text.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .id("clear-replace-btn")
                                            .flex_none()
                                            .cursor_pointer()
                                            .p_0p5()
                                            .rounded_full()
                                            .hover(|h| h.bg(p.bg_sheet))
                                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.search_state.replace_text.clear();
                                                this.search_state.replace_cursor = 0;
                                                cx.notify();
                                            }))
                                            .child(
                                                svg()
                                                    .data(CLOSE_ICON_SVG.as_bytes())
                                                    .size(px(11.0))
                                                    .text_color(p.text_muted)
                                            )
                                    )
                                })
                        )
                        // Replace Buttons Group (uniform h: 26px matching action buttons)
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("search-replace-btn")
                                        .cursor_pointer()
                                        .h(px(26.0))
                                        .px_3()
                                        .rounded_md()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(p.bg_surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .hover(|h| h.bg(p.bg_toolbar))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_main)
                                        .on_hover(cx.listener(|this, hovered, _, cx| {
                                            this.search_hovered_tooltip = if *hovered { Some("Replace current match") } else { None };
                                            cx.notify();
                                        }))
                                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.execute_replace(cx);
                                        }))
                                        .child("Replace")
                                )
                                .child(
                                    div()
                                        .id("search-replace-all-btn")
                                        .cursor_pointer()
                                        .h(px(26.0))
                                        .px_3()
                                        .rounded_md()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(p.bg_surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .hover(|h| h.bg(p.bg_toolbar))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_main)
                                        .on_hover(cx.listener(|this, hovered, _, cx| {
                                            this.search_hovered_tooltip = if *hovered { Some("Replace all matches in document") } else { None };
                                            cx.notify();
                                        }))
                                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.execute_replace_all(cx);
                                        }))
                                        .child("Replace All")
                                )
                        )
                )
            })
            // Row 3: Dynamic Tooltip & Helpful Shortcut Hints (No emojis)
            .child(
                div()
                    .w_full()
                    .pt_1()
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.0))
                    .child(
                        if let Some(tip) = self.search_hovered_tooltip {
                            div()
                                .text_color(p.text_main)
                                .font_weight(FontWeight::MEDIUM)
                                .child(tip)
                        } else if self.search_state.is_replace_open {
                            div()
                                .text_color(p.text_muted)
                                .child("Tab cycles fields  •  Enter finds next  •  Shift+Enter finds previous  •  Esc closes")
                        } else {
                            div()
                                .text_color(p.text_muted)
                                .child("Enter finds next  •  Shift+Enter finds previous  •  Esc closes")
                        }
                    )
            )
            )
    }

}
