//! High-performance Search and Replace engine with Regex support.

use regex::{Regex, RegexBuilder};
use std::borrow::Borrow;
use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;
use crate::engine::document::Document;
use crate::engine::inline::InlineTextTree;
use crate::engine::state::{BlockKind, BlockRecord, DocumentKind};
use crate::engine::str_util::{floor_char_boundary, next_char_boundary, prev_char_boundary};

pub trait SearchBlockMut: Borrow<BlockRecord> {
    fn as_block_mut(&mut self) -> &mut BlockRecord;
}

impl SearchBlockMut for BlockRecord {
    #[inline]
    fn as_block_mut(&mut self) -> &mut BlockRecord {
        self
    }
}

impl SearchBlockMut for Arc<BlockRecord> {
    #[inline]
    fn as_block_mut(&mut self) -> &mut BlockRecord {
        Arc::make_mut(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub block_idx: usize,
    pub table_cell: Option<(usize, usize)>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone)]
struct CachedRegexEntry {
    query: String,
    is_regex: bool,
    match_case: bool,
    whole_word: bool,
    result: Result<Regex, String>,
}

#[derive(Debug, Clone)]
struct CachedMatchesEntry {
    query: String,
    is_regex: bool,
    match_case: bool,
    whole_word: bool,
    is_source_mode: bool,
    doc_revision: u64,
    matches: Vec<SearchMatch>,
}

#[derive(Debug, Clone, Default)]
pub struct SearchState {
    pub is_open: bool,
    pub has_focus: bool,
    pub is_replace_open: bool,
    pub focus_replace: bool,
    pub query: String,
    pub replace_text: String,
    pub query_cursor: usize,
    pub replace_cursor: usize,
    pub is_regex: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub active_match_index: usize,
    pub active_table_match: Option<(usize, usize, usize, Range<usize>)>,
    pub error_message: Option<String>,
    regex_cache: RefCell<Option<CachedRegexEntry>>,
    matches_cache: RefCell<Option<CachedMatchesEntry>>,
}

impl SearchState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_find(&mut self) {
        self.is_open = true;
        self.has_focus = true;
        self.focus_replace = false;
        self.query_cursor = floor_char_boundary(&self.query, self.query.len());
    }

    pub fn open_replace(&mut self) {
        self.is_open = true;
        self.has_focus = true;
        self.is_replace_open = true;
        self.focus_replace = true;
        self.query_cursor = floor_char_boundary(&self.query, self.query.len());
        self.replace_cursor = floor_char_boundary(&self.replace_text, self.replace_text.len());
    }

    pub fn toggle_find(&mut self) {
        if self.is_open && !self.is_replace_open {
            self.is_open = false;
            self.has_focus = false;
        } else {
            self.is_open = true;
            self.has_focus = true;
            self.focus_replace = false;
            self.query_cursor = floor_char_boundary(&self.query, self.query.len());
        }
    }

    pub fn toggle_replace(&mut self) {
        if self.is_open {
            self.is_replace_open = !self.is_replace_open;
            self.has_focus = true;
            if self.is_replace_open {
                self.focus_replace = true;
                self.replace_cursor = floor_char_boundary(&self.replace_text, self.replace_text.len());
            } else {
                self.focus_replace = false;
                self.query_cursor = floor_char_boundary(&self.query, self.query.len());
            }
        } else {
            self.is_open = true;
            self.has_focus = true;
            self.is_replace_open = true;
            self.focus_replace = true;
            self.replace_cursor = floor_char_boundary(&self.replace_text, self.replace_text.len());
        }
    }

    pub fn insert_query_text(&mut self, text: &str) {
        let cursor = floor_char_boundary(&self.query, self.query_cursor);
        self.query.insert_str(cursor, text);
        self.query_cursor = cursor + text.len();
        self.active_match_index = 0;
        self.active_table_match = None;
    }

