//! Modular UI rendering orchestration for Ritepad.

pub mod statusbar;
pub mod table;
pub mod titlebar_tabs;
pub mod workspace;

use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

use crate::app::input::InputDispatcher;
use crate::app::state::{RitepadApp, SplitPane};
use crate::engine::selection::{CrossBlockSelection, SelectionEndpoint};
use crate::engine::state::{source_to_visible_offset, BlockKind};
use crate::ui::chrome::{ActiveMenu, ActiveModal};

impl RitepadApp {
    /// Unified mouse-down handler across Split, Rendered, Source, Plain, Code, and JSON block rows.
    pub(crate) fn handle_block_mouse_down(
        &mut self,
        idx: usize,
        event: &MouseDownEvent,
        pane: Option<SplitPane>,
        cx: &mut Context<Self>,
    ) {
        self.search_state.has_focus = false;
        self.ime_marked_range = None;

        if let Some(p) = pane {
            self.split_active_pane = p;
        }

        let is_split_left = pane == Some(SplitPane::LeftSource);
        let raw_offset = if pane == Some(SplitPane::RightRendered) {
            self.split_rendered_layouts
                .get(idx)
                .and_then(|cell| cell.borrow().as_ref().map(|l| l.index_for_mouse_position(event.position)))
                .unwrap_or(0)
        } else {
            self.block_layouts
                .get(idx)
                .and_then(|cell| cell.borrow().as_ref().map(|l| l.index_for_mouse_position(event.position)))
                .unwrap_or(0)
        };

        if is_split_left
            && let Some(b) = self.doc.blocks.get(idx)
            && let BlockKind::Table(table) = &b.kind
        {
            let (row, col, cell_offset) = table.cell_for_source_offset(raw_offset);
            self.doc.set_active_table_cell(idx, row, col);
            self.doc.cursor_offset = cell_offset;
            self.cursor_blink_epoch = std::time::Instant::now();
            self.cursor_visible = true;
            self.drag_anchor = Some(SelectionEndpoint { block_idx: idx, offset: cell_offset });
            self.selection = None;
            self.preferred_x = None;
            cx.notify();
            return;
        }

        let offset = if is_split_left {
            self.doc
                .blocks
                .get(idx)
                .map_or(raw_offset, |b| source_to_visible_offset(b, raw_offset))
        } else {
            raw_offset
        };

        if event.modifiers.secondary() && self.check_and_open_link(idx, offset, cx) {
            return;
        }

        self.cursor_blink_epoch = std::time::Instant::now();
        self.cursor_visible = true;

        if event.click_count == 2 {
            let text = self.doc.blocks.get(idx).map(|b| b.title.visible_text()).unwrap_or_default();
            if let Some((start, segment)) = text.split_word_bound_indices().find(|(start, segment)| {
                let end = start + segment.len();
                *start <= offset && offset <= end
            }) {
                let anchor = SelectionEndpoint { block_idx: idx, offset: start };
                let focus = SelectionEndpoint { block_idx: idx, offset: start + segment.len() };
                self.selection = Some(CrossBlockSelection::new(anchor, focus));
                self.doc.set_cursor(idx, focus.offset);
                self.drag_anchor = None;
                self.preferred_x = None;
                cx.notify();
                return;
            }
        } else if event.click_count >= 3 {
            let text_len = self.doc.blocks.get(idx).map_or(0, |b| b.title.visible_len());
            let anchor = SelectionEndpoint { block_idx: idx, offset: 0 };
            let focus = SelectionEndpoint { block_idx: idx, offset: text_len };
            self.selection = Some(CrossBlockSelection::new(anchor, focus));
            self.doc.set_cursor(idx, text_len);
            self.drag_anchor = None;
            self.preferred_x = None;
            cx.notify();
            return;
        }

        self.doc.set_cursor(idx, offset);
        self.drag_anchor = Some(SelectionEndpoint { block_idx: idx, offset });
        self.selection = None;
        self.preferred_x = None;
        cx.notify();
    }

