//! Application state, lifecycle, and core types for Ritepad.

use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::engine::document::Document;
use crate::engine::history::HistoryEngine;
use crate::engine::selection::{AutoScrollController, CrossBlockSelection, SelectionEndpoint};
use crate::engine::state::{
    is_rendered_block_suppressed, BlockKind, DocumentKind,
};
use crate::theme::ThemeMode;
use crate::ui::chrome::{ActiveMenu, ActiveModal, EditorMode, ViewMode};
use crate::ui::text_element::CachedBlockLayout;

pub const SEARCH_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M15.5 14h-.79l-.28-.27A6.471 6.471 0 0 0 16 9.5 6.5 6.5 0 1 0 9.5 16c1.61 0 3.09-.59 4.23-1.57l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0C7.01 14 5 11.99 5 9.5S7.01 5 9.5 5 14 7.01 14 9.5 11.99 14 9.5 14z"/></svg>"#;
pub const CLOSE_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z"/></svg>"#;
pub const REPLACE_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6.99 11L3 15l3.99 4v-3H14v-2H6.99v-3zM21 9l-3.99-4v3H10v2h7.01v3L21 9z"/></svg>"#;
pub const UP_ARROW_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M4 12l1.41 1.41L11 7.83V20h2V7.83l5.58 5.59L20 12l-8-8-8 8z"/></svg>"#;
pub const CHEVRON_UP_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M7.41 15.41L12 10.83l4.59 4.58L18 14l-6-6-6 6z"/></svg>"#;
pub const CHEVRON_DOWN_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M7.41 8.59L12 13.17l4.59-4.58L18 10l-6 6-6-6 1.41-1.41z"/></svg>"#;
pub const PLUS_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z"/></svg>"#;
pub const MINUS_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M19 13H5v-2h14v2z"/></svg>"#;
pub const TRASH_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z"/></svg>"#;
pub const ALIGN_LEFT_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M3 19h18v-2H3v2zm0-4h12v-2H3v2zm0-4h18V9H3v2zm0-6v2h18V5H3z"/></svg>"#;
pub const ALIGN_CENTER_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M7 15v2h10v-2H7zm-4 4h18v-2H3v2zm0-8h18V9H3v2zm4-4h10V5H7v2z"/></svg>"#;
pub const ALIGN_RIGHT_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M3 19h18v-2H3v2zm6-4h12v-2H9v2zm-6-4h18V9H3v2zm6-4h12V5H9v2z"/></svg>"#;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplitPane {
    LeftSource,
    RightRendered,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PendingCloseTarget {
    Tab { tab_id: usize },
    Window,
}