    pub fn insert_replace_text(&mut self, text: &str) {
        let cursor = floor_char_boundary(&self.replace_text, self.replace_cursor);
        self.replace_text.insert_str(cursor, text);
        self.replace_cursor = cursor + text.len();
    }

    pub fn delete_backward_query(&mut self) {
        let cursor = floor_char_boundary(&self.query, self.query_cursor);
        if cursor > 0 {
            let prev_boundary = prev_char_boundary(&self.query, cursor);
            self.query.drain(prev_boundary..cursor);
            self.query_cursor = prev_boundary;
            self.active_match_index = 0;
            self.active_table_match = None;
        }
    }

    pub fn delete_backward_replace(&mut self) {
        let cursor = floor_char_boundary(&self.replace_text, self.replace_cursor);
        if cursor > 0 {
            let prev_boundary = prev_char_boundary(&self.replace_text, cursor);
            self.replace_text.drain(prev_boundary..cursor);
            self.replace_cursor = prev_boundary;
        }
    }

    pub fn delete_forward_query(&mut self) {
        let cursor = floor_char_boundary(&self.query, self.query_cursor);
        if cursor < self.query.len() {
            let next_boundary = next_char_boundary(&self.query, cursor);
            self.query.drain(cursor..next_boundary);
            self.active_match_index = 0;
            self.active_table_match = None;
        }
    }

    pub fn delete_forward_replace(&mut self) {
        let cursor = floor_char_boundary(&self.replace_text, self.replace_cursor);
        if cursor < self.replace_text.len() {
            let next_boundary = next_char_boundary(&self.replace_text, cursor);
            self.replace_text.drain(cursor..next_boundary);
        }
    }

    pub fn move_cursor_left(&mut self) {
        if self.focus_replace {
            self.replace_cursor = prev_char_boundary(&self.replace_text, self.replace_cursor);
        } else {
            self.query_cursor = prev_char_boundary(&self.query, self.query_cursor);
        }
    }

    pub fn move_cursor_right(&mut self) {
        if self.focus_replace {
            self.replace_cursor = next_char_boundary(&self.replace_text, self.replace_cursor);
        } else {
            self.query_cursor = next_char_boundary(&self.query, self.query_cursor);
        }
    }

    pub fn move_cursor_home(&mut self) {
        if self.focus_replace {
            self.replace_cursor = 0;
        } else {
            self.query_cursor = 0;
        }
    }

    pub fn move_cursor_end(&mut self) {
        if self.focus_replace {
            self.replace_cursor = self.replace_text.len();
        } else {
            self.query_cursor = self.query.len();
        }
    }

    pub fn move_cursor_word_left(&mut self) {
        if self.focus_replace {
            self.replace_cursor = crate::engine::str_util::step_word_left(&self.replace_text, self.replace_cursor);
        } else {
            self.query_cursor = crate::engine::str_util::step_word_left(&self.query, self.query_cursor);
        }
    }

    pub fn move_cursor_word_right(&mut self) {
        if self.focus_replace {
            self.replace_cursor = crate::engine::str_util::step_word_right(&self.replace_text, self.replace_cursor);
        } else {
            self.query_cursor = crate::engine::str_util::step_word_right(&self.query, self.query_cursor);
        }
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.has_focus = false;
        self.is_replace_open = false;
        self.active_table_match = None;
    }

    /// Compiles the search query into a Regex with flags without mutating state.
    pub fn compile_regex_ref(&self) -> Result<Regex, String> {
        if self.query.is_empty() {
            return Err(String::new());
        }

        if let Some(ref cached) = *self.regex_cache.borrow()
            && cached.query == self.query
            && cached.is_regex == self.is_regex
            && cached.match_case == self.match_case
            && cached.whole_word == self.whole_word
        {
            return cached.result.clone();
        }

        let pattern = if self.is_regex {
            if self.whole_word {
                format!(r"\b(?:{})\b", self.query)
            } else {
                self.query.clone()
            }
        } else {
            let escaped = regex::escape(&self.query);
            if self.whole_word {
                format!(r"\b{}\b", escaped)
            } else {
                escaped
            }
        };

        let result = RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .map_err(|e| e.to_string());

        *self.regex_cache.borrow_mut() = Some(CachedRegexEntry {
            query: self.query.clone(),
            is_regex: self.is_regex,
            match_case: self.match_case,
            whole_word: self.whole_word,
            result: result.clone(),
        });

        result
    }

