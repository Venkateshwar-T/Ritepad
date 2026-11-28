//! Action handlers: file operations, tab management, history, and search mutations.

use gpui::prelude::*;
use gpui::*;

use crate::app::state::{PendingCloseTarget, RitepadApp};
use crate::engine::document::Document;
use crate::engine::selection::{CrossBlockSelection, SelectionEndpoint};
use crate::engine::state::DocumentKind;
use crate::ui::chrome::{ActiveMenu, ActiveModal, EditorMode};

impl RitepadApp {
    /// Flushes active working buffer state into `tab_manager` before tab switches or creation.
    pub(crate) fn sync_active_tab_to_manager(&mut self) {
        let active_idx = self.tab_manager.active_tab_index;
        if let Some(current_tab) = self.tab_manager.tabs.get_mut(active_idx) {
            current_tab.doc = self.doc.clone();
            current_tab.history = self.history.clone();
            current_tab.file_path = self.current_file.clone();
            current_tab.editor_mode = self.mode;
            current_tab.block_layouts = self.block_layouts.clone();
            current_tab.split_rendered_layouts = self.split_rendered_layouts.clone();
        }
    }

    /// Loads the currently active tab from `tab_manager` into `RitepadApp` working fields and resets transient UI state.
    pub(crate) fn load_active_tab_from_manager(&mut self, clear_status: bool) {
        let new_tab = self.tab_manager.active_tab();
        self.doc = new_tab.doc.clone();
        self.history = new_tab.history.clone();
        self.current_file = new_tab.file_path.clone();
        self.block_layouts = new_tab.block_layouts.clone();
        self.split_rendered_layouts = new_tab.split_rendered_layouts.clone();
        self.mode = if self.doc.kind == DocumentKind::Markdown {
            if self.doc.is_source_mode {
                EditorMode::Source
            } else if new_tab.editor_mode == EditorMode::Split {
                EditorMode::Split
            } else {
                EditorMode::Rendered
            }
        } else {
            EditorMode::Rendered
        };
        self.selection = None;
        self.active_menu = ActiveMenu::None;
        self.format_popup_open = false;
        self.search_state.active_table_match = None;
        self.cached_block_heights.borrow_mut().clear();
        self.split_rendered_heights.borrow_mut().clear();
        self.json_lines_cache.borrow_mut().take();
        self.invalidate_table_layouts();
        if clear_status {
            self.status_message = None;
        }
    }

    pub fn switch_tab(&mut self, index: usize) {
        self.sync_active_tab_to_manager();
        self.tab_manager.switch_tab(index);
        self.load_active_tab_from_manager(true);
    }

    pub fn new_tab(&mut self) {
        self.sync_active_tab_to_manager();
        self.tab_manager.new_tab();
        self.load_active_tab_from_manager(true);
    }

    /// Opens a fresh untitled tab of `kind` without disturbing unsaved edits in existing tabs.
    pub fn new_document_tab(&mut self, kind: DocumentKind) {
        self.sync_active_tab_to_manager();
        let default_mode: EditorMode = self.settings.default_editor_mode.into();
        let doc = match kind {
            DocumentKind::Markdown => {
                let mut md = Document::new_markdown("");
                if default_mode == EditorMode::Source {
                    md.switch_to_source_mode();
                }
                md
            }
            DocumentKind::PlainText => Document::new_plain_text(""),
            DocumentKind::Json => Document::new_json("{}"),
            DocumentKind::Code(lang) => Document::new_code("", lang),
        };
        let tab_idx = self.tab_manager.open_tab("Untitled".into(), None, doc);
        if kind == DocumentKind::Markdown && default_mode == EditorMode::Split {
            self.tab_manager.tabs[tab_idx].editor_mode = EditorMode::Split;
        }
        self.load_active_tab_from_manager(false);
        self.status_message = Some(format!("New {} tab", kind.display_name()));
    }

    pub fn close_tab(&mut self, index: usize) {
        self.tab_manager.close_tab(index);
        self.load_active_tab_from_manager(true);
    }