pub type MenuAction = Box<dyn Fn(&mut RitepadApp, &mut Context<RitepadApp>)>;
pub type MenuItem = (String, Option<&'static str>, MenuAction);
pub type TableCellKey = (crate::engine::state::BlockId, usize, usize);
pub type TableCellLayoutMap = RefCell<std::collections::HashMap<TableCellKey, Rc<RefCell<Option<CachedBlockLayout>>>>>;
pub type JsonLinesCache = RefCell<Option<(u64, Vec<String>, Vec<usize>)>>;

pub struct RitepadApp {
    pub mode: EditorMode,
    pub theme: ThemeMode,
    pub active_menu: ActiveMenu,
    pub active_modal: ActiveModal,
    pub current_file: Option<PathBuf>,
    pub doc: Document,
    pub selection: Option<CrossBlockSelection>,
    pub drag_anchor: Option<SelectionEndpoint>,
    pub auto_scroll: AutoScrollController,
    pub history: HistoryEngine,
    pub focus_handle: FocusHandle,
    pub scroll_handle: ScrollHandle,
    pub status_message: Option<String>,
    pub block_layouts: Vec<Rc<RefCell<Option<CachedBlockLayout>>>>,
    pub split_rendered_layouts: Vec<Rc<RefCell<Option<CachedBlockLayout>>>>,
    pub cached_block_heights: RefCell<Vec<f32>>,
    pub split_rendered_heights: RefCell<Vec<f32>>,
    pub json_lines_cache: JsonLinesCache,
    pub split_active_pane: SplitPane,
    pub table_cell_layouts: TableCellLayoutMap,
    pub last_window_title: String,
    pub preferred_x: Option<Pixels>,
    pub pending_scroll_into_view: bool,
    pub cursor_blink_epoch: std::time::Instant,
    pub cursor_visible: bool,
    pub _blink_task: Option<Task<()>>,
    pub source_font_size: f32,
    pub view_mode: ViewMode,
    pub is_pinned: bool,
    pub tab_manager: crate::app::tabs::TabManager,
    pub search_state: crate::app::search::SearchState,
    pub search_query_layout: Rc<RefCell<Option<CachedBlockLayout>>>,
    pub search_replace_layout: Rc<RefCell<Option<CachedBlockLayout>>>,
    pub search_hovered_tooltip: Option<&'static str>,
    pub format_popup_open: bool,
    pub pin_hovered: bool,
    pub hovered_close_tab: Option<usize>,
    pub close_guard_installed: bool,
    pub scrollbar_drag: Option<crate::ui::components::scrollbar::ScrollbarDragSession>,
    pub pending_close: Option<PendingCloseTarget>,
    pub pending_close_window_handle: Option<gpui::AnyWindowHandle>,
    pub skipped_close_tab_ids: Vec<usize>,
    pub ime_marked_range: Option<std::ops::Range<usize>>,
    pub menu_selected_index: Option<usize>,
    pub modal_selected_button: Option<usize>,
    pub about_scroll_handle: ScrollHandle,
    pub settings: crate::app::settings::AppSettings,
    pub _window_bounds_sub: Option<Subscription>,
    pub updater_state: crate::updater::UpdaterUiState,
    pub updater_manual_check: bool,
    pub updater_banner_epoch: u64,
    pub _updater_task: Option<Task<()>>,
    pub _updater_dismiss_task: Option<Task<()>>,
}

impl RitepadApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = if cfg!(test) {
            crate::app::settings::AppSettings::default()
        } else {
            crate::app::settings::load_settings()
        };
        Self::new_with_doc_and_settings(Document::new_plain_text(""), settings, cx)
    }

    pub fn new_with_doc(doc: Document, cx: &mut Context<Self>) -> Self {
        let settings = if cfg!(test) {
            crate::app::settings::AppSettings::default()
        } else {
            crate::app::settings::load_settings()
        };
        Self::new_with_doc_and_settings(doc, settings, cx)
    }

    pub fn new_with_doc_and_settings(
        doc: Document,
        settings: crate::app::settings::AppSettings,
        cx: &mut Context<Self>,
    ) -> Self {
        let blink_task = cx.spawn(async |this: WeakEntity<RitepadApp>, cx: &mut AsyncApp| {
            let mut next_delay = std::time::Duration::from_millis(500);
            loop {
                cx.background_executor().timer(next_delay).await;
                let mut computed_delay = std::time::Duration::from_millis(500);
                let ok = this
                    .update(cx, |this: &mut RitepadApp, cx: &mut Context<RitepadApp>| {
                        if this.active_modal != ActiveModal::None || this.active_menu != ActiveMenu::None {
                            if this.cursor_visible {
                                this.cursor_visible = false;
                                cx.notify();
                            }
                            return;
                        }
                        let elapsed = this.cursor_blink_epoch.elapsed().as_millis();
                        let (visible, remaining_ms) = if elapsed < 500 {
                            (true, (500 - elapsed).max(20) as u64)
                        } else {
                            let phase = (elapsed - 500) % 1000;
                            let vis = phase < 500;
                            let rem = if vis { 500 - phase } else { 1000 - phase };
                            (vis, rem.max(20) as u64)
                        };
                        computed_delay = std::time::Duration::from_millis(remaining_ms);
                        if this.cursor_visible != visible {
                            this.cursor_visible = visible;
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !ok {
                    break;
                }
                next_delay = computed_delay;
            }
        });

        let initial_mode = if doc.kind == DocumentKind::Markdown {
            if doc.is_source_mode {
                EditorMode::Source
            } else if settings.default_editor_mode == crate::app::settings::PersistedEditorMode::Split {
                EditorMode::Split
            } else {
                EditorMode::Rendered
            }
        } else {
            EditorMode::Rendered
        };
        let mut tab_manager = crate::app::tabs::TabManager::new_with_doc("Untitled".into(), doc.clone());
        tab_manager.active_tab_mut().editor_mode = initial_mode;

        let mut search_state = crate::app::search::SearchState::new();
        search_state.match_case = settings.search_match_case;
        search_state.whole_word = settings.search_whole_word;
        search_state.is_regex = settings.search_is_regex;

        let mut app = Self {
            mode: initial_mode,
            theme: settings.theme.into(),
            active_menu: ActiveMenu::None,
            active_modal: ActiveModal::None,
            current_file: None,
            doc,
            selection: None,
            drag_anchor: None,
            auto_scroll: AutoScrollController::new(),
            history: HistoryEngine::default(),
            focus_handle: cx.focus_handle(),
            scroll_handle: ScrollHandle::new(),
            status_message: None,
            block_layouts: Vec::new(),
            split_rendered_layouts: Vec::new(),
            cached_block_heights: RefCell::new(Vec::new()),
            split_rendered_heights: RefCell::new(Vec::new()),
            json_lines_cache: RefCell::new(None),
            split_active_pane: SplitPane::LeftSource,
            table_cell_layouts: RefCell::new(std::collections::HashMap::new()),
            last_window_title: String::new(),
            preferred_x: None,
            pending_scroll_into_view: false,
            cursor_blink_epoch: std::time::Instant::now(),
            cursor_visible: true,
            _blink_task: Some(blink_task),
            source_font_size: settings.source_font_size,
            view_mode: settings.view_mode.into(),
            is_pinned: settings.is_pinned,
            tab_manager,
            search_state,
            search_query_layout: Rc::new(RefCell::new(None)),
            search_replace_layout: Rc::new(RefCell::new(None)),
            search_hovered_tooltip: None,
            format_popup_open: false,
            pin_hovered: false,
            hovered_close_tab: None,
            close_guard_installed: false,
            scrollbar_drag: None,
            pending_close: None,
            pending_close_window_handle: None,
            skipped_close_tab_ids: Vec::new(),
            ime_marked_range: None,
            menu_selected_index: None,
            modal_selected_button: None,
            about_scroll_handle: ScrollHandle::new(),
            settings,
            _window_bounds_sub: None,
            updater_state: crate::updater::UpdaterUiState::Idle,
            updater_manual_check: false,
            updater_banner_epoch: 0,
            _updater_task: None,
            _updater_dismiss_task: None,
        };

        if !cfg!(test) {
            std::thread::spawn(crate::updater::cleanup_staging_dir);
            app.trigger_update_check(false, cx);
        }

        app
    }

    pub(crate) fn toggle_menu(&mut self, target: ActiveMenu, cx: &mut Context<Self>) {
        self.active_menu = if self.active_menu == target {
            ActiveMenu::None
        } else {
            target
        };
        self.menu_selected_index = None;
        self.search_state.has_focus = false;
        cx.notify();
    }

    /// Returns the layout cache slice for the currently active editor pane.
    pub(crate) fn active_pane_layouts(&self) -> &[Rc<RefCell<Option<CachedBlockLayout>>>] {
        if self.mode == EditorMode::Split
            && self.doc.kind == DocumentKind::Markdown
            && self.split_active_pane == SplitPane::RightRendered
        {
            &self.split_rendered_layouts
        } else {
            &self.block_layouts
        }
    }

    fn is_rendered_pane_active(&self) -> bool {
        self.mode == EditorMode::Rendered
            || (self.mode == EditorMode::Split && self.split_active_pane == SplitPane::RightRendered)
    }

    fn is_split_left_source_active(&self) -> bool {
        self.mode == EditorMode::Split
            && self.doc.kind == DocumentKind::Markdown
            && self.split_active_pane == SplitPane::LeftSource
    }

    /// Checks if a Ctrl/Cmd mouse click hits a footnote or markdown link and navigates/opens it.
    pub(crate) fn check_and_open_link(&mut self, block_idx: usize, offset: usize, cx: &mut Context<Self>) -> bool {
        if let Some(fn_id) = self
            .doc
            .blocks
            .get(block_idx)
            .and_then(|b| b.title.footnote_at(offset))
            .map(|f| f.id.clone())
            && self.doc.jump_to_footnote_definition(&fn_id)
        {
            self.selection = None;
            self.pending_scroll_into_view = true;
            self.status_message = Some(format!("Footnote [^{}]", fn_id));
            cx.notify();
            return true;
        }

        let resolved_url = self.doc.blocks.get(block_idx).and_then(|b| {
            b.title
                .link_at(offset)
                .map(|l| l.open_target().to_string())
                .or_else(|| crate::engine::markdown::find_link_at(&b.title.visible_text(), offset))
        });
        if let Some(url) = resolved_url {
            match crate::engine::markdown::try_open_url_in_browser(&url) {
                Ok(()) => self.status_message = Some(format!("Opening {}", url)),
                Err(err) => self.status_message = Some(err),
            }
            cx.notify();
            return true;
        }
        false
    }

    /// Checks if a Ctrl/Cmd click inside a table cell hits a Markdown link and opens it.
    pub(crate) fn check_and_open_table_cell_link(
        &mut self,
        block_idx: usize,
        row: usize,
        col: usize,
        offset: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(raw_cell) = self.doc.blocks.get(block_idx).and_then(|b| {
            if let BlockKind::Table(ref table) = b.kind {
                table.get_cell(row, col).map(str::to_string)
            } else {
                None
            }
        }) else {
            return false;
        };
        let tree = self.doc.parse_table_cell_tree(&raw_cell);
        let resolved_url = tree
            .link_at(offset)
            .map(|l| l.open_target().to_string())
            .or_else(|| crate::engine::markdown::find_link_at(&tree.visible_text(), offset));
        if let Some(url) = resolved_url {
            match crate::engine::markdown::try_open_url_in_browser(&url) {
                Ok(()) => self.status_message = Some(format!("Opening {}", url)),
                Err(err) => self.status_message = Some(err),
            }
            cx.notify();
            return true;
        }
        false
    }

    /// Resolves the selection endpoint (block index and byte offset) for an arbitrary mouse position.
    pub fn endpoint_for_mouse_position(&self, mouse_pos: Point<Pixels>) -> SelectionEndpoint {
        if self.doc.blocks.is_empty() {
            return SelectionEndpoint { block_idx: 0, offset: 0 };
        }

        let layouts = self.active_pane_layouts();
        let is_split_left = self.is_split_left_source_active();
        let map_offset = |idx: usize, raw_offset: usize| -> usize {
            if is_split_left {
                self.doc.blocks.get(idx).map_or(raw_offset, |b| {
                    if matches!(b.kind, BlockKind::Table(_)) {
                        0
                    } else {
                        crate::engine::state::source_to_visible_offset(b, raw_offset)
                    }
                })
            } else {
                raw_offset
            }
        };

        let mut closest_idx = 0;
        let mut min_dist_y = f32::MAX;
        let mut found_within = None;

        for (idx, cell) in layouts.iter().enumerate() {
            if idx >= self.doc.blocks.len() {
                break;
            }
            if let Some(layout) = cell.borrow().as_ref() {
                if mouse_pos.y >= layout.bounds.top() && mouse_pos.y <= layout.bounds.bottom() {
                    let raw = layout.index_for_mouse_position(mouse_pos);
                    found_within = Some((idx, map_offset(idx, raw)));
                    break;
                }
                let dist = if mouse_pos.y < layout.bounds.top() {
                    f32::from(layout.bounds.top() - mouse_pos.y)
                } else {
                    f32::from(mouse_pos.y - layout.bounds.bottom())
                };
                if dist < min_dist_y {
                    min_dist_y = dist;
                    closest_idx = idx;
                }
            }
        }

        if let Some((idx, offset)) = found_within {
            SelectionEndpoint { block_idx: idx, offset }
        } else {
            let last_idx = self.doc.blocks.len().saturating_sub(1);
            if let Some(cell) = layouts.get(last_idx)
                && let Some(layout) = cell.borrow().as_ref()
                && mouse_pos.y > layout.bounds.bottom()
            {
                let last_len = self.doc.blocks[last_idx].title.visible_len();
                return SelectionEndpoint { block_idx: last_idx, offset: last_len };
            }

            if let Some(cell) = layouts.first()
                && let Some(layout) = cell.borrow().as_ref()
                && mouse_pos.y < layout.bounds.top()
            {
                return SelectionEndpoint { block_idx: 0, offset: 0 };
            }

            let raw_offset = layouts
                .get(closest_idx)
                .and_then(|c| c.borrow().as_ref().map(|l| l.index_for_mouse_position(mouse_pos)))
                .unwrap_or(0);
            SelectionEndpoint { block_idx: closest_idx, offset: map_offset(closest_idx, raw_offset) }
        }
    }

    /// Returns true if document format can be switched (must be empty, unsaved, and text/markdown).
    pub fn is_format_switchable(&self) -> bool {
        self.current_file.is_none()
            && self.doc.is_empty()
            && (self.doc.kind == DocumentKind::PlainText || self.doc.kind == DocumentKind::Markdown)
    }

    /// Invalidates and clears all cached table cell layout measurements.
    pub fn invalidate_table_layouts(&mut self) {
        self.table_cell_layouts.borrow_mut().clear();
    }

    /// Ensures the cached JSON line strings and bracket depths match the current document revision.
    pub(crate) fn with_json_cache<R>(&self, f: impl FnOnce(&[String], &[usize]) -> R) -> R {
        let rev = self.doc.revision();
        let needs_rebuild = self
            .json_lines_cache
            .borrow()
            .as_ref()
            .is_none_or(|(cached_rev, _, _)| *cached_rev != rev);
        if needs_rebuild {
            let mut current_depth = 0;
            let mut lines = Vec::with_capacity(self.doc.blocks.len());
            let mut start_depths = Vec::with_capacity(self.doc.blocks.len());
            for block in &self.doc.blocks {
                let raw = block.title.visible_text();
                start_depths.push(current_depth);
                let (_tokens, next_depth) = crate::engine::json::tokenize_json_line(&raw, current_depth);
                current_depth = next_depth;
                lines.push(raw);
            }
            *self.json_lines_cache.borrow_mut() = Some((rev, lines, start_depths));
        }
        let borrow = self.json_lines_cache.borrow();
        let (_, lines, depths) = borrow.as_ref().expect("json cache populated");
        f(lines, depths)
    }

    /// Prunes stale layout caches when blocks are deleted or table blocks change.
    pub(crate) fn prune_layout_caches(&mut self) {
        let total = self.doc.blocks.len();
        self.block_layouts.truncate(total);
        self.split_rendered_layouts.truncate(total);
        self.cached_block_heights.borrow_mut().truncate(total);
        self.split_rendered_heights.borrow_mut().truncate(total);
        if !self.table_cell_layouts.borrow().is_empty() {
            let mut active_table_ids: Vec<crate::engine::state::BlockId> = Vec::new();
            for block in &self.doc.blocks {
                if matches!(block.kind, BlockKind::Table(_)) {
                    active_table_ids.push(block.id);
                }
            }
            self.table_cell_layouts
                .borrow_mut()
                .retain(|(bid, _, _), _| active_table_ids.contains(bid));
        }
    }

    /// Synchronizes current user preferences into `self.settings` and writes them atomically to disk.
    pub(crate) fn save_app_settings(&mut self) {
        self.settings.theme = self.theme.into();
        self.settings.view_mode = self.view_mode.into();
        self.settings.source_font_size = self.source_font_size;
        self.settings.is_pinned = self.is_pinned;
        self.settings.search_match_case = self.search_state.match_case;
        self.settings.search_whole_word = self.search_state.whole_word;
        self.settings.search_is_regex = self.search_state.is_regex;
        if !cfg!(test) {
            let _ = crate::app::settings::save_settings(&self.settings);
        }
    }

    /// Persists updated window position/size/maximized state when changed.
    pub(crate) fn persist_window_bounds(&mut self, window: &Window) {
        let persisted = crate::app::settings::window_bounds_to_persisted(window.window_bounds());
        if self.settings.window_bounds != Some(persisted) {
            self.settings.window_bounds = Some(persisted);
            self.save_app_settings();
        }
    }

    /// Switches editor to Source mode (raw markdown line-by-line editing).
    pub fn switch_to_source_mode(&mut self) {
        if self.mode == EditorMode::Source {
            return;
        }
        self.doc.switch_to_source_mode();
        self.mode = EditorMode::Source;
        self.settings.default_editor_mode = EditorMode::Source.into();
        self.save_app_settings();
        self.block_layouts.clear();
        self.split_rendered_layouts.clear();
        self.cached_block_heights.borrow_mut().clear();
        self.split_rendered_heights.borrow_mut().clear();
        self.invalidate_table_layouts();
        self.selection = None;
    }

    /// Switches editor to Rendered mode (rich semantic block layout).
    pub fn switch_to_rendered_mode(&mut self) {
        if self.mode == EditorMode::Rendered {
            return;
        }
        if self.mode == EditorMode::Source {
            self.doc.switch_to_rendered_mode();
        }
        self.mode = EditorMode::Rendered;
        self.settings.default_editor_mode = EditorMode::Rendered.into();
        self.save_app_settings();
        self.block_layouts.clear();
        self.split_rendered_layouts.clear();
        self.cached_block_heights.borrow_mut().clear();
        self.split_rendered_heights.borrow_mut().clear();
        self.invalidate_table_layouts();
        self.selection = None;
    }

    /// Switches editor to Split mode (50% source, 50% rendered).
    pub fn switch_to_split_mode(&mut self) {
        if self.mode == EditorMode::Split {
            return;
        }
        if self.mode == EditorMode::Source {
            self.doc.switch_to_rendered_mode();
        }
        self.mode = EditorMode::Split;
        self.settings.default_editor_mode = EditorMode::Split.into();
        self.save_app_settings();
        self.block_layouts.clear();
        self.split_rendered_layouts.clear();
        self.cached_block_heights.borrow_mut().clear();
        self.split_rendered_heights.borrow_mut().clear();
        self.invalidate_table_layouts();
        self.selection = None;
    }

    /// Scrolls the active caret into view if it is near or past the viewport bounds.
    pub fn ensure_cursor_visible(&mut self) {
        let active_idx = self.doc.active_block_idx;
        let is_split_left = self.is_split_left_source_active();
        let cursor_offset = if is_split_left {
            self.doc.blocks.get(active_idx).map_or(self.doc.cursor_offset, |b| {
                if matches!(b.kind, BlockKind::Table(_)) {
                    let (r, c) = self.doc.active_table_cell.unwrap_or((0, 0));
                    self.doc.table_cell_source_offset(active_idx, r, c, self.doc.cursor_offset)
                } else {
                    crate::engine::state::visible_to_source_offset(b, self.doc.cursor_offset)
                }
            })
        } else {
            self.doc.cursor_offset
        };
        let viewport = self.scroll_handle.bounds();
        if viewport.size.height <= px(0.0) {
            return;
        }

        let measured_cursor_bounds = self
            .active_pane_layouts()
            .get(active_idx)
            .and_then(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|layout| layout.cursor_bounds(cursor_offset).unwrap_or(layout.bounds))
            });

        if let Some(cursor_bounds) = measured_cursor_bounds {
            let padding = px(20.0);
            let top_limit = viewport.top() + padding;
            let bottom_limit = viewport.bottom() - padding;
            let mut offset = self.scroll_handle.offset();
            let mut changed = false;

            if cursor_bounds.top() < top_limit {
                offset.y += top_limit - cursor_bounds.top();
                changed = true;
            } else if cursor_bounds.bottom() > bottom_limit {
                offset.y -= cursor_bounds.bottom() - bottom_limit;
                changed = true;
            }

            if changed {
                let max_offset_y = self.scroll_handle.max_offset().y.max(px(0.0));
                offset.y = offset.y.min(px(0.0)).max(-max_offset_y);
                self.scroll_handle.set_offset(offset);
            }
            return;
        }

        // Virtualization fallback when active block is currently offscreen and not yet shaped.
        let use_split_rendered = self.mode == EditorMode::Split
            && self.doc.kind == DocumentKind::Markdown
            && self.split_active_pane == SplitPane::RightRendered;
        let heights_ref = if use_split_rendered {
            self.split_rendered_heights.borrow()
        } else {
            self.cached_block_heights.borrow()
        };
        if active_idx < heights_ref.len() {
            let block_top: f32 = 24.0 + heights_ref[..active_idx].iter().sum::<f32>();
            let block_bottom = block_top + heights_ref[active_idx];
            let mut offset = self.scroll_handle.offset();
            let viewport_h = f32::from(viewport.size.height);
            let visible_top = -f32::from(offset.y);
            let visible_bottom = visible_top + viewport_h;
            let mut changed = false;

            if block_top < visible_top + 20.0 {
                offset.y = -px((block_top - 20.0).max(0.0));
                changed = true;
            } else if block_bottom > visible_bottom - 20.0 {
                offset.y = -px((block_bottom + 20.0 - viewport_h).max(0.0));
                changed = true;
            }

            if changed {
                let max_offset_y = self.scroll_handle.max_offset().y.max(px(0.0));
                offset.y = offset.y.min(px(0.0)).max(-max_offset_y);
                self.scroll_handle.set_offset(offset);
            }
        }
    }

    /// Moves cursor up a visual line within the block or moves to the previous block.
    pub(crate) fn move_cursor_up(&mut self) {
        let active_idx = self.doc.active_block_idx;
        let is_rendered_view = self.is_rendered_pane_active();
        let is_split_left = self.is_split_left_source_active();
        let layout_cursor = if is_split_left {
            self.doc.blocks.get(active_idx).map_or(self.doc.cursor_offset, |b| {
                if matches!(b.kind, BlockKind::Table(_)) {
                    let (r, c) = self.doc.active_table_cell.unwrap_or((0, 0));
                    self.doc.table_cell_source_offset(active_idx, r, c, self.doc.cursor_offset)
                } else {
                    crate::engine::state::visible_to_source_offset(b, self.doc.cursor_offset)
                }
            })
        } else {
            self.doc.cursor_offset
        };

        // If currently inside an interactive table in a rendered pane
        if is_rendered_view
            && let Some(block) = self.doc.blocks.get(active_idx)
            && let BlockKind::Table(_) = block.kind
        {
            let (row, col) = self.doc.active_table_cell.unwrap_or((0, 0));
            if row > 0 {
                self.doc.set_active_table_cell(active_idx, row - 1, col);
                return;
            } else if active_idx > 0 {
                let mut prev_idx = active_idx - 1;
                while prev_idx > 0 && is_rendered_block_suppressed(&self.doc.blocks, prev_idx) {
                    prev_idx -= 1;
                }
                self.doc.active_table_cell = None;
                self.doc.set_cursor(prev_idx, self.doc.blocks[prev_idx].title.visible_len());
                return;
            }
            return;
        }

        let preferred_x = if let Some(px) = self.preferred_x {
            px
        } else {
            let px = self
                .active_pane_layouts()
                .get(active_idx)
                .and_then(|cell| cell.borrow().as_ref().map(|l| l.current_cursor_x(layout_cursor)))
                .unwrap_or(px(0.0));
            self.preferred_x = Some(px);
            px
        };

        let vertical_moved = self
            .active_pane_layouts()
            .get(active_idx)
            .and_then(|cell| cell.borrow().as_ref().and_then(|l| l.move_cursor_vertically(layout_cursor, -1, preferred_x)));
        if let Some(new_layout_offset) = vertical_moved {
            let new_offset = if is_split_left {
                self.doc.blocks.get(active_idx).map_or(new_layout_offset, |b| {
                    if let BlockKind::Table(table) = &b.kind {
                        let (r, c, cell_off) = table.cell_for_source_offset(new_layout_offset);
                        self.doc.active_table_cell = Some((r, c));
                        cell_off
                    } else {
                        crate::engine::state::source_to_visible_offset(b, new_layout_offset)
                    }
                })
            } else {
                new_layout_offset
            };
            self.doc.cursor_offset = new_offset;
            return;
        }

        if active_idx > 0 {
            let mut prev_idx = active_idx - 1;
            if is_rendered_view {
                while prev_idx > 0 && is_rendered_block_suppressed(&self.doc.blocks, prev_idx) {
                    prev_idx -= 1;
                }
            } else if self.doc.kind == DocumentKind::Json {
                while prev_idx > 0 && self.doc.json_fold.is_line_hidden(prev_idx) {
                    prev_idx -= 1;
                }
            }
            if !is_rendered_view || !is_rendered_block_suppressed(&self.doc.blocks, prev_idx) {
                if is_rendered_view && let BlockKind::Table(ref table) = self.doc.blocks[prev_idx].kind {
                    self.doc.set_active_table_cell(prev_idx, table.total_row_count().saturating_sub(1), 0);
                } else {
                    let raw_offset = if let Some(cell) = self.active_pane_layouts().get(prev_idx) {
                        if let Some(layout) = cell.borrow().as_ref() {
                            let entry = layout.entry_offset_for_vertical_focus(true, Some(preferred_x));
                            if is_split_left {
                                crate::engine::state::source_to_visible_offset(&self.doc.blocks[prev_idx], entry)
                            } else {
                                entry
                            }
                        } else {
                            self.doc.blocks[prev_idx].title.visible_len()
                        }
                    } else {
                        self.doc.blocks[prev_idx].title.visible_len()
                    };
                    self.doc.set_cursor(prev_idx, raw_offset);
                }
            }
        }
    }

    /// Moves cursor down a visual line within the block or moves to the next block.
    pub(crate) fn move_cursor_down(&mut self) {
        let active_idx = self.doc.active_block_idx;
        let is_rendered_view = self.is_rendered_pane_active();
        let is_split_left = self.is_split_left_source_active();
        let layout_cursor = if is_split_left {
            self.doc.blocks.get(active_idx).map_or(self.doc.cursor_offset, |b| {
                if matches!(b.kind, BlockKind::Table(_)) {
                    let (r, c) = self.doc.active_table_cell.unwrap_or((0, 0));
                    self.doc.table_cell_source_offset(active_idx, r, c, self.doc.cursor_offset)
                } else {
                    crate::engine::state::visible_to_source_offset(b, self.doc.cursor_offset)
                }
            })
        } else {
            self.doc.cursor_offset
        };

        // If currently inside an interactive table in a rendered pane
        if is_rendered_view
            && let Some(block) = self.doc.blocks.get(active_idx)
            && let BlockKind::Table(ref table) = block.kind
        {
            let (row, col) = self.doc.active_table_cell.unwrap_or((0, 0));
            let total_rows = table.total_row_count();
            if row + 1 < total_rows {
                self.doc.set_active_table_cell(active_idx, row + 1, col);
                return;
            } else {
                self.doc.active_table_cell = None;
                if active_idx + 1 < self.doc.blocks.len() {
                    let mut next_idx = active_idx + 1;
                    while next_idx < self.doc.blocks.len() && is_rendered_block_suppressed(&self.doc.blocks, next_idx) {
                        next_idx += 1;
                    }
                    if next_idx < self.doc.blocks.len() {
                        self.doc.set_cursor(next_idx, 0);
                    }
                } else {
                    self.doc.ensure_trailing_paragraph_after_structural();
                    let new_idx = self.doc.blocks.len().saturating_sub(1);
                    self.doc.set_cursor(new_idx, 0);
                }
                return;
            }
        }

        let preferred_x = if let Some(px) = self.preferred_x {
            px
        } else {
            let px = self
                .active_pane_layouts()
                .get(active_idx)
                .and_then(|cell| cell.borrow().as_ref().map(|l| l.current_cursor_x(layout_cursor)))
                .unwrap_or(px(0.0));
            self.preferred_x = Some(px);
            px
        };

        let vertical_moved = self
            .active_pane_layouts()
            .get(active_idx)
            .and_then(|cell| cell.borrow().as_ref().and_then(|l| l.move_cursor_vertically(layout_cursor, 1, preferred_x)));
        if let Some(new_layout_offset) = vertical_moved {
            let new_offset = if is_split_left {
                self.doc.blocks.get(active_idx).map_or(new_layout_offset, |b| {
                    if let BlockKind::Table(table) = &b.kind {
                        let (r, c, cell_off) = table.cell_for_source_offset(new_layout_offset);
                        self.doc.active_table_cell = Some((r, c));
                        cell_off
                    } else {
                        crate::engine::state::source_to_visible_offset(b, new_layout_offset)
                    }
                })
            } else {
                new_layout_offset
            };
            self.doc.cursor_offset = new_offset;
            return;
        }

        if active_idx + 1 < self.doc.blocks.len() {
            let mut next_idx = active_idx + 1;
            if is_rendered_view {
                while next_idx < self.doc.blocks.len() && is_rendered_block_suppressed(&self.doc.blocks, next_idx) {
                    next_idx += 1;
                }
            } else if self.doc.kind == DocumentKind::Json {
                while next_idx < self.doc.blocks.len() && self.doc.json_fold.is_line_hidden(next_idx) {
                    next_idx += 1;
                }
            }
            if next_idx < self.doc.blocks.len() {
                if is_rendered_view && let BlockKind::Table(_) = self.doc.blocks[next_idx].kind {
                    self.doc.set_active_table_cell(next_idx, 0, 0);
                } else {
                    let raw_offset = if let Some(cell) = self.active_pane_layouts().get(next_idx) {
                        if let Some(layout) = cell.borrow().as_ref() {
                            let entry = layout.entry_offset_for_vertical_focus(false, Some(preferred_x));
                            if is_split_left {
                                crate::engine::state::source_to_visible_offset(&self.doc.blocks[next_idx], entry)
                            } else {
                                entry
                            }
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    self.doc.set_cursor(next_idx, raw_offset);
                }
            }
        }
    }

    /// Moves cursor up or down by roughly one viewport page.
    pub(crate) fn move_cursor_by_page(&mut self, direction: i32) {
        let viewport_h = f32::from(self.scroll_handle.bounds().size.height);
        let lines = if viewport_h > 0.0 {
            ((viewport_h / 28.0).floor() as usize).max(4)
        } else {
            20
        };
        for _ in 0..lines {
            if direction < 0 {
                self.move_cursor_up();
            } else {
                self.move_cursor_down();
            }
        }
    }

    /// Dismisses any active modal and resets pending close state cleanly.
    pub(crate) fn dismiss_modal(&mut self) {
        self.active_modal = ActiveModal::None;
        self.pending_close = None;
        self.pending_close_window_handle = None;
        self.skipped_close_tab_ids.clear();
        self.modal_selected_button = None;
    }

    /// Deletes the currently selected cross-block text range if any exists.
    /// Callers must call `save_history_snapshot()` BEFORE invoking this so the pre-delete selection is preserved in undo history.
    pub(crate) fn delete_selection(&mut self) -> bool {
        let Some(sel) = self.selection.take() else {
            return false;
        };

        if sel.is_empty() {
            return false;
        }

        self.doc.delete_selection(sel)
    }

    /// Selects all text across all blocks.
    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let last_idx = self.doc.block_count().saturating_sub(1);
        let last_len = self.doc.blocks.last().map_or(0, |b| b.title.visible_len());
        self.selection = Some(CrossBlockSelection::new(
            SelectionEndpoint { block_idx: 0, offset: 0 },
            SelectionEndpoint { block_idx: last_idx, offset: last_len },
        ));
        cx.notify();
    }

    /// Extracts the exact selected text across single or multiple blocks.
    pub fn selected_text(&self) -> Option<String> {
        let sel = self.selection.as_ref()?;
        if sel.is_empty() {
            return None;
        }
        self.doc.selected_text(sel)
    }

    pub fn word_count(&self) -> usize {
        self.doc.word_count()
    }
}

/// Returns the responsive centered column width for Compact view mode.
/// Caps the content column to a comfortable reading/writing width (720px),
/// providing generous margins on the sides.
pub fn centered_column_width(viewport_width: f32) -> f32 {
    let max_compact_width = 720.0;
    let min_side_margin = 48.0;
    let available = (viewport_width - min_side_margin * 2.0).max(320.0);
    available.min(max_compact_width)
}