    pub(crate) fn render_custom_scrollbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bounds = self.scroll_handle.bounds();
        let viewport_height = f32::from(bounds.size.height);
        let max_scroll = f32::from(self.scroll_handle.max_offset().y);

        if max_scroll <= 5.0 || viewport_height <= 40.0 {
            return None;
        }

        let current_scroll = (-f32::from(self.scroll_handle.offset().y)).clamp(0.0, max_scroll);
        let total_content_height = viewport_height + max_scroll;
        let thumb_height = (viewport_height * (viewport_height / total_content_height))
            .clamp(28.0, viewport_height - 10.0);
        let scroll_ratio = current_scroll / max_scroll;
        let thumb_top = scroll_ratio * (viewport_height - thumb_height);
        let p = self.theme.palette();
        let track_origin_y = f32::from(bounds.origin.y);
        let is_dragging = self.scrollbar_drag.is_some();

        Some(
            div()
                .id("custom-scrollbar-track")
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .right(px(2.0))
                .w(px(10.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let b = this.scroll_handle.bounds();
                        let v_h = f32::from(b.size.height);
                        let m_s = f32::from(this.scroll_handle.max_offset().y);
                        if v_h > 0.0 && m_s > 0.0 {
                            let click_y = f32::from(event.position.y - b.origin.y);
                            let ratio = (click_y / v_h).clamp(0.0, 1.0);
                            let target_scroll = -(ratio * m_s);
                            let mut offset = this.scroll_handle.offset();
                            offset.y = px(target_scroll);
                            this.scroll_handle.set_offset(offset);
                            cx.notify();
                        }
                    }),
                )
                .child(
                    div()
                        .id("custom-scrollbar-thumb")
                        .absolute()
                        .top(px(thumb_top))
                        .right(px(0.0))
                        .w(if is_dragging { px(6.0) } else { px(4.0) })
                        .h(px(thumb_height))
                        .rounded_full()
                        .bg(if is_dragging { p.text_muted.opacity(0.85) } else { p.text_muted.opacity(0.35) })
                        .hover(|s| s.w(px(6.0)).bg(p.text_muted.opacity(0.70)))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                let pointer_offset_y = f32::from(event.position.y) - track_origin_y - thumb_top;
                                this.scrollbar_drag = Some(crate::ui::components::scrollbar::ScrollbarDragSession {
                                    pointer_offset_y: pointer_offset_y.clamp(0.0, thumb_height),
                                    track_height: viewport_height,
                                    thumb_height,
                                    max_scroll_y: max_scroll,
                                });
                                cx.notify();
                            }),
                        ),
                )
                .into_any_element(),
        )
    }
}