    /// Requests closing a tab, showing an unsaved warning popup if the tab is dirty.
    pub fn request_close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.sync_active_tab_to_manager();
        if let Some(tab) = self.tab_manager.tabs.get(index)
            && tab.is_dirty
        {
            self.switch_tab(index);
            self.skipped_close_tab_ids.clear();
            self.modal_selected_button = None;
            self.active_modal = ActiveModal::ConfirmCloseTab { tab_index: index };
            cx.notify();
            return;
        }
        self.close_tab(index);
        cx.notify();
    }

    /// Requests closing the window, prompting to save if any tab is dirty.
    pub fn request_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_window_should_close(window, cx) {
            window.remove_window();
        }
    }

    /// Intercepts window close requests, returning whether close is allowed.
    /// If any open tab has unsaved modifications, cancels close and shows the confirmation dialog.
    pub fn on_window_should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.persist_window_bounds(window);
        self.save_app_settings();
        self.sync_active_tab_to_manager();
        self.skipped_close_tab_ids.clear();

        if let Some(dirty_idx) = self.tab_manager.next_dirty_tab_excluding(&self.skipped_close_tab_ids) {
            self.switch_tab(dirty_idx);
            self.modal_selected_button = None;
            self.active_modal = ActiveModal::ConfirmCloseWindow { tab_index: dirty_idx };
            cx.notify();
            return false;
        }

        true
    }

    pub(crate) fn confirm_close_save(
        &mut self,
        tab_index: usize,
        is_window_close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_tab_id = self.tab_manager.tabs.get(tab_index).map(|t| t.id);
        match self.try_save_current_file() {
            Ok(true) => {
                self.active_modal = ActiveModal::None;
                self.modal_selected_button = None;
                if is_window_close {
                    if let Some(next_dirty) = self
                        .tab_manager
                        .next_dirty_tab_excluding(&self.skipped_close_tab_ids)
                    {
                        self.switch_tab(next_dirty);
                        self.active_modal = ActiveModal::ConfirmCloseWindow { tab_index: next_dirty };
                        cx.notify();
                    } else {
                        self.skipped_close_tab_ids.clear();
                        window.remove_window();
                    }
                } else {
                    self.close_tab(tab_index);
                    cx.notify();
                }
            }
            Ok(false) => {
                self.active_modal = ActiveModal::None;
                self.modal_selected_button = None;
                self.pending_close = Some(if is_window_close {
                    crate::app::state::PendingCloseTarget::Window
                } else if let Some(tab_id) = target_tab_id {
                    crate::app::state::PendingCloseTarget::Tab { tab_id }
                } else {
                    return;
                });
                self.pending_close_window_handle = Some(window.window_handle());
                self.save_file_as_dialog(cx);
            }
            Err(_) => {
                self.active_modal = ActiveModal::None;
                self.modal_selected_button = None;
                self.skipped_close_tab_ids.clear();
                cx.notify();
            }
        }
    }

    pub(crate) fn confirm_close_dont_save(
        &mut self,
        tab_index: usize,
        is_window_close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if is_window_close {
            if let Some(tab) = self.tab_manager.tabs.get(tab_index)
                && !self.skipped_close_tab_ids.contains(&tab.id)
            {
                self.skipped_close_tab_ids.push(tab.id);
            }
            if let Some(next_dirty) = self
                .tab_manager
                .next_dirty_tab_excluding(&self.skipped_close_tab_ids)
            {
                self.switch_tab(next_dirty);
                self.modal_selected_button = None;
                self.active_modal = ActiveModal::ConfirmCloseWindow { tab_index: next_dirty };
                cx.notify();
            } else {
                self.dismiss_modal();
                window.remove_window();
            }
        } else {
            self.dismiss_modal();
            self.close_tab(tab_index);
            cx.notify();
        }
    }

    pub fn cycle_tab(&mut self, forward: bool) {
        self.sync_active_tab_to_manager();
        self.tab_manager.cycle_tab(forward);
        self.load_active_tab_from_manager(true);
    }

    /// Captures a point-in-time snapshot of the current document before an edit.
    pub fn save_history_snapshot(&mut self) {
        let snapshot = self.doc.snapshot(self.selection);
        self.history.push_snapshot(snapshot);
        if let Some(tab) = self.tab_manager.tabs.get_mut(self.tab_manager.active_tab_index) {
            tab.is_dirty = true;
        }
    }

    /// Undoes the last edit and restores preceding document state while keeping `mode` synchronized with `doc.is_source_mode`.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let current = self.doc.snapshot(self.selection);
        if let Some(prev) = self.history.undo(current) {
            self.selection = self.doc.restore_snapshot(prev);
            self.search_state.active_table_match = None;
            if let Some(tab) = self.tab_manager.tabs.get_mut(self.tab_manager.active_tab_index) {
                tab.is_dirty = true;
            }
            self.block_layouts.clear();
            self.split_rendered_layouts.clear();
            self.cached_block_heights.borrow_mut().clear();
            self.split_rendered_heights.borrow_mut().clear();
            self.json_lines_cache.borrow_mut().take();
            self.invalidate_table_layouts();
            self.status_message = Some("Undo".into());
            cx.notify();
        }
    }

    /// Redoes the last undone edit while keeping `mode` synchronized with `doc.is_source_mode`.
    pub fn redo(&mut self, cx: &mut Context<Self>) {
        let current = self.doc.snapshot(self.selection);
        if let Some(next) = self.history.redo(current) {
            self.selection = self.doc.restore_snapshot(next);
            self.search_state.active_table_match = None;
            if let Some(tab) = self.tab_manager.tabs.get_mut(self.tab_manager.active_tab_index) {
                tab.is_dirty = true;
            }
            self.block_layouts.clear();
            self.split_rendered_layouts.clear();
            self.cached_block_heights.borrow_mut().clear();
            self.split_rendered_heights.borrow_mut().clear();
            self.json_lines_cache.borrow_mut().take();
            self.invalidate_table_layouts();
            self.status_message = Some("Redo".into());
            cx.notify();
        }
    }

    pub fn select_current_match(&mut self) {
        let matches = self.search_state.find_matches_in_document(&self.doc);
        if matches.is_empty() {
            self.selection = None;
            self.search_state.active_table_match = None;
            return;
        }
        let idx = self.search_state.active_match_index.min(matches.len() - 1);
        let m = matches[idx].clone();
        if let Some((row, col)) = m.table_cell {
            self.selection = None;
            self.doc.set_active_table_cell(m.block_idx, row, col);
            self.doc.cursor_offset = m.range.end;
            self.search_state.active_table_match = Some((m.block_idx, row, col, m.range));
        } else {
            self.search_state.active_table_match = None;
            let anchor = SelectionEndpoint {
                block_idx: m.block_idx,
                offset: m.range.start,
            };
            let focus = SelectionEndpoint {
                block_idx: m.block_idx,
                offset: m.range.end,
            };
            self.selection = Some(CrossBlockSelection::new(anchor, focus));
            self.doc.set_cursor(m.block_idx, m.range.end);
        }
        self.pending_scroll_into_view = true;
    }

    pub fn next_search_match(&mut self) {
        let matches = self.search_state.find_matches_in_document(&self.doc);
        let count = matches.len();
        if count > 0 {
            self.search_state.next_match(count);
            self.select_current_match();
        }
    }

    pub fn prev_search_match(&mut self) {
        let matches = self.search_state.find_matches_in_document(&self.doc);
        let count = matches.len();
        if count > 0 {
            self.search_state.prev_match(count);
            self.select_current_match();
        }
    }

    pub fn execute_replace(&mut self, cx: &mut Context<Self>) {
        if self.search_state.find_matches_in_document(&self.doc).is_empty() {
            self.status_message = Some("No matches to replace".into());
            cx.notify();
            return;
        }
        self.save_history_snapshot();
        if self.search_state.replace_current_in_document(&mut self.doc) {
            self.select_current_match();
            self.status_message = Some("Replaced 1 match".into());
        }
        cx.notify();
    }

    pub fn execute_replace_all(&mut self, cx: &mut Context<Self>) {
        if self.search_state.find_matches_in_document(&self.doc).is_empty() {
            self.status_message = Some("Replaced 0 matches".into());
            cx.notify();
            return;
        }
        self.save_history_snapshot();
        let count = self.search_state.replace_all_in_document(&mut self.doc);
        self.select_current_match();
        self.status_message = Some(format!("Replaced {} matches", count));
        cx.notify();
    }

    pub fn load_document_from_path(
        path: &std::path::Path,
        preferred_mode: EditorMode,
    ) -> std::io::Result<Document> {
        let content = crate::engine::io::read_file_content(path)?;
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let lang = crate::engine::code_highlight::CodeLanguage::from_extension(&ext);
        let doc = if ext == "json" {
            Document::new_json(&content)
        } else if ext == "txt" {
            Document::new_plain_text(&content)
        } else if ext == "md" || ext == "markdown" {
            let mut doc = Document::new_markdown(&content);
            if preferred_mode == EditorMode::Source {
                doc.switch_to_source_mode();
            }
            doc
        } else if lang != crate::engine::code_highlight::CodeLanguage::Other {
            Document::new_code(&content, lang)
        } else {
            Document::new_plain_text(&content)
        };
        Ok(doc)
    }

    /// Opens a file passed via CLI arguments or OS Finder/Explorer events during or after startup.
    pub fn open_url_or_path(&mut self, raw: &str, cx: &mut Context<Self>) {
        if let Some(path) = decode_open_target(raw) {
            self.open_path_on_startup(path, cx);
        }
    }

    /// Opens a file passed via CLI arguments during application startup.
    pub fn open_path_on_startup(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let preferred_mode = self.mode;
        match Self::load_document_from_path(&path, preferred_mode) {
            Ok(doc) => {
                let title = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Untitled".to_string());
                let resolved_mode = if doc.kind == DocumentKind::Markdown {
                    if doc.is_source_mode {
                        EditorMode::Source
                    } else if preferred_mode == EditorMode::Split {
                        EditorMode::Split
                    } else {
                        EditorMode::Rendered
                    }
                } else {
                    EditorMode::Rendered
                };
                if self.tab_manager.tabs.len() == 1
                    && self.current_file.is_none()
                    && self.doc.is_empty()
                    && !self.tab_manager.active_tab().is_dirty
                {
                    let tab = self.tab_manager.active_tab_mut();
                    tab.doc = doc;
                    tab.title = title;
                    tab.file_path = Some(path.clone());
                    tab.editor_mode = resolved_mode;
                } else {
                    self.sync_active_tab_to_manager();
                    let tab_idx = self.tab_manager.open_tab(title, Some(path.clone()), doc);
                    self.tab_manager.tabs[tab_idx].editor_mode = resolved_mode;
                }
                self.load_active_tab_from_manager(false);
                self.status_message = Some(format!("Opened {}", path.display()));
                cx.notify();
            }
            Err(e) => {
                self.status_message = Some(format!("Error opening {}: {}", path.display(), e));
            }
        }
    }

    pub(crate) fn open_file_dialog(&mut self, cx: &mut Context<Self>) {
        self.active_menu = ActiveMenu::None;
        cx.notify();
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter("All Supported Files", &[
                "md", "markdown", "txt", "json", "rs", "py", "java", "cpp", "c", "h", "hpp",
                "js", "ts", "jsx", "tsx", "go", "cs", "html", "css", "sh", "sql",
            ])
            .add_filter("Markdown Files", &["md", "markdown"])
            .add_filter("Text Files", &["txt"])
            .add_filter("JSON Files", &["json"])
            .add_filter("Source Code Files", &[
                "rs", "py", "java", "cpp", "c", "h", "hpp", "js", "ts", "jsx", "tsx", "go",
                "cs", "html", "css", "sh", "sql",
            ])
            .add_filter("All Files", &["*"]);

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(file_handle) = dialog.pick_file().await {
                let path = file_handle.path().to_path_buf();
                let read_path = path.clone();
                let preferred_mode = this
                    .read_with(cx, |this, _| this.mode)
                    .unwrap_or(EditorMode::Rendered);
                let parse_result = cx
                    .background_executor()
                    .spawn(async move { Self::load_document_from_path(&read_path, preferred_mode) })
                    .await;

                let _ = this.update(cx, |this, cx| {
                    match parse_result {
                        Ok(doc) => {
                            this.sync_active_tab_to_manager();
                            let title = path
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Untitled".to_string());
                            this.tab_manager.open_tab(title, Some(path.clone()), doc);
                            this.load_active_tab_from_manager(false);
                            this.status_message = Some(format!("Opened {}", path.display()));
                        }
                        Err(e) => {
                            this.status_message = Some(format!("Error opening file: {}", e));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Synchronously writes `current_file` if present, returning `Ok(true)` if written,
    /// `Ok(false)` if untitled (needs Save As dialog), or `Err(msg)` if disk write failed.
    pub(crate) fn try_save_current_file(&mut self) -> Result<bool, String> {
        let Some(current) = self.current_file.clone() else {
            return Ok(false);
        };
        let content = self.doc.to_markdown();
        match crate::engine::io::write_file_atomic(&current, &content) {
            Ok(()) => {
                self.status_message = Some(format!("Saved {}", current.display()));
                if let Some(tab) = self.tab_manager.tabs.get_mut(self.tab_manager.active_tab_index) {
                    tab.is_dirty = false;
                }
                Ok(true)
            }
            Err(e) => {
                let msg = format!("Error saving file: {}", e);
                self.status_message = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub(crate) fn save_file_dialog(&mut self, cx: &mut Context<Self>) {
        match self.try_save_current_file() {
            Ok(true) | Err(_) => {
                self.active_menu = ActiveMenu::None;
                cx.notify();
            }
            Ok(false) => {
                self.save_file_as_dialog(cx);
            }
        }
    }

    pub(crate) fn save_file_as_dialog(&mut self, cx: &mut Context<Self>) {
        self.active_menu = ActiveMenu::None;
        cx.notify();
        let target_tab_id = self.tab_manager.active_tab().id;
        let doc_kind = self.doc.kind;
        let mut dialog = rfd::AsyncFileDialog::new();
        match doc_kind {
            DocumentKind::Markdown => {
                dialog = dialog.add_filter("Markdown", &["md", "markdown"]);
            }
            DocumentKind::PlainText => {
                dialog = dialog.add_filter("Text Document", &["txt"]);
            }
            DocumentKind::Json => {
                dialog = dialog.add_filter("JSON Document", &["json"]);
            }
            DocumentKind::Code(lang) => {
                let name = lang.display_name();
                dialog = dialog.add_filter(name, &["*"]);
            }
        }
        dialog = dialog.add_filter("All Files", &["*"]);

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let picked = dialog.save_file().await;
            let Some(file_handle) = picked else {
                let _ = this.update(cx, |this, cx| {
                    this.pending_close = None;
                    this.pending_close_window_handle = None;
                    cx.notify();
                });
                return;
            };
            let path = file_handle.path().to_path_buf();
            let _ = this.update(cx, |this, cx| {
                let Some(tab_idx) = this.tab_manager.tab_index_by_id(target_tab_id) else {
                    this.pending_close = None;
                    this.pending_close_window_handle = None;
                    return;
                };
                let content = if tab_idx == this.tab_manager.active_tab_index {
                    this.doc.to_markdown()
                } else {
                    this.tab_manager.tabs[tab_idx].doc.to_markdown()
                };
                match crate::engine::io::write_file_atomic(&path, &content) {
                    Ok(()) => {
                        let title = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "Untitled".to_string());
                        this.tab_manager.mark_saved_by_id(target_tab_id, path.clone(), title);
                        if this.tab_manager.tab_index_by_id(target_tab_id) == Some(this.tab_manager.active_tab_index) {
                            this.current_file = Some(path.clone());
                        }
                        this.status_message = Some(format!("Saved {}", path.display()));

                        match this.pending_close.take() {
                            Some(PendingCloseTarget::Tab { tab_id }) => {
                                this.pending_close_window_handle = None;
                                if let Some(close_idx) = this.tab_manager.tab_index_by_id(tab_id) {
                                    this.close_tab(close_idx);
                                }
                            }
                            Some(PendingCloseTarget::Window) => {
                                if let Some(next_dirty) =
                                    this.tab_manager.next_dirty_tab_excluding(&this.skipped_close_tab_ids)
                                {
                                    this.switch_tab(next_dirty);
                                    this.active_modal = ActiveModal::ConfirmCloseWindow { tab_index: next_dirty };
                                } else {
                                    this.skipped_close_tab_ids.clear();
                                    let win_handle = this.pending_close_window_handle.take();
                                    if let Some(handle) = win_handle {
                                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                                    }
                                }
                            }
                            None => {
                                this.pending_close_window_handle = None;
                            }
                        }
                    }
                    Err(e) => {
                        this.pending_close = None;
                        this.pending_close_window_handle = None;
                        this.status_message = Some(format!("Error saving file: {}", e));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decodes either a plain filesystem path or a `file://` URL passed by Finder/Explorer into a [`std::path::PathBuf`].
pub fn decode_open_target(raw: &str) -> Option<std::path::PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some(rest) = trimmed.strip_prefix("file://") else {
        return Some(std::path::PathBuf::from(trimmed));
    };

    let without_host = if let Some(after_localhost) = rest.strip_prefix("localhost/") {
        format!("/{after_localhost}")
    } else {
        rest.to_string()
    };

    let decoded = percent_decode_utf8(&without_host);
    #[cfg(target_os = "windows")]
    {
        let bytes = decoded.as_bytes();
        if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
            return Some(std::path::PathBuf::from(&decoded[1..]));
        }
        if !decoded.starts_with('/') {
            return Some(std::path::PathBuf::from(format!("\\\\{}", decoded.replace('/', "\\"))));
        }
    }
    Some(std::path::PathBuf::from(decoded))
}

#[cfg(test)]
mod tests {
    use super::decode_open_target;

    #[test]
    fn decode_open_target_handles_plain_paths_and_file_urls() {
        assert_eq!(decode_open_target(""), None);
        assert_eq!(
            decode_open_target("notes/readme.md"),
            Some(std::path::PathBuf::from("notes/readme.md"))
        );

        #[cfg(target_os = "windows")]
        assert_eq!(
            decode_open_target("file:///C:/Users/Test%20User/my%20note.md"),
            Some(std::path::PathBuf::from("C:/Users/Test User/my note.md"))
        );

        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            decode_open_target("file:///Users/test/my%20note.md"),
            Some(std::path::PathBuf::from("/Users/test/my note.md"))
        );
    }
}
