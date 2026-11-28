//! Keyboard event handling, shortcuts, and GPUI IME / EntityInputHandler implementation.

use gpui::prelude::*;
use gpui::*;
use std::ops::Range;

use crate::app::state::{RitepadApp, SplitPane};
use crate::engine::selection::{CrossBlockSelection, SelectionEndpoint};
use crate::engine::state::{visible_to_source_offset, BlockKind, DocumentKind};
use crate::engine::str_util::floor_char_boundary;
use crate::ui::chrome::{ActiveMenu, ActiveModal};

pub fn utf16_range_to_utf8(text: &str, range_utf16: Range<usize>) -> Range<usize> {
    let target_start = range_utf16.start.min(range_utf16.end);
    let target_end = range_utf16.end.max(range_utf16.start);
    let mut utf16_count = 0;
    let mut start_utf8 = text.len();
    let mut end_utf8 = text.len();

    for (byte_offset, ch) in text.char_indices() {
        if utf16_count >= target_start && start_utf8 == text.len() {
            start_utf8 = byte_offset;
        }
        if utf16_count >= target_end {
            end_utf8 = byte_offset;
            break;
        }
        utf16_count += ch.len_utf16();
    }
    if utf16_count < target_start {
        start_utf8 = text.len();
    }
    if utf16_count < target_end {
        end_utf8 = text.len();
    }
    let s = floor_char_boundary(text, start_utf8);
    let e = floor_char_boundary(text, end_utf8).max(s);
    s..e
}

pub fn utf8_range_to_utf16(text: &str, range_utf8: Range<usize>) -> Range<usize> {
    let from = floor_char_boundary(text, range_utf8.start);
    let to = floor_char_boundary(text, range_utf8.end).max(from);
    let start_utf16 = text[..from].encode_utf16().count();
    let end_utf16 = start_utf16 + text[from..to].encode_utf16().count();
    start_utf16..end_utf16
}

impl RitepadApp {
    fn is_input_blocked_by_overlay(&self) -> bool {
        self.active_modal != ActiveModal::None
            || self.active_menu != ActiveMenu::None
            || self.format_popup_open
    }

    fn is_search_input_focused(&self) -> bool {
        self.search_state.is_open && self.search_state.has_focus
    }

    fn active_ime_text_and_cursor(&self) -> Option<(String, usize)> {
        if self.is_input_blocked_by_overlay() {
            return None;
        }
        if self.is_search_input_focused() {
            return Some(if self.search_state.focus_replace {
                (self.search_state.replace_text.clone(), self.search_state.replace_cursor)
            } else {
                (self.search_state.query.clone(), self.search_state.query_cursor)
            });
        }
        let block = self.doc.active_block()?;
        if !self.doc.is_source_mode
            && let BlockKind::Table(ref table) = block.kind
            && let Some((row, col)) = self.doc.active_table_cell
        {
            let cell = table.get_cell(row, col).unwrap_or("").to_string();
            return Some((cell, self.doc.cursor_offset));
        }
        Some((block.title.visible_text(), self.doc.cursor_offset))
    }