    fn collect_matches<B: Borrow<BlockRecord>>(
        re: &Regex,
        blocks: &[B],
        is_source_mode: bool,
    ) -> Vec<SearchMatch> {
        let mut matches = Vec::new();
        for (block_idx, block_item) in blocks.iter().enumerate() {
            let block = block_item.borrow();
            if !is_source_mode
                && let BlockKind::Table(ref table) = block.kind
            {
                for row in 0..table.total_row_count() {
                    for col in 0..table.column_count() {
                        if let Some(cell) = table.get_cell(row, col) {
                            let visible = InlineTextTree::parse_markdown(cell).visible_text();
                            for m in re.find_iter(&visible) {
                                matches.push(SearchMatch {
                                    block_idx,
                                    table_cell: Some((row, col)),
                                    range: m.start()..m.end(),
                                });
                            }
                        }
                    }
                }
                continue;
            }
            let text = block.title.visible_text();
            for m in re.find_iter(&text) {
                matches.push(SearchMatch {
                    block_idx,
                    table_cell: None,
                    range: m.start()..m.end(),
                });
            }
        }
        matches
    }

    /// Finds matches without mutating search state.
    pub fn find_matches_ref<B: Borrow<BlockRecord>>(&self, blocks: &[B]) -> Vec<SearchMatch> {
        self.find_matches_ref_with_mode(blocks, false)
    }

    /// Finds matches across a Document (respecting rendered table cells vs source mode)
    /// without mutating search state, cached per `(query, flags, is_source_mode, doc.revision())`.
    pub fn find_matches_ref_in_doc(&self, doc: &Document) -> Vec<SearchMatch> {
        if self.query.is_empty() {
            return Vec::new();
        }
        let revision = doc.revision();
        if let Some(ref cached) = *self.matches_cache.borrow()
            && cached.doc_revision == revision
            && cached.is_source_mode == doc.is_source_mode
            && cached.query == self.query
            && cached.is_regex == self.is_regex
            && cached.match_case == self.match_case
            && cached.whole_word == self.whole_word
        {
            return cached.matches.clone();
        }

        let matches = self.find_matches_ref_with_mode(&doc.blocks, doc.is_source_mode);
        *self.matches_cache.borrow_mut() = Some(CachedMatchesEntry {
            query: self.query.clone(),
            is_regex: self.is_regex,
            match_case: self.match_case,
            whole_word: self.whole_word,
            is_source_mode: doc.is_source_mode,
            doc_revision: revision,
            matches: matches.clone(),
        });
        matches
    }

    fn find_matches_ref_with_mode<B: Borrow<BlockRecord>>(
        &self,
        blocks: &[B],
        is_source_mode: bool,
    ) -> Vec<SearchMatch> {
        let Ok(re) = self.compile_regex_ref() else {
            return Vec::new();
        };
        Self::collect_matches(&re, blocks, is_source_mode)
    }

    /// Compiles the current search query into a Regex according to active flags.
    pub fn compile_regex(&mut self) -> Option<Regex> {
        match self.compile_regex_ref() {
            Ok(re) => {
                self.error_message = None;
                Some(re)
            }
            Err(err) => {
                if self.query.is_empty() {
                    self.error_message = None;
                } else {
                    self.error_message = Some(err);
                }
                None
            }
        }
    }

    /// Finds all matches across blocks and updates active_match_index and error_message.
    pub fn find_matches<B: Borrow<BlockRecord>>(&mut self, blocks: &[B]) -> Vec<SearchMatch> {
        self.find_matches_with_mode(blocks, false)
    }

