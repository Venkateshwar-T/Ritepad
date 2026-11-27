//! Multi-tab document manager for Notepad-style tabbed editing.

use gpui::ScrollHandle;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::engine::document::Document;
use crate::engine::history::HistoryEngine;
use crate::engine::state::DocumentKind;
use crate::ui::chrome::EditorMode;
use crate::ui::text_element::CachedBlockLayout;

/// Represents an individual document tab.
pub struct DocumentTab {
    pub id: usize,
    pub title: String,
    pub file_path: Option<PathBuf>,
    pub doc: Document,
    pub history: HistoryEngine,
    pub is_dirty: bool,
    pub editor_mode: EditorMode,
    pub scroll_handle: ScrollHandle,
    pub block_layouts: Vec<Rc<RefCell<Option<CachedBlockLayout>>>>,
    pub split_rendered_layouts: Vec<Rc<RefCell<Option<CachedBlockLayout>>>>,
}

impl DocumentTab {
    pub fn new_empty(id: usize, title: String) -> Self {
        Self {
            id,
            title,
            file_path: None,
            doc: Document::new_plain_text(""),
            history: HistoryEngine::new(100),
            is_dirty: false,
            editor_mode: EditorMode::Rendered,
            scroll_handle: ScrollHandle::new(),
            block_layouts: Vec::new(),
            split_rendered_layouts: Vec::new(),
        }
    }

    pub fn new_with_doc(id: usize, title: String, file_path: Option<PathBuf>, doc: Document) -> Self {
        let editor_mode = if doc.is_source_mode {
            EditorMode::Source
        } else {
            EditorMode::Rendered
        };
        Self {
            id,
            title,
            file_path,
            doc,
            history: HistoryEngine::new(100),
            is_dirty: false,
            editor_mode,
            scroll_handle: ScrollHandle::new(),
            block_layouts: Vec::new(),
            split_rendered_layouts: Vec::new(),
        }
    }

    pub fn display_title(&self) -> String {
        self.title.clone()
    }
}

/// Manages multiple document tabs with isolation and active tab switching.
pub struct TabManager {
    pub tabs: Vec<DocumentTab>,
    pub active_tab_index: usize,
    next_tab_id: usize,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TabManager {
    pub fn new() -> Self {
        let first_tab = DocumentTab::new_empty(1, "Untitled".into());
        Self {
            tabs: vec![first_tab],
            active_tab_index: 0,
            next_tab_id: 2,
        }
    }

    pub fn new_with_doc(title: String, doc: Document) -> Self {
        let first_tab = DocumentTab::new_with_doc(1, title, None, doc);
        Self {
            tabs: vec![first_tab],
            active_tab_index: 0,
            next_tab_id: 2,
        }
    }

    pub fn tab_index_by_id(&self, id: usize) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn next_dirty_tab_excluding(&self, excluded_ids: &[usize]) -> Option<usize> {
        self.tabs
            .iter()
            .position(|t| t.is_dirty && !excluded_ids.contains(&t.id))
    }

    pub fn mark_saved_by_id(&mut self, id: usize, path: PathBuf, title: String) -> bool {
        if let Some(idx) = self.tab_index_by_id(id) {
            let tab = &mut self.tabs[idx];
            tab.file_path = Some(path);
            tab.title = title;
            tab.is_dirty = false;
            true
        } else {
            false
        }
    }

    pub fn active_tab(&self) -> &DocumentTab {
        &self.tabs[self.active_tab_index]
    }

    pub fn active_tab_mut(&mut self) -> &mut DocumentTab {
        &mut self.tabs[self.active_tab_index]
    }

    /// Opens a new tab (defaults to Plain Text per user request).
    pub fn new_tab(&mut self) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = DocumentTab::new_empty(id, "Untitled".into());
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        self.active_tab_index
    }

    /// Opens a new tab with an existing document and path.
    pub fn open_tab(&mut self, title: String, path: Option<PathBuf>, doc: Document) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = DocumentTab::new_with_doc(id, title, path, doc);
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        self.active_tab_index
    }

    /// Closes the tab at `index`. If it's the only tab, resets it to a blank tab.
    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.len() <= 1 {
            // Keep at least one tab open
            self.tabs[0] = DocumentTab::new_empty(self.next_tab_id, "Untitled".into());
            self.next_tab_id += 1;
            self.active_tab_index = 0;
            return;
        }

        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active_tab_index >= self.tabs.len() {
                self.active_tab_index = self.tabs.len() - 1;
            } else if self.active_tab_index > index {
                self.active_tab_index -= 1;
            }
        }
    }

    pub fn switch_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_tab_index = index;
        }
    }

    pub fn cycle_tab(&mut self, forward: bool) {
        if self.tabs.is_empty() {
            return;
        }
        if forward {
            self.active_tab_index = (self.active_tab_index + 1) % self.tabs.len();
        } else if self.active_tab_index == 0 {
            self.active_tab_index = self.tabs.len() - 1;
        } else {
            self.active_tab_index -= 1;
        }
    }

    pub fn switch_active_kind(&mut self, kind: DocumentKind) {
        let tab = self.active_tab_mut();
        if tab.doc.kind == kind {
            return;
        }
        let current_text = tab.doc.to_markdown();
        tab.doc = match kind {
            DocumentKind::Markdown => Document::new_markdown(&current_text),
            DocumentKind::PlainText => Document::new_plain_text(&current_text),
            DocumentKind::Json => Document::new_json(&current_text),
            DocumentKind::Code(lang) => Document::new_code(&current_text, lang),
        };
        tab.block_layouts.clear();
    }
}