impl Render for RitepadApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        if !self.focus_handle.is_focused(window) {
            self.focus_handle.focus(window, cx);
        }

        if !self.close_guard_installed {
            let entity = cx.entity().downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                entity
                    .update(cx, |this, cx| this.on_window_should_close(window, cx))
                    .unwrap_or(true)
            });
            self._window_bounds_sub = Some(cx.observe_window_bounds(window, |this, window, _cx| {
                this.persist_window_bounds(window);
            }));
            self.close_guard_installed = true;
        }

        let doc_name = if let Some(ref path) = self.current_file {
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Untitled")
                .to_string()
        } else {
            match self.doc.kind {
                crate::engine::state::DocumentKind::Markdown => "Untitled.md",
                crate::engine::state::DocumentKind::PlainText => "Untitled.txt",
                crate::engine::state::DocumentKind::Json => "Untitled.json",
                crate::engine::state::DocumentKind::Code(_) => "Untitled",
            }
            .to_string()
        };

        let window_title = format!("{} — Ritepad", doc_name);
        if self.last_window_title != window_title {
            window.set_window_title(&window_title);
            self.last_window_title = window_title;
        }

        let words = self.word_count();
        let total_blocks = self.doc.block_count();
        while self.block_layouts.len() < total_blocks {
            self.block_layouts.push(Rc::new(RefCell::new(None)));
        }
        while self.split_rendered_layouts.len() < total_blocks {
            self.split_rendered_layouts.push(Rc::new(RefCell::new(None)));
        }
        self.prune_layout_caches();
        if self.pending_scroll_into_view {
            self.pending_scroll_into_view = false;
            self.ensure_cursor_visible();
        }

        let active_block_idx = self.doc.active_block_idx;
        let cursor_offset = self.doc.cursor_offset;
        let current_sel = self.selection;
        let doc_cursor_visible = self.cursor_visible && !self.search_state.is_open;

        div()
            .id("editor-root")
            .track_focus(&self.focus_handle)
            .key_context("RitepadEditor")
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
                this.drag_anchor = None;
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| {
                this.drag_anchor = None;
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .font_family(crate::theme::ui_font_family())
            .bg(p.bg_canvas)
            .text_color(p.text_main)
            .child(self.render_titlebar_section(window, &p, cx))
            .child(self.render_toolbar_section(&p, cx))
            .when(
                crate::updater::config::UPDATE_CONFIG.standard_ui_style
                    == crate::updater::config::StandardUiStyle::Banner
                    && (self.updater_state.is_standard_banner()
                        || (self.updater_manual_check
                            && matches!(
                                self.updater_state,
                                crate::updater::UpdaterUiState::Checking
                            ))),
                |el| el.child(self.render_standard_update_banner(&p, cx)),
            )
            // Main Editor Workspace (Open Velotype Canvas - Unboxed, Direct Flow)
            .child(
                div()
                    .flex_1()
                    .relative()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("editor-scroll")
                            .track_scroll(&self.scroll_handle)
                            .overflow_y_scroll()
                            .size_full()
                            .bg(p.bg_canvas)
                            .cursor_text()
                            .px(px(24.0))
                            .pt(px(24.0))
                            .pb(px(500.0))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                this.search_state.has_focus = false;
                                this.ime_marked_range = None;
                                if let Some(last) = this.doc.blocks.last()
                                    && matches!(last.kind, BlockKind::Table(_) | BlockKind::Separator)
                                {
                                    this.doc.ensure_trailing_paragraph_after_structural();
                                }
                                let last_idx = this.doc.blocks.len().saturating_sub(1);
                                let last_len = this.doc.blocks.get(last_idx).map_or(0, |b| b.title.visible_len());
                                this.doc.set_cursor(last_idx, last_len);
                                this.doc.active_table_cell = None;
                                this.drag_anchor = Some(SelectionEndpoint { block_idx: last_idx, offset: last_len });
                                this.selection = None;
                                this.preferred_x = None;
                                this.cursor_blink_epoch = std::time::Instant::now();
                                this.cursor_visible = true;
                                cx.notify();
                            }))
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if !event.dragging() {
                                    return;
                                }

                                // Auto-scroll logic when dragging near or outside window viewport boundaries
                                let bounds = this.scroll_handle.bounds();
                                let mouse_y = f32::from(event.position.y);
                                let top = f32::from(bounds.origin.y);
                                let bottom = top + f32::from(bounds.size.height);

                                if let Some(delta) = this.auto_scroll.compute_scroll_delta(mouse_y, top, bottom) {
                                    let mut offset = this.scroll_handle.offset();
                                    offset.y += px(delta);
                                    let max_offset_y = this.scroll_handle.max_offset().y.max(px(0.0));
                                    offset.y = offset.y.min(px(0.0)).max(-max_offset_y);
                                    this.scroll_handle.set_offset(offset);
                                }

                                if let Some(anchor) = this.drag_anchor {
                                    let focus = this.endpoint_for_mouse_position(event.position);
                                    this.selection = Some(CrossBlockSelection::new(anchor, focus));
                                    this.doc.set_cursor(focus.block_idx, focus.offset);
                                    cx.notify();
                                }
                            }))
                            .child(self.render_workspace_content(
                                window,
                                &p,
                                total_blocks,
                                active_block_idx,
                                cursor_offset,
                                current_sel,
                                doc_cursor_visible,
                                cx,
                            ))
                    )
                    .children(self.render_custom_scrollbar(cx))
                    .children(self.render_scroll_to_top_button(cx))
            )
            .child(self.render_status_bar(active_block_idx, cursor_offset, words, &p, cx))
            .when(self.format_popup_open && self.is_format_switchable(), |el| {
                el.child(self.render_format_switcher_overlay(&p, cx))
            })
            // Floating Dropdown Overlay (Velotype Architecture)
            .when(self.active_menu != ActiveMenu::None, |el| {
                el.child(self.render_floating_dropdown(cx))
            })
            // Modal Overlay (Velotype Architecture)
            .when(self.active_modal != ActiveModal::None, |el| {
                el.child(self.render_modal(cx))
            })
            // Floating Search & Replace Palette
            .when(self.search_state.is_open, |el| {
                el.child(self.render_floating_search_palette(cx))
            })
            // Floating Update Toast (when Toast style is configured)
            .when(
                crate::updater::config::UPDATE_CONFIG.standard_ui_style
                    != crate::updater::config::StandardUiStyle::Banner
                    && (self.updater_state.is_standard_banner()
                        || (self.updater_manual_check
                            && matches!(
                                self.updater_state,
                                crate::updater::UpdaterUiState::Checking
                            ))),
                |el| el.child(self.render_standard_update_banner(&p, cx)),
            )
            // Mandatory Blocking Update Modal (non-closable, occludes workspace & normal overlays)
            .when(self.updater_state.is_blocking_modal(), |el| {
                el.child(self.render_blocking_update_modal(&p, cx))
            })
            // Pin Tooltip Overlay
            .when(self.pin_hovered, |el| {
                let tooltip_text = if self.is_pinned {
                    "Unpin window"
                } else {
                    "Pin window to top"
                };
                el.child(
                    div()
                        .id("pin-tooltip-overlay")
                        .absolute()
                        .top(px(38.0))
                        .right(px(96.0))
                        .occlude()
                        .px_2()
                        .py_1()
                        .bg(p.bg_sheet)
                        .border_1()
                        .border_color(p.border)
                        .rounded(px(4.0))
                        .shadow_md()
                        .text_size(px(11.0))
                        .text_color(p.text_main)
                        .child(tooltip_text),
                )
            })
            // Scrollbar Drag Fullscreen Capture Overlay (Clean zero-leak dragging)
            .when(self.scrollbar_drag.is_some(), |el| {
                el.child(
                    div()
                        .id("scrollbar-drag-capture")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .cursor(gpui::CursorStyle::PointingHand)
                        .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            this.scrollbar_drag = None;
                            cx.notify();
                        }))
                        .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            this.scrollbar_drag = None;
                            cx.notify();
                        }))
                        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                            let Some(drag) = this.scrollbar_drag else { return };
                            let track_origin_y = f32::from(this.scroll_handle.bounds().origin.y);
                            let pointer_y_in_track = f32::from(event.position.y) - track_origin_y;
                            let travel = (drag.track_height - drag.thumb_height).max(0.0);
                            let new_thumb_top = (pointer_y_in_track - drag.pointer_offset_y).clamp(0.0, travel);
                            let progress = if travel > 0.0 { new_thumb_top / travel } else { 0.0 };
                            let scroll_y = progress * drag.max_scroll_y;
                            let mut offset = this.scroll_handle.offset();
                            offset.y = -px(scroll_y);
                            this.scroll_handle.set_offset(offset);
                            cx.notify();
                        }))
                )
            })
            .child(InputDispatcher {
                focus_handle: self.focus_handle.clone(),
                app_entity: cx.entity(),
            })
    }
}