    /// Finds all matches across a Document (respecting Source vs Rendered mode and Table cells).
    pub fn find_matches_in_document(&mut self, doc: &Document) -> Vec<SearchMatch> {
        if self.compile_regex().is_none() {
            return Vec::new();
        }
        let matches = self.find_matches_ref_in_doc(doc);
        if !matches.is_empty() && self.active_match_index >= matches.len() {
            self.active_match_index = 0;
        }
        matches
    }

    fn find_matches_with_mode<B: Borrow<BlockRecord>>(
        &mut self,
        blocks: &[B],
        is_source_mode: bool,
    ) -> Vec<SearchMatch> {
        let Some(re) = self.compile_regex() else {
            return Vec::new();
        };

        let matches = Self::collect_matches(&re, blocks, is_source_mode);
        if !matches.is_empty() && self.active_match_index >= matches.len() {
            self.active_match_index = 0;
        }
        matches
    }

    pub fn next_match(&mut self, total_matches: usize) {
        if total_matches > 0 {
            self.active_match_index = (self.active_match_index + 1) % total_matches;
        }
    }

    pub fn prev_match(&mut self, total_matches: usize) {
        if total_matches > 0 {
            if self.active_match_index == 0 {
                self.active_match_index = total_matches - 1;
            } else {
                self.active_match_index -= 1;
            }
        }
    }

    fn apply_single_replacement(
        block: &mut BlockRecord,
        m: SearchMatch,
        replacement: &str,
        parse_markdown_inline: bool,
    ) {
        if let Some((row, col)) = m.table_cell
            && let BlockKind::Table(ref mut table) = block.kind
        {
            if let Some(cell) = table.get_cell_mut(row, col) {
                let tree = InlineTextTree::parse_markdown(cell);
                let visible = tree.visible_text();
                let start = floor_char_boundary(&visible, m.range.start);
                let end = floor_char_boundary(&visible, m.range.end).max(start);
                let sanitized = replacement.replace('\n', " ");
                *cell = tree.replace_visible_range(start..end, &sanitized).tree.to_markdown();
            }
            block.title = InlineTextTree::plain(table.to_markdown());
            return;
        }

        let is_plain = !parse_markdown_inline
            || matches!(
                block.kind,
                BlockKind::CodeBlock { .. }
                    | BlockKind::HtmlBlock
                    | BlockKind::Comment
                    | BlockKind::LinkReferenceDef { .. }
            );
        if is_plain {
            let text = block.title.visible_text();
            let start = floor_char_boundary(&text, m.range.start);
            let end = floor_char_boundary(&text, m.range.end).max(start);
            let mut updated = String::with_capacity(text.len() + replacement.len());
            updated.push_str(&text[..start]);
            updated.push_str(replacement);
            updated.push_str(&text[end..]);
            block.title = InlineTextTree::plain(&updated);
            block.refresh_html();
        } else {
            let edit_result = block.title.replace_visible_range(m.range, replacement);
            block.title = edit_result.tree;
        }
    }

    /// Replaces the current active match within a block slice (using plain text for CodeBlocks and updating Table cells cleanly).
    pub fn replace_current_match<B: SearchBlockMut>(&mut self, blocks: &mut [B]) -> bool {
        self.replace_current_with_mode(blocks, false, false)
    }

    /// Replaces the current active match inside `doc`, preserving Code/JSON/Source syntax and refreshing derived state.
    pub fn replace_current_in_document(&mut self, doc: &mut Document) -> bool {
        let parse_inline = doc.kind == DocumentKind::Markdown && !doc.is_source_mode;
        let replaced = self.replace_current_with_mode(&mut doc.blocks, doc.is_source_mode, parse_inline);
        if replaced {
            doc.invalidate_word_count();
            if doc.kind == DocumentKind::Json {
                doc.update_json_state();
            }
        }
        replaced
    }