    fn apply_ime_replacement(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        mark: bool,
        new_selected_utf16: Option<Range<usize>>,
        cx: &mut Context<Self>,
    ) {
        if self.is_input_blocked_by_overlay() {
            return;
        }
        let Some((buf_text, _)) = self.active_ime_text_and_cursor() else {
            return;
        };

        let prev_marked = self.ime_marked_range.take();
        let had_mark = prev_marked.is_some();
        let replace_utf8 = range_utf16
            .map(|r16| utf16_range_to_utf8(&buf_text, r16))
            .or(prev_marked);

        if replace_utf8.is_none() && text.is_empty() && !mark {
            return;
        }

        if self.is_search_input_focused() {
            let (target_str, cursor) = if self.search_state.focus_replace {
                (&mut self.search_state.replace_text, &mut self.search_state.replace_cursor)
            } else {
                (&mut self.search_state.query, &mut self.search_state.query_cursor)
            };

            let insert_start = if let Some(r8) = replace_utf8 {
                let s = floor_char_boundary(target_str, r8.start);
                let e = floor_char_boundary(target_str, r8.end).max(s);
                target_str.replace_range(s..e, text);
                s
            } else {
                let c = floor_char_boundary(target_str, *cursor);
                target_str.insert_str(c, text);
                c
            };
            let end_pos = insert_start + text.len();
            *cursor = if let Some(sel16) = new_selected_utf16 {
                let rel = utf16_range_to_utf8(text, sel16);
                insert_start + rel.end
            } else {
                end_pos
            };
            self.ime_marked_range = (mark && !text.is_empty()).then_some(insert_start..end_pos);
            if !self.search_state.focus_replace {
                self.search_state.active_match_index = 0;
                self.select_current_match();
            }
            self.cursor_blink_epoch = std::time::Instant::now();
            self.cursor_visible = true;
            cx.notify();
            return;
        }

        if !had_mark && (replace_utf8.is_some() || !text.is_empty()) {
            self.save_history_snapshot();
        }

        let is_table_cell = !self.doc.is_source_mode
            && self
                .doc
                .active_block()
                .is_some_and(|b| matches!(b.kind, BlockKind::Table(_)))
            && self.doc.active_table_cell.is_some();

        if let Some(r8) = replace_utf8 {
            let s = floor_char_boundary(&buf_text, r8.start);
            let e = floor_char_boundary(&buf_text, r8.end).max(s);
            if is_table_cell
                && let Some((row, col)) = self.doc.active_table_cell
                && let Some(block_arc) = self.doc.blocks.get_mut(self.doc.active_block_idx)
            {
                let block = std::sync::Arc::make_mut(block_arc);
                if let BlockKind::Table(ref mut table) = block.kind {
                    let mut cell = table.get_cell(row, col).unwrap_or("").to_string();
                    let cs = floor_char_boundary(&cell, s);
                    let ce = floor_char_boundary(&cell, e).max(cs);
                    cell.replace_range(cs..ce, text);
                    if let Some(cell_mut) = table.get_cell_mut(row, col) {
                        *cell_mut = cell;
                    }
                    let md = table.to_markdown();
                    block.title = crate::engine::inline::InlineTextTree::plain(&md);
                    self.doc.cursor_offset = cs + text.len();
                    self.doc.invalidate_word_count();
                }
            } else if let Some(block_arc) = self.doc.blocks.get_mut(self.doc.active_block_idx) {
                let block = std::sync::Arc::make_mut(block_arc);
                let desired_cursor = s + text.len();
                let res = block
                    .title
                    .replace_visible_range_with_cursor(s..e, text, Some(desired_cursor));
                let new_off = res.map_offset(desired_cursor);
                block.title = res.tree;
                self.doc.cursor_offset = new_off.min(block.title.visible_len());
                self.doc.invalidate_word_count();
                self.doc.update_json_state();
            }
            self.selection = None;
            let end_pos = s + text.len();
            if mark && !text.is_empty() {
                self.ime_marked_range = Some(s..end_pos);
            }
        } else if !text.is_empty() {
            self.delete_selection();
            let before_len = self.doc.cursor_offset;
            self.doc.insert_str(text);
            if mark {
                let end_pos = self.doc.cursor_offset;
                let start_pos = end_pos.saturating_sub(text.len()).min(before_len);
                if start_pos < end_pos {
                    self.ime_marked_range = Some(start_pos..end_pos);
                }
            }
        }

        self.cursor_blink_epoch = std::time::Instant::now();
        self.cursor_visible = true;
        self.pending_scroll_into_view = true;
        cx.notify();
    }
}