    fn replace_current_with_mode<B: SearchBlockMut>(
        &mut self,
        blocks: &mut [B],
        is_source_mode: bool,
        parse_markdown_inline: bool,
    ) -> bool {
        let matches = self.find_matches_with_mode(blocks, is_source_mode);
        if matches.is_empty() {
            return false;
        }
        let idx = self.active_match_index.min(matches.len() - 1);
        let m = matches[idx].clone();
        if let Some(block_item) = blocks.get_mut(m.block_idx) {
            Self::apply_single_replacement(
                block_item.as_block_mut(),
                m,
                &self.replace_text,
                parse_markdown_inline,
            );
        }
        self.matches_cache.borrow_mut().take();

        let new_matches = self.find_matches_with_mode(blocks, is_source_mode);
        if !new_matches.is_empty() {
            self.active_match_index = idx.min(new_matches.len() - 1);
        } else {
            self.active_match_index = 0;
            self.active_table_match = None;
        }
        true
    }

    /// Replaces all matches across a block slice.
    pub fn replace_all_matches<B: SearchBlockMut>(&mut self, blocks: &mut [B]) -> usize {
        self.replace_all_with_mode(blocks, false, false)
    }

    /// Replaces all matches inside `doc`, preserving Code/JSON/Source syntax and refreshing derived state.
    pub fn replace_all_in_document(&mut self, doc: &mut Document) -> usize {
        let parse_inline = doc.kind == DocumentKind::Markdown && !doc.is_source_mode;
        let count = self.replace_all_with_mode(&mut doc.blocks, doc.is_source_mode, parse_inline);
        if count > 0 {
            doc.invalidate_word_count();
            if doc.kind == DocumentKind::Json {
                doc.update_json_state();
            }
        }
        count
    }

    fn replace_all_with_mode<B: SearchBlockMut>(
        &mut self,
        blocks: &mut [B],
        is_source_mode: bool,
        parse_markdown_inline: bool,
    ) -> usize {
        let matches = self.find_matches_with_mode(blocks, is_source_mode);
        if matches.is_empty() {
            return 0;
        }
        let total = matches.len();
        let mut modified_inline_blocks: Vec<usize> = Vec::new();
        // Replace in reverse order; defer inline Markdown re-normalization until after all matches in a block replace
        // so preceding byte offsets inside the same block remain valid.
        for m in matches.into_iter().rev() {
            let b_idx = m.block_idx;
            if let Some(block_item) = blocks.get_mut(b_idx) {
                let block = block_item.as_block_mut();
                if parse_markdown_inline
                    && m.table_cell.is_none()
                    && !matches!(
                        block.kind,
                        BlockKind::CodeBlock { .. }
                            | BlockKind::HtmlBlock
                            | BlockKind::Comment
                            | BlockKind::LinkReferenceDef { .. }
                    )
                {
                    let (before, tail) = block.title.split_at(m.range.start);
                    let actual_start = before.visible_len();
                    let (_, after) = tail.split_at(m.range.end.saturating_sub(actual_start));
                    let mut temp = before;
                    if !self.replace_text.is_empty() {
                        let style = block.title.style_at(actual_start);
                        temp.fragments
                            .push(crate::engine::inline::InlineFragment::new(&self.replace_text, style));
                    }
                    temp.append_tree(after);
                    temp.normalize_fragments();
                    block.title = temp;
                    if modified_inline_blocks.last() != Some(&b_idx) {
                        modified_inline_blocks.push(b_idx);
                    }
                } else {
                    Self::apply_single_replacement(block, m, &self.replace_text, false);
                }
            }
        }
        for b_idx in modified_inline_blocks {
            if let Some(block_item) = blocks.get_mut(b_idx) {
                let block = block_item.as_block_mut();
                block.title = block.title.normalize_inline_syntax().tree;
            }
        }
        self.matches_cache.borrow_mut().take();
        self.active_match_index = 0;
        self.active_table_match = None;
        total
    }
}