impl EntityInputHandler for RitepadApp {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let (target_str, _) = self.active_ime_text_and_cursor()?;
        let utf8_range = utf16_range_to_utf8(&target_str, range_utf16);
        actual_range.replace(utf8_range_to_utf16(&target_str, utf8_range.clone()));
        Some(target_str[utf8_range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (target_str, cursor) = self.active_ime_text_and_cursor()?;
        let safe_cursor = floor_char_boundary(&target_str, cursor);
        let utf16_offset = target_str[..safe_cursor].encode_utf16().count();
        Some(UTF16Selection {
            range: utf16_offset..utf16_offset,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        let (target_str, _) = self.active_ime_text_and_cursor()?;
        let r = self.ime_marked_range.as_ref()?;
        let s = floor_char_boundary(&target_str, r.start);
        let e = floor_char_boundary(&target_str, r.end).max(s);
        Some(utf8_range_to_utf16(&target_str, s..e))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.ime_marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_ime_replacement(range, text, false, None, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_ime_replacement(range, text, true, selected, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (target_str, _) = self.active_ime_text_and_cursor()?;
        let utf8_range = utf16_range_to_utf8(&target_str, range);
        if self.is_search_input_focused() {
            let layout_cell = if self.search_state.focus_replace {
                &self.search_replace_layout
            } else {
                &self.search_query_layout
            };
            return layout_cell
                .borrow()
                .as_ref()
                .and_then(|l| l.cursor_bounds(utf8_range.start));
        }

        let active_idx = self.doc.active_block_idx;
        if !self.doc.is_source_mode
            && let Some(block) = self.doc.blocks.get(active_idx)
            && matches!(block.kind, BlockKind::Table(_))
            && let Some((row, col)) = self.doc.active_table_cell
        {
            return self
                .table_cell_layouts
                .borrow()
                .get(&(block.id, row, col))
                .and_then(|cell| cell.borrow().as_ref().and_then(|l| l.cursor_bounds(utf8_range.start)));
        }

        let layout_offset = if self.mode == crate::ui::chrome::EditorMode::Split
            && self.doc.kind == DocumentKind::Markdown
            && self.split_active_pane == SplitPane::LeftSource
        {
            self.doc
                .blocks
                .get(active_idx)
                .map_or(utf8_range.start, |b| visible_to_source_offset(b, utf8_range.start))
        } else {
            utf8_range.start
        };

        self.active_pane_layouts()
            .get(active_idx)
            .and_then(|cell| cell.borrow().as_ref().and_then(|l| l.cursor_bounds(layout_offset)))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

pub struct InputDispatcher {
    pub focus_handle: FocusHandle,
    pub app_entity: Entity<RitepadApp>,
}

impl Element for InputDispatcher {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style {
            position: Position::Absolute,
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.focus_handle.is_focused(window) {
            let root_bounds = Bounds::new(point(px(0.0), px(0.0)), window.viewport_size());
            window.handle_input(
                &self.focus_handle,
                ElementInputHandler::new(root_bounds, self.app_entity.clone()),
                cx,
            );
        }
    }
}

impl IntoElement for InputDispatcher {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl RitepadApp {
    pub(crate) fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Mandatory critical/blocking update modal traps all keyboard input and cannot be dismissed via Escape.
        if self.updater_state.is_blocking_modal() {
            self.ime_marked_range = None;
            return;
        }

        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;

        // Modals trap all keyboard input with full keyboard navigation support
        if self.active_modal != ActiveModal::None {
            self.ime_marked_range = None;
            if key == "escape" {
                self.dismiss_modal();
                cx.notify();
                return;
            }
            match self.active_modal {
                ActiveModal::ConfirmCloseTab { tab_index } | ActiveModal::ConfirmCloseWindow { tab_index } => {
                    let is_window_close = matches!(self.active_modal, ActiveModal::ConfirmCloseWindow { .. });
                    match key {
                        "tab" if modifiers.shift => {
                            self.modal_selected_button = Some(
                                self.modal_selected_button.map_or(2, |idx| (idx + 2) % 3),
                            );
                        }
                        "tab" | "right" => {
                            self.modal_selected_button = Some(
                                self.modal_selected_button.map_or(0, |idx| (idx + 1) % 3),
                            );
                        }
                        "left" => {
                            self.modal_selected_button = Some(
                                self.modal_selected_button.map_or(2, |idx| (idx + 2) % 3),
                            );
                        }
                        "enter" => match self.modal_selected_button.unwrap_or(0) {
                            0 => self.confirm_close_save(tab_index, is_window_close, window, cx),
                            1 => self.confirm_close_dont_save(tab_index, is_window_close, window, cx),
                            _ => self.dismiss_modal(),
                        },
                        _ => {}
                    }
                }
                ActiveModal::FontSize => match key {
                    "left" | "down" | "-" if self.source_font_size > 10.0 => {
                        self.source_font_size -= 1.0;
                        self.save_app_settings();
                    }
                    "right" | "up" | "=" if self.source_font_size < 36.0 => {
                        self.source_font_size += 1.0;
                        self.save_app_settings();
                    }
                    "enter" => self.dismiss_modal(),
                    _ => {}
                },
                ActiveModal::DefaultApps => {
                    if key == "enter" {
                        self.dismiss_modal();
                    }
                }
                ActiveModal::About | ActiveModal::Help => {
                    let delta_y: Option<f32> = match key {
                        "enter" => {
                            self.dismiss_modal();
                            None
                        }
                        "down" => Some(-48.0),
                        "up" => Some(48.0),
                        "pagedown" => Some(-220.0),
                        "pageup" => Some(220.0),
                        "home" => {
                            self.about_scroll_handle.set_offset(point(px(0.0), px(0.0)));
                            None
                        }
                        "end" => {
                            let max_offset_y = self.about_scroll_handle.max_offset().y.max(px(0.0));
                            self.about_scroll_handle.set_offset(point(px(0.0), -max_offset_y));
                            None
                        }
                        _ => None,
                    };
                    if let Some(delta) = delta_y {
                        let mut offset = self.about_scroll_handle.offset();
                        offset.y += px(delta);
                        let max_offset_y = self.about_scroll_handle.max_offset().y.max(px(0.0));
                        offset.y = offset.y.min(px(0.0)).max(-max_offset_y);
                        self.about_scroll_handle.set_offset(offset);
                    }
                }
                ActiveModal::None => {}
            }
            cx.notify();
            return;
        }

        // Open dropdown menus trap keyboard input and allow arrow / Enter / Esc navigation
        if self.active_menu != ActiveMenu::None {
            self.ime_marked_range = None;
            match key {
                "escape" => {
                    self.active_menu = ActiveMenu::None;
                    self.menu_selected_index = None;
                }
                "left" => {
                    self.active_menu = match self.active_menu {
                        ActiveMenu::File => ActiveMenu::Settings,
                        ActiveMenu::Edit => ActiveMenu::File,
                        ActiveMenu::Settings => ActiveMenu::Edit,
                        other => other,
                    };
                    self.menu_selected_index = Some(0);
                }
                "right" => {
                    self.active_menu = match self.active_menu {
                        ActiveMenu::File => ActiveMenu::Edit,
                        ActiveMenu::Edit => ActiveMenu::Settings,
                        ActiveMenu::Settings => ActiveMenu::File,
                        other => other,
                    };
                    self.menu_selected_index = Some(0);
                }
                "down" | "up" => {
                    let (_, items) = self.menu_items_for(self.active_menu);
                    let selectable: Vec<usize> = items
                        .iter()
                        .enumerate()
                        .filter_map(|(i, (label, _, _))| (label != "---").then_some(i))
                        .collect();
                    if !selectable.is_empty() {
                        let next_pos = match self
                            .menu_selected_index
                            .and_then(|cur| selectable.iter().position(|&idx| idx == cur))
                        {
                            Some(pos) if key == "down" => (pos + 1) % selectable.len(),
                            Some(pos) => (pos + selectable.len() - 1) % selectable.len(),
                            None if key == "down" => 0,
                            None => selectable.len() - 1,
                        };
                        self.menu_selected_index = Some(selectable[next_pos]);
                    }
                }
                "enter" => {
                    let (_, items) = self.menu_items_for(self.active_menu);
                    let target_idx = self.menu_selected_index.or_else(|| {
                        items.iter().position(|(label, _, _)| label != "---")
                    });
                    if let Some(idx) = target_idx
                        && let Some((label, _, action)) = items.into_iter().nth(idx)
                        && label != "---"
                    {
                        self.menu_selected_index = None;
                        action(self, cx);
                        return;
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.search_state.is_open && self.search_state.has_focus {
            if key == "escape" {
                self.ime_marked_range = None;
                self.search_state.close();
                self.search_hovered_tooltip = None;
                self.selection = None;
                cx.notify();
                return;
            }

            // Alt shortcuts inside search
            if modifiers.alt {
                match key {
                    "c" => {
                        self.search_state.match_case = !self.search_state.match_case;
                        self.search_state.active_match_index = 0;
                        self.select_current_match();
                        self.save_app_settings();
                        cx.notify();
                        return;
                    }
                    "w" => {
                        self.search_state.whole_word = !self.search_state.whole_word;
                        self.search_state.active_match_index = 0;
                        self.select_current_match();
                        self.save_app_settings();
                        cx.notify();
                        return;
                    }
                    "r" => {
                        self.search_state.is_regex = !self.search_state.is_regex;
                        self.search_state.active_match_index = 0;
                        self.select_current_match();
                        self.save_app_settings();
                        cx.notify();
                        return;
                    }
                    _ => {}
                }
            }

            // Ctrl / Cmd shortcuts inside search (trap everything cleanly without leaking to document)
            if modifiers.secondary() {
                match key {
                    "f" => {
                        self.search_state.focus_replace = false;
                        cx.notify();
                    }
                    "h" => {
                        self.search_state.toggle_replace();
                        self.select_current_match();
                        cx.notify();
                    }
                    "c" => {
                        let text = if self.search_state.focus_replace {
                            &self.search_state.replace_text
                        } else {
                            &self.search_state.query
                        };
                        if !text.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        }
                    }
                    "x" => {
                        let text = if self.search_state.focus_replace {
                            let val = std::mem::take(&mut self.search_state.replace_text);
                            self.search_state.replace_cursor = 0;
                            val
                        } else {
                            let val = std::mem::take(&mut self.search_state.query);
                            self.search_state.query_cursor = 0;
                            self.selection = None;
                            val
                        };
                        if !text.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }
                        cx.notify();
                    }
                    "v" => {
                        if let Some(item) = cx.read_from_clipboard()
                            && let Some(text) = item.text()
                        {
                            let single = text.split(['\r', '\n']).find(|l| !l.is_empty()).unwrap_or("").to_string();
                            if self.search_state.focus_replace {
                                self.search_state.insert_replace_text(&single);
                            } else {
                                self.search_state.insert_query_text(&single);
                                self.select_current_match();
                            }
                            self.cursor_blink_epoch = std::time::Instant::now();
                            self.cursor_visible = true;
                            cx.notify();
                        }
                    }
                    "a" => {
                        if self.search_state.focus_replace {
                            self.search_state.replace_cursor = self.search_state.replace_text.len();
                        } else {
                            self.search_state.query_cursor = self.search_state.query.len();
                        }
                        self.cursor_blink_epoch = std::time::Instant::now();
                        self.cursor_visible = true;
                        cx.notify();
                    }
                    "left" => {
                        self.search_state.move_cursor_word_left();
                        self.cursor_blink_epoch = std::time::Instant::now();
                        self.cursor_visible = true;
                        cx.notify();
                    }
                    "right" => {
                        self.search_state.move_cursor_word_right();
                        self.cursor_blink_epoch = std::time::Instant::now();
                        self.cursor_visible = true;
                        cx.notify();
                    }
                    "backspace" => {
                        if self.search_state.focus_replace {
                            self.search_state.replace_text.clear();
                            self.search_state.replace_cursor = 0;
                        } else {
                            self.search_state.query.clear();
                            self.search_state.query_cursor = 0;
                            self.selection = None;
                        }
                        self.cursor_blink_epoch = std::time::Instant::now();
                        self.cursor_visible = true;
                        cx.notify();
                    }
                    _ => {}
                }
                return;
            }

            match key {
                "enter" => {
                    if self.search_state.focus_replace && (modifiers.alt || modifiers.shift) {
                        self.execute_replace(cx);
                    } else if modifiers.shift {
                        self.prev_search_match();
                        cx.notify();
                    } else {
                        self.next_search_match();
                        cx.notify();
                    }
                    return;
                }
                "tab" => {
                    if self.search_state.is_replace_open {
                        self.search_state.focus_replace = !self.search_state.focus_replace;
                        cx.notify();
                    }
                    return;
                }
                "up" => {
                    self.prev_search_match();
                    cx.notify();
                    return;
                }
                "down" => {
                    self.next_search_match();
                    cx.notify();
                    return;
                }
                "left" => {
                    self.search_state.move_cursor_left();
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                "right" => {
                    self.search_state.move_cursor_right();
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                "home" => {
                    self.search_state.move_cursor_home();
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                "end" => {
                    self.search_state.move_cursor_end();
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                "backspace" => {
                    if self.search_state.focus_replace {
                        self.search_state.delete_backward_replace();
                    } else {
                        self.search_state.delete_backward_query();
                        self.select_current_match();
                    }
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                "delete" => {
                    if self.search_state.focus_replace {
                        self.search_state.delete_forward_replace();
                    } else {
                        self.search_state.delete_forward_query();
                        self.select_current_match();
                    }
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                _ => return,
            }
        }

        if key == "escape" {
            self.ime_marked_range = None;
            if self.search_state.is_open {
                self.search_state.close();
                self.search_hovered_tooltip = None;
                self.selection = None;
                cx.notify();
                return;
            }
            if self.format_popup_open {
                self.format_popup_open = false;
                cx.notify();
                return;
            }
            if self.selection.is_some() {
                self.selection = None;
                cx.notify();
            }
            return;
        }

        // Global shortcuts (Ctrl on Windows/Linux, Cmd on macOS)
        if modifiers.secondary() {
            self.ime_marked_range = None;
            match key {
                "left" | "right" => {
                    let has_shift = modifiers.shift;
                    let nav_anchor = if has_shift {
                        self.selection.map_or(
                            SelectionEndpoint {
                                block_idx: self.doc.active_block_idx,
                                offset: self.doc.cursor_offset,
                            },
                            |s| s.anchor,
                        )
                    } else {
                        SelectionEndpoint { block_idx: 0, offset: 0 }
                    };
                    self.preferred_x = None;
                    if key == "left" {
                        self.doc.move_word_left();
                    } else {
                        self.doc.move_word_right();
                    }
                    self.doc.normalize_active_block_if_cursor_outside();
                    if has_shift {
                        let focus = SelectionEndpoint {
                            block_idx: self.doc.active_block_idx,
                            offset: self.doc.cursor_offset,
                        };
                        self.selection = Some(CrossBlockSelection::new(nav_anchor, focus));
                    } else {
                        self.selection = None;
                    }
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    self.pending_scroll_into_view = true;
                    self.ensure_cursor_visible();
                    cx.notify();
                    return;
                }
                "backspace" => {
                    self.save_history_snapshot();
                    if !self.delete_selection() {
                        self.doc.delete_word_backward();
                    }
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    self.pending_scroll_into_view = true;
                    cx.notify();
                    return;
                }
                "delete" => {
                    self.save_history_snapshot();
                    if !self.delete_selection() {
                        self.doc.delete_word_forward();
                    }
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    self.pending_scroll_into_view = true;
                    cx.notify();
                    return;
                }
                "z" => {
                    if modifiers.shift {
                        self.redo(cx);
                    } else {
                        self.undo(cx);
                    }
                    return;
                }
                "y" => {
                    self.redo(cx);
                    return;
                }
                "a" => {
                    self.select_all(cx);
                    return;
                }
                "c" => {
                    // Copy exact selected text, or fallback to active block
                    if let Some(text) = self.selected_text() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    } else if let Some(block) = self.doc.active_block() {
                        let text = if self.doc.kind == DocumentKind::Markdown {
                            block.to_markdown()
                        } else {
                            block.title.visible_text()
                        };
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                    return;
                }
                "x" => {
                    // Cut exact selected text
                    if let Some(text) = self.selected_text() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        self.save_history_snapshot();
                        self.delete_selection();
                        cx.notify();
                    }
                    return;
                }
                "t" => {
                    if modifiers.shift {
                        self.new_document_tab(DocumentKind::PlainText);
                    } else {
                        self.new_tab();
                    }
                    cx.notify();
                    return;
                }
                "w" => {
                    let active_idx = self.tab_manager.active_tab_index;
                    self.request_close_tab(active_idx, cx);
                    return;
                }
                "tab" => {
                    self.cycle_tab(!modifiers.shift);
                    cx.notify();
                    return;
                }
                "f" => {
                    if modifiers.shift && self.doc.kind == DocumentKind::Json {
                        self.save_history_snapshot();
                        if let Err(e) = self.doc.format_json_document() {
                            self.status_message = Some(e);
                        } else {
                            self.status_message = Some("Formatted JSON".into());
                        }
                    } else {
                        if let Some(selected) = self.selected_text()
                            && !selected.is_empty()
                            && !selected.contains('\n')
                        {
                            self.search_state.query = selected;
                        }
                        self.search_state.open_find();
                        self.search_state.active_match_index = 0;
                        self.select_current_match();
                    }
                    cx.notify();
                    return;
                }
                "h" => {
                    if let Some(selected) = self.selected_text()
                        && !selected.is_empty()
                        && !selected.contains('\n')
                    {
                        self.search_state.query = selected;
                    }
                    self.search_state.open_replace();
                    self.search_state.active_match_index = 0;
                    self.select_current_match();
                    cx.notify();
                    return;
                }
                "k" => {
                    self.save_history_snapshot();
                    if let Some(ref sel) = self.selection {
                        let selected_text = self.selected_text().unwrap_or_default();
                        let link_md = format!("[{}](https://)", selected_text);
                        self.doc.delete_selection(*sel);
                        self.doc.insert_str(&link_md);
                        self.selection = None;
                    } else {
                        let link_md = "[link](https://)";
                        self.doc.insert_str(link_md);
                    }
                    self.cursor_blink_epoch = std::time::Instant::now();
                    self.cursor_visible = true;
                    cx.notify();
                    return;
                }
                "v" => {
                    // Paste from clipboard
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                    {
                        self.save_history_snapshot();
                        let trimmed = text.trim();
                        if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                            && let Some(selected) = self.selected_text()
                            && !selected.is_empty()
                        {
                            let link_md = format!("[{}]({})", selected, trimmed);
                            if let Some(ref sel) = self.selection {
                                self.doc.delete_selection(*sel);
                            }
                            self.doc.insert_str(&link_md);
                            self.selection = None;
                        } else {
                            self.delete_selection();
                            self.doc.paste_str(&text);
                            self.cached_block_heights.borrow_mut().clear();
                            self.split_rendered_heights.borrow_mut().clear();
                        }
                        cx.notify();
                    }
                    return;
                }
                "n" => {
                    if modifiers.shift {
                        self.new_document_tab(DocumentKind::Markdown);
                    } else {
                        self.new_document_tab(DocumentKind::PlainText);
                    }
                    cx.notify();
                    return;
                }
                "o" => {
                    self.open_file_dialog(cx);
                    return;
                }
                "s" => {
                    if modifiers.shift {
                        self.save_file_as_dialog(cx);
                    } else {
                        self.save_file_dialog(cx);
                    }
                    return;
                }
                _ => {}
            }
            return;
        }

        // Alt+A: Select All
        if modifiers.alt && key == "a" {
            self.select_all(cx);
            return;
        }

        let has_shift = modifiers.shift;
        let nav_anchor = if has_shift {
            self.selection.map_or(
                SelectionEndpoint {
                    block_idx: self.doc.active_block_idx,
                    offset: self.doc.cursor_offset,
                },
                |s| s.anchor,
            )
        } else {
            SelectionEndpoint { block_idx: 0, offset: 0 }
        };

        match key {
            "backspace" => {
                self.save_history_snapshot();
                if !self.delete_selection() {
                    self.doc.backspace();
                }
                cx.notify();
            }
            "delete" => {
                self.save_history_snapshot();
                if !self.delete_selection() {
                    self.doc.delete();
                }
                cx.notify();
            }
            "enter" => {
                self.save_history_snapshot();
                self.delete_selection();
                let is_code = self.doc.active_block().is_some_and(|b| matches!(b.kind, BlockKind::CodeBlock { .. }));
                if modifiers.shift && is_code {
                    self.doc.insert_str("\n");
                } else {
                    self.doc.split_at_cursor();
                }
                cx.notify();
            }
            "tab" => {
                let is_table = self.doc.active_block().is_some_and(|b| matches!(b.kind, BlockKind::Table(..)));
                if is_table && !self.doc.is_source_mode {
                    self.save_history_snapshot();
                    if modifiers.shift {
                        self.doc.table_prev_cell();
                    } else {
                        self.doc.table_next_cell();
                    }
                    cx.notify();
                    return;
                }
                if !self.doc.is_source_mode && self.doc.kind == DocumentKind::Markdown {
                    let handled = if modifiers.shift {
                        self.doc.outdent_active_block()
                    } else {
                        self.doc.indent_active_block()
                    };
                    if handled {
                        self.save_history_snapshot();
                        self.cursor_blink_epoch = std::time::Instant::now();
                        self.cursor_visible = true;
                        self.pending_scroll_into_view = true;
                        cx.notify();
                        return;
                    }
                }
                self.save_history_snapshot();
                self.delete_selection();
                let indent = if self.doc.kind == DocumentKind::Json { "  " } else { "    " };
                self.doc.insert_str(indent);
                cx.notify();
            }
            "left" => {
                self.preferred_x = None;
                self.doc.move_left();
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "right" => {
                self.preferred_x = None;
                self.doc.move_right();
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "up" => {
                self.move_cursor_up();
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "down" => {
                self.move_cursor_down();
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "home" => {
                self.preferred_x = None;
                self.doc.move_home();
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "end" => {
                self.preferred_x = None;
                self.doc.move_end();
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "pageup" => {
                self.move_cursor_by_page(-1);
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            "pagedown" => {
                self.move_cursor_by_page(1);
                self.doc.normalize_active_block_if_cursor_outside();
                cx.notify();
            }
            _ => return,
        }

        self.ime_marked_range = None;

        if has_shift && matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
            let focus = SelectionEndpoint {
                block_idx: self.doc.active_block_idx,
                offset: self.doc.cursor_offset,
            };
            self.selection = Some(CrossBlockSelection::new(nav_anchor, focus));
        } else if matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
            self.selection = None;
        }

        self.cursor_blink_epoch = std::time::Instant::now();
        self.cursor_visible = true;
        self.pending_scroll_into_view = true;
        self.ensure_cursor_visible();
    }
}
