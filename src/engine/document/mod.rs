//! Document state and cross-block editing logic for Marklet.

pub mod json_ops;
pub mod table_ops;

use std::borrow::Borrow;
use std::sync::Arc;
use super::history::HistorySnapshot;
use super::inline::{InlineFragment, InlineTextTree};
use super::selection::CrossBlockSelection;
use super::shortcuts::detect_markdown_shortcut;
use super::state::{parse_markdown_to_blocks, serialize_blocks_to_markdown, wrap_blocks, BlockKind, BlockRecord, DocumentKind};
use crate::engine::json::{format_json, validate_json, JsonDiagnostic, JsonFoldManager};
use crate::engine::str_util::{floor_char_boundary, next_char_boundary, prev_char_boundary, safe_slice, safe_split_at};

/// The editable document model managing an ordered list of blocks.
#[derive(Debug, Clone)]
pub struct Document {
    pub blocks: Vec<Arc<BlockRecord>>,
    pub active_block_idx: usize,
    pub cursor_offset: usize,
    pub is_source_mode: bool,
    pub kind: DocumentKind,
    pub json_fold: JsonFoldManager,
    pub json_diagnostic: Option<JsonDiagnostic>,
    pub active_table_cell: Option<(usize, usize)>,
    cached_word_count: std::cell::Cell<Option<usize>>,
    revision: std::cell::Cell<u64>,
    shortcut_suppressed_block: Option<super::state::BlockId>,
}

impl Document {
    pub fn new(markdown: &str) -> Self {
        Self::new_markdown(markdown)
    }

    pub fn new_markdown(markdown: &str) -> Self {
        let blocks = wrap_blocks(parse_markdown_to_blocks(markdown));
        Self {
            blocks,
            active_block_idx: 0,
            cursor_offset: 0,
            is_source_mode: false,
            kind: DocumentKind::Markdown,
            json_fold: JsonFoldManager::new(),
            json_diagnostic: None,
            active_table_cell: None,
            cached_word_count: std::cell::Cell::new(None),
            revision: std::cell::Cell::new(0),
            shortcut_suppressed_block: None,
        }
    }

    /// Returns true if document is completely empty or contains only a single empty line.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
            || (self.blocks.len() == 1
                && self.blocks[0].title.visible_text().trim().is_empty())
    }

    pub fn new_plain_text(content: &str) -> Self {
        let lines: Vec<&str> = if content.is_empty() {
            vec![""]
        } else {
            content.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
        };
        let blocks = lines
            .into_iter()
            .map(|l| Arc::new(BlockRecord::plain_paragraph(l)))
            .collect();
        Self {
            blocks,
            active_block_idx: 0,
            cursor_offset: 0,
            is_source_mode: false,
            kind: DocumentKind::PlainText,
            json_fold: JsonFoldManager::new(),
            json_diagnostic: None,
            active_table_cell: None,
            cached_word_count: std::cell::Cell::new(None),
            revision: std::cell::Cell::new(0),
            shortcut_suppressed_block: None,
        }
    }

    pub fn new_code(content: &str, lang: crate::engine::code_highlight::CodeLanguage) -> Self {
        let lines: Vec<&str> = if content.is_empty() {
            vec![""]
        } else {
            content.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
        };
        let blocks = lines
            .into_iter()
            .map(|l| Arc::new(BlockRecord::plain_paragraph(l)))
            .collect();
        Self {
            blocks,
            active_block_idx: 0,
            cursor_offset: 0,
            is_source_mode: false,
            kind: DocumentKind::Code(lang),
            json_fold: JsonFoldManager::new(),
            json_diagnostic: None,
            active_table_cell: None,
            cached_word_count: std::cell::Cell::new(None),
            revision: std::cell::Cell::new(0),
            shortcut_suppressed_block: None,
        }
    }


    pub fn new_json(content: &str) -> Self {
        let formatted = format_json(content).unwrap_or_else(|_| content.to_string());
        let lines: Vec<&str> = if formatted.is_empty() {
            vec![""]
        } else {
            formatted.lines().collect()
        };
        let blocks: Vec<Arc<BlockRecord>> = lines
            .into_iter()
            .map(|l| Arc::new(BlockRecord::plain_paragraph(l)))
            .collect();
        let raw_lines: Vec<String> = blocks.iter().map(|b| b.title.visible_text()).collect();
        let mut json_fold = JsonFoldManager::new();
        json_fold.update_from_lines(&raw_lines);
        let json_diagnostic = validate_json(&formatted);
        Self {
            blocks,
            active_block_idx: 0,
            cursor_offset: 0,
            is_source_mode: false,
            kind: DocumentKind::Json,
            json_fold,
            json_diagnostic,
            active_table_cell: None,
            cached_word_count: std::cell::Cell::new(None),
            revision: std::cell::Cell::new(0),
            shortcut_suppressed_block: None,
        }
    }


    pub fn to_markdown(&self) -> String {
        if self.kind != DocumentKind::Markdown || self.is_source_mode {
            let mut out = Vec::with_capacity(self.blocks.len());
            for b in &self.blocks {
                out.push(b.title.visible_text());
            }
            out.join("\n")
        } else {
            serialize_blocks_to_markdown(&self.blocks)
        }
    }

    pub fn active_block(&self) -> Option<&BlockRecord> {
        self.blocks.get(self.active_block_idx).map(|b| b.borrow())
    }

    pub fn active_block_mut(&mut self) -> Option<&mut BlockRecord> {
        self.blocks.get_mut(self.active_block_idx).map(Arc::make_mut)
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn word_count(&self) -> usize {
        if let Some(count) = self.cached_word_count.get() {
            return count;
        }
        let count = self.blocks
            .iter()
            .map(|b| b.title.word_count())
            .sum();
        self.cached_word_count.set(Some(count));
        count
    }

    #[inline]
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    #[inline]
    pub fn invalidate_word_count(&self) {
        self.cached_word_count.set(None);
        self.revision.set(self.revision.get().wrapping_add(1));
    }


    pub fn char_count(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| b.title.visible_len())
            .sum()
    }

    /// Clamps a byte offset to a valid UTF-8 character boundary within the active block/cell.
    fn clamp_cursor_to_block(&mut self, offset: usize) {
        if let Some(block) = self.blocks.get(self.active_block_idx) {
            if let BlockKind::Table(ref table) = block.kind
                && !self.is_source_mode
                && let Some((r, c)) = self.active_table_cell
            {
                let cell = table.get_cell(r, c).unwrap_or("");
                self.cursor_offset = floor_char_boundary(cell, offset);
                return;
            }
            let text = block.title.visible_text();
            self.cursor_offset = floor_char_boundary(&text, offset);
        } else {
            self.cursor_offset = 0;
        }
    }

    /// Sets caret position in a specific block (preserving active table cell only when staying within the same Table block).
    pub fn set_cursor(&mut self, block_idx: usize, offset: usize) {
        if block_idx < self.blocks.len() {
            if self.active_block_idx != block_idx
                || !matches!(self.blocks[block_idx].kind, BlockKind::Table(_))
            {
                self.active_table_cell = None;
            }
            self.active_block_idx = block_idx;
            self.clamp_cursor_to_block(offset);
        }
    }

    /// Computes current document-wide link reference definitions from `LinkReferenceDef` blocks.
    pub fn link_reference_definitions(&self) -> super::link::LinkReferenceDefinitions {
        let mut refs = super::link::LinkReferenceDefinitions::new();
        for b in &self.blocks {
            if let BlockKind::LinkReferenceDef {
                label,
                destination,
                title,
            } = &b.kind
            {
                refs.entry(label.clone()).or_insert_with(|| {
                    super::link::LinkReferenceDefinition {
                        destination: destination.clone(),
                        title: title.clone(),
                    }
                });
            }
        }
        refs
    }

    /// Re-computes footnote ordinals across the document (`¹`, `²`, ...).
    pub fn resolve_footnotes(&mut self) {
        if self.kind != DocumentKind::Markdown {
            return;
        }
        let registry = super::footnote::build_footnote_registry(&self.blocks);
        let mut occ_counter = 0usize;
        for block_arc in &mut self.blocks {
            let needs_update = block_arc.title.fragments.iter().any(|f| {
                f.footnote.as_ref().is_some_and(|fn_ref| {
                    let expected_ord = registry.ordinal(&fn_ref.id);
                    fn_ref.ordinal != expected_ord
                })
            });
            if needs_update {
                let block = Arc::make_mut(block_arc);
                block.title.apply_footnote_ordinals(|id| {
                    let occ = occ_counter;
                    occ_counter += 1;
                    registry.ordinal(id).map(|ord| (ord, occ))
                });
            } else {
                occ_counter += block_arc
                    .title
                    .fragments
                    .iter()
                    .filter(|f| f.footnote.is_some())
                    .count();
            }
        }
    }

    /// Indents active list item or continued paragraph under a parent list/footnote (`Tab`).
    pub fn indent_active_block(&mut self) -> bool {
        if self.kind != DocumentKind::Markdown || self.is_source_mode {
            return false;
        }
        let idx = self.active_block_idx;
        if idx == 0 || idx >= self.blocks.len() {
            return false;
        }
        let cur = &self.blocks[idx];
        if !cur.kind.is_list_item() && cur.kind != BlockKind::Paragraph && cur.kind != BlockKind::Quote {
            return false;
        }
        let prev = &self.blocks[idx - 1];
        let can_nest = prev.kind.is_list_item()
            || matches!(prev.kind, BlockKind::FootnoteDefinition { .. })
            || (prev.indent_depth > cur.indent_depth);
        if !can_nest || cur.indent_depth > prev.indent_depth {
            return false;
        }
        self.invalidate_word_count();
        if let Some(block) = self.active_block_mut() {
            block.indent_depth += 1;
            return true;
        }
        false
    }

    /// Outdents active indented list item or paragraph (`Shift+Tab`).
    pub fn outdent_active_block(&mut self) -> bool {
        if self.kind != DocumentKind::Markdown || self.is_source_mode {
            return false;
        }
        let idx = self.active_block_idx;
        if idx >= self.blocks.len() || self.blocks[idx].indent_depth == 0 {
            return false;
        }
        self.invalidate_word_count();
        if let Some(block) = self.active_block_mut() {
            block.indent_depth -= 1;
            return true;
        }
        false
    }

    /// Jumps cursor to the footnote definition block matching `id`, returning `true` if found.
    pub fn jump_to_footnote_definition(&mut self, id: &str) -> bool {
        if let Some(idx) = self.blocks.iter().position(|b| {
            matches!(&b.kind, BlockKind::FootnoteDefinition { id: def_id } if def_id == id)
        }) {
            self.set_cursor(idx, 0);
            return true;
        }
        false
    }

    /// Jumps cursor from a footnote definition back to its first inline reference, if any.
    pub fn jump_to_footnote_backref(&mut self, id: &str) -> bool {
        for (idx, b) in self.blocks.iter().enumerate() {
            let mut off = 0usize;
            for f in &b.title.fragments {
                if let Some(ref fn_ref) = f.footnote
                    && fn_ref.id == id
                {
                    self.set_cursor(idx, off);
                    return true;
                }
                off += f.text.len();
            }
        }
        false
    }

    /// Checks and applies live markdown shortcut (e.g. `# `, `> `, `- `) on the active block.
    pub fn apply_shortcuts(&mut self) -> bool {
        if self.kind != DocumentKind::Markdown || self.is_source_mode {
            return false;
        }

        let Some(block_id) = self.blocks.get(self.active_block_idx).map(|b| b.id) else {
            return false;
        };
        if self.shortcut_suppressed_block == Some(block_id) {
            let text = self.blocks[self.active_block_idx].title.visible_text();
            if detect_markdown_shortcut(&text).is_some() {
                return false;
            }
            self.shortcut_suppressed_block = None;
        }

        let Some(block_arc) = self.blocks.get_mut(self.active_block_idx) else {
            return false;
        };
        let block = Arc::make_mut(block_arc);

        if block.kind == BlockKind::Paragraph || block.kind == BlockKind::Quote {
            let was_quote = block.kind == BlockKind::Quote;
            let text = block.title.visible_text();
            if let Some((detected_kind, prefix_len)) = detect_markdown_shortcut(&text) {
                let is_sep = detected_kind == BlockKind::Separator;
                if was_quote {
                    block.quote_depth += 1;
                }
                block.kind = detected_kind;
                block.title.remove_visible_prefix(prefix_len);
                self.cursor_offset = self.cursor_offset.saturating_sub(prefix_len);

                if is_sep && !was_quote {
                    let new_block = Arc::new(BlockRecord::paragraph(""));
                    self.active_block_idx += 1;
                    self.blocks.insert(self.active_block_idx, new_block);
                    self.cursor_offset = 0;
                }
                self.invalidate_word_count();
                return true;
            }
        } else if block.kind == BlockKind::BulletedListItem {
            let text = block.title.visible_text();
            let trimmed_start = text.trim_start();
            let leading_spaces = text.len() - trimmed_start.len();
            if trimmed_start.starts_with("[ ] ") {
                block.kind = BlockKind::TaskListItem { checked: false };
                block.title.remove_visible_prefix(leading_spaces + 4);
                self.cursor_offset = self.cursor_offset.saturating_sub(leading_spaces + 4);
                self.invalidate_word_count();
                return true;
            } else if trimmed_start.starts_with("[ ]") || trimmed_start.starts_with("[] ") {
                block.kind = BlockKind::TaskListItem { checked: false };
                block.title.remove_visible_prefix(leading_spaces + 3);
                self.cursor_offset = self.cursor_offset.saturating_sub(leading_spaces + 3);
                self.invalidate_word_count();
                return true;
            } else if trimmed_start.starts_with("[]") {
                block.kind = BlockKind::TaskListItem { checked: false };
                block.title.remove_visible_prefix(leading_spaces + 2);
                self.cursor_offset = self.cursor_offset.saturating_sub(leading_spaces + 2);
                self.invalidate_word_count();
                return true;
            } else if trimmed_start.starts_with("[x] ") || trimmed_start.starts_with("[X] ") {
                block.kind = BlockKind::TaskListItem { checked: true };
                block.title.remove_visible_prefix(leading_spaces + 4);
                self.cursor_offset = self.cursor_offset.saturating_sub(leading_spaces + 4);
                self.invalidate_word_count();
                return true;
            } else if trimmed_start.starts_with("[x]") || trimmed_start.starts_with("[X]") {
                block.kind = BlockKind::TaskListItem { checked: true };
                block.title.remove_visible_prefix(leading_spaces + 3);
                self.cursor_offset = self.cursor_offset.saturating_sub(leading_spaces + 3);
                self.invalidate_word_count();
                return true;
            }
        }
        false
    }

    /// Pastes a text string (potentially multiline) into the document at the current cursor position.
    pub fn paste_str(&mut self, raw_text: &str) {
        if raw_text.is_empty() || self.active_block_idx >= self.blocks.len() {
            return;
        }
        self.invalidate_word_count();

        let normalized = raw_text.replace("\r\n", "\n").replace('\r', "\n");
        let text = if self.kind == DocumentKind::Json {
            normalized.replace('\t', "  ")
        } else {
            normalized
        };

        // If in JSON mode, check if we are pasting a full JSON document into an empty/template document
        if self.kind == DocumentKind::Json {
            let doc_text = self.to_markdown();
            let trimmed = doc_text.trim();
            let is_doc_empty = trimmed.is_empty()
                || trimmed == "{}"
                || trimmed == "{\n  \n}"
                || trimmed == "{\n\n}"
                || trimmed == "[]";

            if is_doc_empty
                && let Ok(formatted) = format_json(&text)
            {
                *self = Document::new_json(&formatted);
                return;
            }
        }

        if let BlockKind::Table(_) = self.blocks[self.active_block_idx].kind
            && !self.is_source_mode
        {
            let sanitized = text.replace('\n', " ");
            self.insert_str(&sanitized);
            return;
        }

        if matches!(self.blocks[self.active_block_idx].kind, BlockKind::CodeBlock { .. }) {
            self.insert_str(&text);
            return;
        }

        if !text.contains('\n') {
            if self.kind == DocumentKind::Markdown
                && !self.is_source_mode
                && self.blocks[self.active_block_idx].title.is_empty()
                && self.blocks[self.active_block_idx].kind == BlockKind::Paragraph
                && super::html::is_html_block_opening_line(text.trim()).is_some()
            {
                let parsed = parse_markdown_to_blocks(&text);
                if let Some(first) = parsed.into_iter().next() {
                    let active_idx = self.active_block_idx;
                    self.blocks[active_idx] = Arc::new(first);
                    self.cursor_offset = self.blocks[active_idx].title.visible_len();
                    self.resolve_footnotes();
                    return;
                }
            }
            self.insert_str(&text);
            if self.kind == DocumentKind::Json {
                let _ = self.format_json_document();
            }
            return;
        }

        let lines: Vec<&str> = text.split('\n').collect();
        let active_idx = self.active_block_idx;
        let current_text = self.blocks[active_idx].title.visible_text();
        let offset = floor_char_boundary(&current_text, self.cursor_offset);
        let (left_part, right_part) = safe_split_at(&current_text, offset);

        if self.kind == DocumentKind::Markdown
            && !self.is_source_mode
            && !should_split_plain_multiline_paste(&lines)
        {
            let combined = if left_part.is_empty()
                || (left_part.trim().is_empty()
                    && (lines[0].starts_with(' ') || lines[0].starts_with('\t')))
            {
                format!("{}{}", text, right_part)
            } else {
                let prefix = self.blocks[active_idx].markdown_line_prefix();
                format!("{}{}{}{}", prefix, left_part, text, right_part)
            };

            let mut parsed_blocks = parse_markdown_to_blocks(&combined);
            if parsed_blocks.is_empty() {
                parsed_blocks.push(BlockRecord::paragraph(""));
            }
            let pasted_count = parsed_blocks.len();
            self.blocks
                .splice(active_idx..=active_idx, parsed_blocks.into_iter().map(Arc::new));
            self.active_block_idx = active_idx + pasted_count - 1;
            let final_text = self.blocks[self.active_block_idx].title.visible_text();
            let tail_target = final_text.len().saturating_sub(right_part.len());
            self.cursor_offset = floor_char_boundary(&final_text, tail_target);
            self.resolve_footnotes();
            return;
        }

        let first_line = if left_part.trim().is_empty() && (lines[0].starts_with(' ') || lines[0].starts_with('\t')) {
            lines[0].to_string()
        } else {
            format!("{}{}", left_part, lines[0])
        };
        let last_raw = *lines.last().unwrap_or(&"");
        let last_line = format!("{}{}", last_raw, right_part);

        let parsed_first = match self.kind {
            DocumentKind::Markdown if !self.is_source_mode => InlineTextTree::parse_markdown(&first_line),
            _ => InlineTextTree::plain(&first_line),
        };
        if let Some(block) = self.active_block_mut() {
            block.title = parsed_first;
        }

        let mut insert_idx = active_idx + 1;
        if lines.len() > 2 {
            for &line in &lines[1..lines.len() - 1] {
                let new_block = match self.kind {
                    DocumentKind::Markdown if !self.is_source_mode => BlockRecord::paragraph(line),
                    _ => BlockRecord::plain_paragraph(line),
                };
                self.blocks.insert(insert_idx, Arc::new(new_block));
                insert_idx += 1;
            }
        }

        if lines.len() >= 2 {
            let final_block = match self.kind {
                DocumentKind::Markdown if !self.is_source_mode => BlockRecord::paragraph(&last_line),
                _ => BlockRecord::plain_paragraph(&last_line),
            };
            self.blocks.insert(insert_idx, Arc::new(final_block));
        }

        self.active_block_idx = insert_idx;
        let final_text = self.blocks[insert_idx].title.visible_text();
        let tail_target = final_text.len().saturating_sub(right_part.len());
        self.cursor_offset = floor_char_boundary(&final_text, tail_target);

        if self.kind == DocumentKind::Json {
            let _ = self.format_json_document();
            self.update_json_state();
        } else if self.kind == DocumentKind::Markdown && !self.is_source_mode {
            self.resolve_footnotes();
        }
    }

    /// Inserts text at current caret offset.
    pub fn insert_str(&mut self, text: &str) {
        self.invalidate_word_count();
        let is_code_or_plain = {
            let Some(b) = self.blocks.get(self.active_block_idx) else {
                return;
            };
            if !matches!(b.kind, BlockKind::CodeBlock { .. }) && text.contains('\n') {
                self.paste_str(text);
                return;
            }
            matches!(b.kind, BlockKind::CodeBlock { .. })
        };

        // For JSON mode: specialized typing assistance (auto-pairing, overtyping, colon spacing)
        if self.kind == DocumentKind::Json {
            let current_text = self.blocks[self.active_block_idx].title.visible_text();
            let offset = floor_char_boundary(&current_text, self.cursor_offset);
            let next_char = current_text.get(offset..).and_then(|s| s.chars().next());

            // Overtype behavior: typing closing delimiter when next char matches
            if (text == "}" && next_char == Some('}'))
                || (text == "]" && next_char == Some(']'))
                || (text == "\"" && next_char == Some('"'))
            {
                self.cursor_offset = offset + 1;
                return;
            }

            let (left_part, right_part) = safe_split_at(&current_text, offset);

            // Auto-pairing: typing opening delimiter inserts closing pair
            let pair = match text {
                "{" => Some("{}"),
                "[" => Some("[]"),
                "\"" => Some("\"\""),
                _ => None,
            };
            if let Some(pair) = pair {
                let mut new_text = String::with_capacity(current_text.len() + 2);
                new_text.push_str(left_part);
                new_text.push_str(pair);
                new_text.push_str(right_part);
                if let Some(block) = self.active_block_mut() {
                    block.title = InlineTextTree::plain(&new_text);
                }
                self.cursor_offset = offset + 1;
                self.update_json_state();
                return;
            }

            // Colon spacing: typing ':' after a key appends a space if not already present
            if text == ":" {
                let trailing_has_space = current_text.get(offset..).is_some_and(|s| s.starts_with(' '));
                let insert_val = if trailing_has_space { ":" } else { ": " };
                let mut new_text = String::with_capacity(current_text.len() + insert_val.len());
                new_text.push_str(left_part);
                new_text.push_str(insert_val);
                new_text.push_str(right_part);
                if let Some(block) = self.active_block_mut() {
                    block.title = InlineTextTree::plain(&new_text);
                }
                self.cursor_offset = offset + insert_val.len();
                self.update_json_state();
                return;
            }

            let mut new_text = String::with_capacity(current_text.len() + text.len());
            new_text.push_str(left_part);
            new_text.push_str(text);
            new_text.push_str(right_part);
            if let Some(block) = self.active_block_mut() {
                block.title = InlineTextTree::plain(&new_text);
            }
            self.cursor_offset = offset + text.len();
            self.update_json_state();
            return;
        }

        // For Table cell editing in Rendered mode:
        if !self.is_source_mode && matches!(self.blocks[self.active_block_idx].kind, BlockKind::Table(_)) {
            let row_col = self.active_table_cell.unwrap_or((0, 0));
            let cur_off = self.cursor_offset;
            let mut next_cursor = None;
            if let Some(block) = self.active_block_mut()
                && let BlockKind::Table(ref mut table) = block.kind
                && let Some(cell) = table.get_cell_mut(row_col.0, row_col.1)
            {
                let offset = floor_char_boundary(cell, cur_off);
                cell.insert_str(offset, text);
                next_cursor = Some(offset + text.len());
                block.title = InlineTextTree::plain(table.to_markdown());
            }
            if let Some(nc) = next_cursor {
                self.cursor_offset = nc;
            }
            return;
        }

        // For PlainText, CodeBlock, or Source mode: raw plain text without markdown parsing
        if self.kind != DocumentKind::Markdown || self.is_source_mode || is_code_or_plain {
            let current_text = self.blocks[self.active_block_idx].title.visible_text();
            let offset = floor_char_boundary(&current_text, self.cursor_offset);
            let (left_part, right_part) = safe_split_at(&current_text, offset);
            let mut new_text = String::with_capacity(current_text.len() + text.len());
            new_text.push_str(left_part);
            new_text.push_str(text);
            new_text.push_str(right_part);
            if let Some(block) = self.active_block_mut() {
                block.title = InlineTextTree::plain(&new_text);
            }
            self.cursor_offset = offset + text.len();
            return;
        }

        // For formatted blocks: insert using replace_visible_range with exact offset mapping
        let link_refs = self.link_reference_definitions();
        let cur_off = self.cursor_offset;
        if let Some(block) = self.active_block_mut() {
            let is_raw = matches!(
                block.kind,
                BlockKind::HtmlBlock | BlockKind::Comment | BlockKind::LinkReferenceDef { .. }
            );
            if is_raw {
                let text_now = block.title.visible_text();
                let off = floor_char_boundary(&text_now, cur_off);
                let (l, r) = safe_split_at(&text_now, off);
                let updated = format!("{l}{text}{r}");
                block.title = InlineTextTree::plain(&updated);
                block.refresh_html();
                self.cursor_offset = off + text.len();
                return;
            }
            let current_offset = cur_off.min(block.title.visible_len());
            let target_cursor = current_offset + text.len();
            let edit_result = block.title.replace_visible_range_with_cursor_and_refs(
                current_offset..current_offset,
                text,
                Some(target_cursor),
                &link_refs,
            );
            let new_offset = edit_result.map_offset(target_cursor);
            block.title = edit_result.tree;
            self.cursor_offset = new_offset.min(block.title.visible_len());
        }
        self.resolve_footnotes();

        // Check if typing triggered a live markdown shortcut
        self.apply_shortcuts();
    }

    pub fn insert_char(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        self.insert_str(ch.encode_utf8(&mut buf));
    }

    /// Handles Enter key: splits block at caret or creates a newline sibling.
    pub fn split_at_cursor(&mut self) {
        self.invalidate_word_count();
        let (current_kind, current_indent, current_quote_depth, current_text, current_is_empty) = {
            let Some(current) = self.blocks.get(self.active_block_idx) else {
                return;
            };
            (
                current.kind.clone(),
                current.indent_depth,
                current.quote_depth,
                current.title.visible_text(),
                current.title.is_empty(),
            )
        };

        let offset = floor_char_boundary(&current_text, self.cursor_offset);
        let (left_text, right_text) = safe_split_at(&current_text, offset);

        // Specialized smart Enter for JSON mode
        if self.kind == DocumentKind::Json {
            let leading_spaces = current_text.chars().take_while(|c| *c == ' ').count();
            let base_indent = " ".repeat(leading_spaces);

            // Case 1: Cursor between { and } or [ and ] -> 3-line split with nested indent
            let between_curly = left_text.trim_end().ends_with('{') && right_text.trim_start().starts_with('}');
            let between_square = left_text.trim_end().ends_with('[') && right_text.trim_start().starts_with(']');

            if between_curly || between_square {
                if let Some(block) = self.active_block_mut() {
                    block.title = InlineTextTree::plain(left_text);
                }
                let middle_indent = format!("{}  ", base_indent);
                let middle_block = BlockRecord::plain_paragraph(&middle_indent);
                let closing_text = format!("{}{}", base_indent, right_text.trim_start());
                let closing_block = BlockRecord::plain_paragraph(&closing_text);

                self.blocks.insert(self.active_block_idx + 1, Arc::new(middle_block));
                self.blocks.insert(self.active_block_idx + 2, Arc::new(closing_block));
                self.active_block_idx += 1;
                self.cursor_offset = middle_indent.len();
                self.update_json_state();
                return;
            }

            // Case 2: Line ends with { or [ -> next line is indented +2 spaces
            if left_text.trim_end().ends_with('{') || left_text.trim_end().ends_with('[') {
                if let Some(block) = self.active_block_mut() {
                    block.title = InlineTextTree::plain(left_text);
                }
                let next_indent = format!("{}  {}", base_indent, right_text.trim_start());
                let new_block = BlockRecord::plain_paragraph(&next_indent);
                self.active_block_idx += 1;
                self.blocks.insert(self.active_block_idx, Arc::new(new_block));
                self.cursor_offset = leading_spaces + 2;
                self.update_json_state();
                return;
            }

            // Case 3: Normal JSON line split with base indentation preserved
            if let Some(block) = self.active_block_mut() {
                block.title = InlineTextTree::plain(left_text);
            }
            let next_line = format!("{}{}", base_indent, right_text.trim_start());
            let new_block = BlockRecord::plain_paragraph(&next_line);
            self.active_block_idx += 1;
            self.blocks.insert(self.active_block_idx, Arc::new(new_block));
            self.cursor_offset = leading_spaces;
            self.update_json_state();
            return;
        }

        // Table block in Rendered mode: Enter moves to next row in same column
        if !self.is_source_mode && let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let total_rows = table.total_row_count();
            if row + 1 < total_rows {
                self.active_table_cell = Some((row + 1, col));
                self.cursor_offset = table.get_cell(row + 1, col).map(|s| s.len()).unwrap_or(0);
            } else if let Some(block) = self.active_block_mut()
                && let BlockKind::Table(ref mut table) = block.kind
            {
                table.add_row();
                block.title = InlineTextTree::plain(table.to_markdown());
                self.active_table_cell = Some((total_rows, col));
                self.cursor_offset = 0;
            }
            return;
        }

        // PlainText or Source mode: raw line split
        if self.kind != DocumentKind::Markdown || self.is_source_mode {
            if let Some(block) = self.active_block_mut() {
                block.title = InlineTextTree::plain(left_text);
            }
            let new_block = BlockRecord::plain_paragraph(right_text);
            self.active_block_idx += 1;
            self.blocks.insert(self.active_block_idx, Arc::new(new_block));
            self.cursor_offset = 0;
            return;
        }

        // Special outdent case: pressing Enter in an empty list item decreases indent_depth first, then converts to Paragraph
        if current_is_empty && current_kind.is_list_item() {
            if let Some(block) = self.active_block_mut() {
                if block.indent_depth > 0 {
                    block.indent_depth -= 1;
                } else {
                    block.kind = BlockKind::Paragraph;
                }
                self.cursor_offset = 0;
            }
            return;
        }

        // Empty indented continuation paragraph exits indent cleanly on Enter
        if current_is_empty && current_kind == BlockKind::Paragraph && current_indent > 0 {
            if let Some(block) = self.active_block_mut() {
                block.indent_depth -= 1;
                self.cursor_offset = 0;
            }
            return;
        }

        // Separator line conversion on Enter in rendered mode:
        if current_kind == BlockKind::Paragraph && BlockKind::parse_separator_line(&current_text) {
            if let Some(block) = self.active_block_mut() {
                block.kind = BlockKind::Separator;
                block.title = InlineTextTree::plain("");
            }
            let new_block = BlockRecord::paragraph("");
            self.active_block_idx += 1;
            self.blocks.insert(self.active_block_idx, Arc::new(new_block));
            self.cursor_offset = 0;
            return;
        }

        // Enter on an existing Separator inserts an empty paragraph below
        if current_kind == BlockKind::Separator {
            let new_block = BlockRecord::paragraph("");
            self.active_block_idx += 1;
            self.blocks.insert(self.active_block_idx, Arc::new(new_block));
            self.cursor_offset = 0;
            return;
        }

        // Table creation trigger on Enter: typing delimiter line after header line in Rendered mode
        if current_kind == BlockKind::Paragraph && self.active_block_idx > 0 {
            let prev_idx = self.active_block_idx - 1;
            let prev_text = self.blocks[prev_idx].title.visible_text();
            if crate::engine::table::is_table_header_and_delimiter(&prev_text, &current_text)
                && let Some((mut table_data, _)) = crate::engine::table::parse_table_block(&[&prev_text, &current_text])
            {
                table_data.add_row(); // add 1 initial body row for instant typing
                self.blocks[prev_idx] = Arc::new(BlockRecord::table(table_data));
                self.blocks.remove(self.active_block_idx);
                self.active_block_idx = prev_idx;
                self.ensure_trailing_paragraph_after_structural();
                self.set_active_table_cell(prev_idx, 1, 0);
                return;
            }
        }

        // Table row absorption on Enter: typing a multi-column pipe line under an existing table
        if current_kind == BlockKind::Paragraph && self.active_block_idx > 0 {
            let prev_idx = self.active_block_idx - 1;
            if let Some(prev_arc) = self.blocks.get_mut(prev_idx)
                && matches!(prev_arc.kind, BlockKind::Table(_))
                && current_text.trim().starts_with('|')
                && current_text.contains('|')
            {
                let prev_block = Arc::make_mut(prev_arc);
                if let BlockKind::Table(ref mut table) = prev_block.kind {
                    let mut row_cells = crate::engine::table::split_table_row(&current_text);
                    let cols = table.column_count();
                    row_cells.resize(cols, String::new());
                    table.rows.push(row_cells);
                    prev_block.title = InlineTextTree::plain(table.to_markdown());
                }
                if let Some(cur_block) = self.active_block_mut() {
                    cur_block.title = InlineTextTree::plain("");
                }
                self.cursor_offset = 0;
                return;
            }
        }

        // For Quote: pressing Enter continues the quote. Only exit/outdent on double Enter (empty quote after quote)
        if current_is_empty && current_kind == BlockKind::Quote {
            let preceded_by_quote = self.active_block_idx > 0
                && self.blocks[self.active_block_idx - 1].effective_quote_depth() > 0;
            if preceded_by_quote {
                if let Some(block) = self.active_block_mut() {
                    if block.quote_depth > 0 {
                        block.quote_depth -= 1;
                    } else {
                        block.kind = BlockKind::Paragraph;
                    }
                    self.cursor_offset = 0;
                }
                return;
            }
        }

        // Split the inline tree into left and right parts
        let (left_tree, right_tree) = self.blocks[self.active_block_idx].title.split_at(offset);
        let next_kind = current_kind.newline_sibling_kind();
        let next_indent = if matches!(current_kind, BlockKind::FootnoteDefinition { .. }) {
            current_indent + 1
        } else {
            current_indent
        };

        // Update left block
        if let Some(block) = self.active_block_mut() {
            block.title = left_tree;
        }

        // Insert new right block preserving container nesting
        let new_block = BlockRecord::new(next_kind, right_tree)
            .with_indent(next_indent)
            .with_quote_depth(current_quote_depth);
        self.active_block_idx += 1;
        self.blocks.insert(self.active_block_idx, Arc::new(new_block));
        self.cursor_offset = 0;
    }

    /// Handles Backspace key: deletes preceding char, reverts block kind, or merges with previous block.
    pub fn backspace(&mut self) {
        self.invalidate_word_count();
        if self.active_block_idx >= self.blocks.len() {
            return;
        }

        // Table cell backspacing in Rendered mode:
        if !self.is_source_mode && matches!(self.blocks[self.active_block_idx].kind, BlockKind::Table(_)) {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let active_idx = self.active_block_idx;
            let cur_off = self.cursor_offset;
            enum TableBsAction {
                Done,
                DeleteRow,
                PrevCell,
                ClearCell,
            }
            let mut next_cursor = None;
            let action = if let Some(block) = self.active_block_mut()
                && let BlockKind::Table(ref mut table) = block.kind
            {
                if let Some(cell) = table.get_cell_mut(row, col) {
                    if cur_off > 0 && !cell.is_empty() {
                        let offset = floor_char_boundary(cell, cur_off);
                        let prev_char_idx = prev_char_boundary(cell, offset);
                        cell.remove(prev_char_idx);
                        next_cursor = Some(prev_char_idx);
                        block.title = InlineTextTree::plain(table.to_markdown());
                        TableBsAction::Done
                    } else if cur_off == 0
                        && row > 0
                        && col == 0
                        && table.rows.get(row - 1).is_some_and(|r| r.iter().all(|s| s.is_empty()))
                    {
                        TableBsAction::DeleteRow
                    } else {
                        TableBsAction::PrevCell
                    }
                } else {
                    TableBsAction::ClearCell
                }
            } else {
                TableBsAction::Done
            };
            if let Some(nc) = next_cursor {
                self.cursor_offset = nc;
            }
            match action {
                TableBsAction::Done => {}
                TableBsAction::DeleteRow => self.delete_table_row(active_idx, row),
                TableBsAction::PrevCell => self.table_prev_cell(),
                TableBsAction::ClearCell => {
                    self.active_table_cell = None;
                    self.cursor_offset = 0;
                }
            }
            return;
        }

        // If at start of block (offset 0):
        if self.cursor_offset == 0 {
            if self.kind != DocumentKind::Markdown || self.is_source_mode {
                if self.active_block_idx > 0 {
                    let current_block = self.blocks.remove(self.active_block_idx);
                    self.active_block_idx -= 1;
                    let prev_block = Arc::make_mut(&mut self.blocks[self.active_block_idx]);
                    let merge_pos = prev_block.title.visible_len();
                    let mut text = prev_block.title.visible_text();
                    text.push_str(&current_block.title.visible_text());
                    prev_block.title = InlineTextTree::plain(&text);
                    self.cursor_offset = merge_pos;
                    if self.kind == DocumentKind::Json {
                        self.update_json_state();
                    }
                }
                return;
            }

            let kind = self.blocks[self.active_block_idx].kind.clone();
            // If block is a Separator, delete it completely like Velotype
            if kind == BlockKind::Separator {
                if self.blocks.len() > 1 {
                    self.blocks.remove(self.active_block_idx);
                    if self.active_block_idx > 0 {
                        self.active_block_idx -= 1;
                        self.cursor_offset = self.blocks[self.active_block_idx].title.visible_len();
                    } else {
                        self.cursor_offset = 0;
                    }
                } else {
                    if let Some(block) = self.active_block_mut() {
                        block.kind = BlockKind::Paragraph;
                        block.title = InlineTextTree::plain("");
                    }
                    self.cursor_offset = 0;
                }
                return;
            }

            // If block is not a plain paragraph (e.g. Heading, Quote, List, Footnote), revert to Paragraph
            // and restore its markdown prefix so formatting characters never disappear!
            if kind != BlockKind::Paragraph {
                let prefix = match &kind {
                    BlockKind::Heading { level } => format!("{} ", "#".repeat(*level as usize)),
                    BlockKind::Quote => "> ".to_string(),
                    BlockKind::BulletedListItem => "- ".to_string(),
                    BlockKind::NumberedListItem { number } => format!("{number}. "),
                    BlockKind::TaskListItem { checked } => {
                        if *checked {
                            "- [x] ".to_string()
                        } else {
                            "- [ ] ".to_string()
                        }
                    }
                    BlockKind::FootnoteDefinition { id } => format!("[^{id}]: "),
                    _ => String::new(),
                };
                if let Some(block) = self.active_block_mut() {
                    let reverted_id = block.id;
                    if kind == BlockKind::Quote && block.quote_depth > 0 {
                        block.quote_depth -= 1;
                    } else {
                        block.kind = BlockKind::Paragraph;
                    }
                    block.html = None;
                    if !prefix.is_empty() {
                        let mut new_fragments = vec![InlineFragment::plain(&prefix)];
                        new_fragments.append(&mut block.title.fragments);
                        block.title = InlineTextTree::from_fragments(new_fragments);
                        self.cursor_offset = prefix.len();
                    }
                    self.shortcut_suppressed_block = Some(reverted_id);
                }
                if matches!(kind, BlockKind::FootnoteDefinition { .. }) {
                    self.resolve_footnotes();
                }
                return;
            }

            // Indented or quote-wrapped Paragraph steps out one nesting level on Backspace at offset 0
            if self.blocks[self.active_block_idx].indent_depth > 0
                || self.blocks[self.active_block_idx].quote_depth > 0
            {
                if let Some(block) = self.active_block_mut() {
                    if block.indent_depth > 0 {
                        block.indent_depth -= 1;
                    } else {
                        block.quote_depth -= 1;
                    }
                }
                return;
            }

            // If it is a paragraph and there is a preceding block, merge into it!
            if self.active_block_idx > 0 {
                let prev_kind = self.blocks[self.active_block_idx - 1].kind.clone();
                if prev_kind == BlockKind::Separator {
                    if self.blocks[self.active_block_idx].title.is_empty() {
                        self.blocks.remove(self.active_block_idx);
                        self.active_block_idx -= 1;
                        self.cursor_offset = 0;
                    }
                    return;
                }
                if let BlockKind::Table(ref table) = prev_kind {
                    if self.blocks[self.active_block_idx].title.is_empty() {
                        let last_row = table.total_row_count().saturating_sub(1);
                        let last_col = table.column_count().saturating_sub(1);
                        self.blocks.remove(self.active_block_idx);
                        self.set_active_table_cell(self.active_block_idx - 1, last_row, last_col);
                    }
                    return;
                }
                let current_block = Arc::unwrap_or_clone(self.blocks.remove(self.active_block_idx));
                self.active_block_idx -= 1;
                let prev_block = Arc::make_mut(&mut self.blocks[self.active_block_idx]);
                let merge_pos = prev_block.title.visible_len();
                prev_block.title.append_tree(current_block.title);
                self.cursor_offset = merge_pos;
            }
            return;
        }

        // Check for matching format delimiter pairs around cursor: e.g. **|**, *|*, ~~|~~, `|`, ***|***
        if self.kind == DocumentKind::Markdown && !self.is_source_mode {
            let pair_to_delete = {
                let current = &self.blocks[self.active_block_idx];
                let text = current.title.visible_text();
                let offset = floor_char_boundary(&text, self.cursor_offset);
                let (left, right) = safe_split_at(&text, offset);
                let pairs = [("***", "***"), ("**", "**"), ("~~", "~~"), ("*", "*"), ("`", "`")];
                let mut matched = None;
                for (open, close) in pairs {
                    if left.ends_with(open) && right.starts_with(close) {
                        matched = Some((offset - open.len(), offset + close.len()));
                        break;
                    }
                }
                matched
            };

            if let Some((range_start, range_end)) = pair_to_delete {
                if let Some(block) = self.active_block_mut() {
                    let edit_result = block.title.replace_visible_range_with_cursor(range_start..range_end, "", Some(range_start));
                    let new_offset = edit_result.map_offset(range_start);
                    block.title = edit_result.tree;
                    self.cursor_offset = new_offset.min(block.title.visible_len());
                }
                return;
            }
        }

        // For JSON mode: check for matching delimiters ({}, [], "")
        if self.kind == DocumentKind::Json {
            let pair_to_delete = {
                let current = &self.blocks[self.active_block_idx];
                let text = current.title.visible_text();
                let offset = floor_char_boundary(&text, self.cursor_offset);
                let (left, right) = safe_split_at(&text, offset);
                let pairs = [("{", "}"), ("[", "]"), ("\"", "\"")];
                let mut matched = None;
                for (open, close) in pairs {
                    if left.ends_with(open) && right.starts_with(close) {
                        matched = Some((offset - open.len(), offset + close.len()));
                        break;
                    }
                }
                matched
            };

            if let Some((range_start, range_end)) = pair_to_delete {
                if let Some(block) = self.active_block_mut() {
                    let text = block.title.visible_text();
                    let mut new_text = String::with_capacity(text.len());
                    new_text.push_str(&text[..range_start]);
                    new_text.push_str(&text[range_end..]);
                    block.title = InlineTextTree::plain(&new_text);
                }
                self.cursor_offset = range_start;
                self.update_json_state();
                return;
            }
        }

        // Inside block: check if cursor is directly after or inside a formatted fragment
        let (is_code_block, target_info) = {
            let current = &self.blocks[self.active_block_idx];
            let is_code = matches!(current.kind, BlockKind::CodeBlock { .. });
            let mut info = None;
            if self.kind == DocumentKind::Markdown && !self.is_source_mode && !is_code {
                let offset = self.cursor_offset;
                if offset > 0 {
                    let mut current_pos = 0;
                    for (idx, frag) in current.title.fragments.iter().enumerate() {
                        let frag_len = frag.text.len();
                        let frag_end = current_pos + frag_len;
                        if offset > current_pos && offset <= frag_end {
                            if let Some((open, close)) = crate::engine::inline::get_format_delimiters(frag.style) {
                                info = Some((idx, current_pos, open, close));
                            }
                            break;
                        }
                        current_pos = frag_end;
                    }
                }
            }
            (is_code, info)
        };

        if let Some((idx, target_frag_start, open, close)) = target_info {
            let offset = self.cursor_offset;
            if let Some(block) = self.active_block_mut() {
                let frag = &mut block.title.fragments[idx];
                let rel_offset = offset - target_frag_start;
                let old_text = frag.text.clone();
                frag.text = format!("{}{}{}", open, old_text, close);
                frag.style = crate::engine::inline::InlineStyle::plain();
                self.cursor_offset = target_frag_start + open.len() + rel_offset;
            }
            return;
        }

        // Inside block: delete previous character
        if self.kind != DocumentKind::Markdown || self.is_source_mode || is_code_block {
            let text = self.blocks[self.active_block_idx].title.visible_text();
            let offset = floor_char_boundary(&text, self.cursor_offset);
            if offset > 0 {
                let prev_char_idx = prev_char_boundary(&text, offset);
                let mut new_text = String::with_capacity(text.len());
                new_text.push_str(&text[..prev_char_idx]);
                new_text.push_str(&text[offset..]);
                if let Some(block) = self.active_block_mut() {
                    block.title = InlineTextTree::plain(&new_text);
                }
                self.cursor_offset = prev_char_idx;
                if self.kind == DocumentKind::Json {
                    self.update_json_state();
                }
            }
            return;
        }

        let (prev_idx, offset) = {
            let current = &self.blocks[self.active_block_idx];
            let visible_text = current.title.visible_text();
            let offset = floor_char_boundary(&visible_text, self.cursor_offset);
            if offset > 0 {
                let prev_idx = prev_char_boundary(&visible_text, offset);
                (Some(prev_idx), offset)
            } else {
                (None, offset)
            }
        };

        if let Some(prev_idx) = prev_idx
            && let Some(block) = self.active_block_mut()
        {
            let edit_result = block.title.replace_visible_range_with_cursor(prev_idx..offset, "", Some(prev_idx));
            let new_offset = edit_result.map_offset(prev_idx);
            block.title = edit_result.tree;
            self.cursor_offset = new_offset.min(block.title.visible_len());
        }
    }

    /// Handles Delete key: deletes character after caret or merges following block.
    pub fn delete(&mut self) {
        self.invalidate_word_count();
        if self.active_block_idx >= self.blocks.len() {
            return;
        }

        // For Table cell editing in Rendered mode:
        if !self.is_source_mode && matches!(self.blocks[self.active_block_idx].kind, BlockKind::Table(_)) {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let cur_off = self.cursor_offset;
            if let Some(block) = self.active_block_mut()
                && let BlockKind::Table(ref mut table) = block.kind
                && let Some(cell) = table.get_cell_mut(row, col)
            {
                let cell_len = cell.len();
                let offset = floor_char_boundary(cell, cur_off);
                if offset < cell_len {
                    let next_char_len = cell[offset..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
                    if next_char_len > 0 {
                        cell.drain(offset..offset + next_char_len);
                        block.title = InlineTextTree::plain(table.to_markdown());
                    }
                }
            }
            return;
        }

        if self.blocks[self.active_block_idx].kind == BlockKind::Separator {
            if self.blocks.len() > 1 {
                self.blocks.remove(self.active_block_idx);
                if self.active_block_idx >= self.blocks.len() {
                    self.active_block_idx = self.blocks.len() - 1;
                }
                self.cursor_offset = 0;
            } else {
                if let Some(block) = self.active_block_mut() {
                    block.kind = BlockKind::Paragraph;
                    block.title = InlineTextTree::plain("");
                }
                self.cursor_offset = 0;
            }
            return;
        }

        let (current_len, is_code_block) = {
            let current = &self.blocks[self.active_block_idx];
            (current.title.visible_len(), matches!(current.kind, BlockKind::CodeBlock { .. }))
        };

        if self.cursor_offset >= current_len {
            // At end of block: merge next block into this one
            if self.active_block_idx + 1 < self.blocks.len() {
                if self.blocks[self.active_block_idx + 1].kind == BlockKind::Separator {
                    // Do not merge next Separator into current block
                    return;
                }
                let next_block = Arc::unwrap_or_clone(self.blocks.remove(self.active_block_idx + 1));
                let is_plain_merge = self.kind != DocumentKind::Markdown || self.is_source_mode;
                if let Some(current_block) = self.active_block_mut() {
                    if is_plain_merge {
                        let mut text = current_block.title.visible_text();
                        text.push_str(&next_block.title.visible_text());
                        current_block.title = InlineTextTree::plain(&text);
                    } else {
                        current_block.title.append_tree(next_block.title);
                    }
                }
                if is_plain_merge && self.kind == DocumentKind::Json {
                    self.update_json_state();
                }
            }
            return;
        }

        // Check for matching format delimiter pairs around cursor: e.g. **|**, *|*, ~~|~~, `|`, ***|***
        if self.kind == DocumentKind::Markdown && !self.is_source_mode {
            let pair_to_delete = {
                let current = &self.blocks[self.active_block_idx];
                let text = current.title.visible_text();
                let offset = floor_char_boundary(&text, self.cursor_offset);
                let (left, right) = safe_split_at(&text, offset);
                let pairs = [("***", "***"), ("**", "**"), ("~~", "~~"), ("*", "*"), ("`", "`")];
                let mut matched = None;
                for (open, close) in pairs {
                    if left.ends_with(open) && right.starts_with(close) {
                        matched = Some((offset - open.len(), offset + close.len()));
                        break;
                    }
                }
                matched
            };

            if let Some((range_start, range_end)) = pair_to_delete {
                if let Some(block) = self.active_block_mut() {
                    let edit_result = block.title.replace_visible_range_with_cursor(range_start..range_end, "", Some(range_start));
                    let new_offset = edit_result.map_offset(range_start);
                    block.title = edit_result.tree;
                    self.cursor_offset = new_offset.min(block.title.visible_len());
                }
                return;
            }
        }

        // For JSON mode: check for matching delimiters ({}, [], "")
        if self.kind == DocumentKind::Json {
            let pair_to_delete = {
                let current = &self.blocks[self.active_block_idx];
                let text = current.title.visible_text();
                let offset = floor_char_boundary(&text, self.cursor_offset);
                let (left, right) = safe_split_at(&text, offset);
                let pairs = [("{", "}"), ("[", "]"), ("\"", "\"")];
                let mut matched = None;
                for (open, close) in pairs {
                    if left.ends_with(open) && right.starts_with(close) {
                        matched = Some((offset - open.len(), offset + close.len()));
                        break;
                    }
                }
                matched
            };

            if let Some((range_start, range_end)) = pair_to_delete {
                if let Some(block) = self.active_block_mut() {
                    let text = block.title.visible_text();
                    let mut new_text = String::with_capacity(text.len());
                    new_text.push_str(&text[..range_start]);
                    new_text.push_str(&text[range_end..]);
                    block.title = InlineTextTree::plain(&new_text);
                }
                self.cursor_offset = range_start;
                self.update_json_state();
                return;
            }
        }

        if self.kind != DocumentKind::Markdown || self.is_source_mode || is_code_block {
            let current_text = self.blocks[self.active_block_idx].title.visible_text();
            let offset = floor_char_boundary(&current_text, self.cursor_offset);
            let next_char_end = current_text[offset..]
                .chars()
                .next()
                .map(|c| offset + c.len_utf8())
                .unwrap_or(current_len);
            let mut new_text = String::with_capacity(current_text.len());
            new_text.push_str(&current_text[..offset]);
            new_text.push_str(&current_text[next_char_end..]);
            if let Some(block) = self.active_block_mut() {
                block.title = InlineTextTree::plain(&new_text);
            }
            if self.kind == DocumentKind::Json {
                self.update_json_state();
            }
            return;
        }

        let (next_idx, offset) = {
            let current = &self.blocks[self.active_block_idx];
            let visible_text = current.title.visible_text();
            let offset = floor_char_boundary(&visible_text, self.cursor_offset);
            if offset < visible_text.len() {
                let next_idx = next_char_boundary(&visible_text, offset);
                (Some(next_idx), offset)
            } else {
                (None, offset)
            }
        };

        if let Some(next_idx) = next_idx
            && let Some(block) = self.active_block_mut()
        {
            let edit_result = block.title.replace_visible_range_with_cursor(offset..next_idx, "", Some(offset));
            let new_offset = edit_result.map_offset(offset);
            block.title = edit_result.tree;
            self.cursor_offset = new_offset.min(block.title.visible_len());
        }
    }

    /// Normalizes any completed inline formatting in the active block whose delimiters are no longer enclosing the caret.
    pub fn normalize_active_block_if_cursor_outside(&mut self) {
        if self.kind != DocumentKind::Markdown || self.is_source_mode {
            return;
        }
        let cursor = self.cursor_offset;
        let link_refs = self.link_reference_definitions();
        let Some(block) = self.active_block_mut() else {
            return;
        };
        if matches!(
            block.kind,
            BlockKind::CodeBlock { .. }
                | BlockKind::HtmlBlock
                | BlockKind::Comment
                | BlockKind::LinkReferenceDef { .. }
        ) {
            return;
        }
        let edit_result = block
            .title
            .normalize_inline_syntax_with_cursor_and_refs(Some(cursor), &link_refs);
        let mapped = edit_result.map_offset(cursor);
        block.title = edit_result.tree;
        self.cursor_offset = mapped.min(block.title.visible_len());
        self.resolve_footnotes();
    }

    /// Caret navigation: left
    pub fn move_left(&mut self) {
        if self.blocks.is_empty() {
            self.cursor_offset = 0;
            self.active_block_idx = 0;
            self.active_table_cell = None;
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        if let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
            && !self.is_source_mode
        {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let cell = table.get_cell(row, col).unwrap_or("");
            let safe_offset = floor_char_boundary(cell, self.cursor_offset);
            if safe_offset > 0 {
                self.cursor_offset = prev_char_boundary(cell, safe_offset);
            } else if row > 0 || col > 0 {
                self.table_prev_cell();
            } else if self.active_block_idx > 0 {
                self.active_block_idx -= 1;
                self.active_table_cell = None;
                self.cursor_offset = self.blocks[self.active_block_idx].title.visible_len();
            }
            return;
        }
        if self.cursor_offset > 0 {
            let text = self.blocks[self.active_block_idx].title.visible_text();
            self.cursor_offset = prev_char_boundary(&text, self.cursor_offset);
        } else if self.active_block_idx > 0 {
            self.active_block_idx -= 1;
            self.active_table_cell = None;
            if let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
                && !self.is_source_mode
            {
                let last_row = table.total_row_count().saturating_sub(1);
                let last_col = table.column_count().saturating_sub(1);
                self.set_active_table_cell(self.active_block_idx, last_row, last_col);
            } else {
                self.cursor_offset = self.blocks[self.active_block_idx].title.visible_len();
            }
        }
    }

    /// Caret navigation: right
    pub fn move_right(&mut self) {
        if self.blocks.is_empty() {
            self.cursor_offset = 0;
            self.active_block_idx = 0;
            self.active_table_cell = None;
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        if let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
            && !self.is_source_mode
        {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let cell = table.get_cell(row, col).unwrap_or("");
            let safe_offset = floor_char_boundary(cell, self.cursor_offset);
            if safe_offset < cell.len() {
                self.cursor_offset = next_char_boundary(cell, safe_offset);
            } else {
                let last_row = table.total_row_count().saturating_sub(1);
                let last_col = table.column_count().saturating_sub(1);
                if row < last_row || col < last_col {
                    self.table_next_cell();
                } else if self.active_block_idx + 1 < self.blocks.len() {
                    self.active_block_idx += 1;
                    self.active_table_cell = None;
                    self.cursor_offset = 0;
                }
            }
            return;
        }
        let len = self.blocks[self.active_block_idx].title.visible_len();
        if self.cursor_offset < len {
            let text = self.blocks[self.active_block_idx].title.visible_text();
            self.cursor_offset = next_char_boundary(&text, self.cursor_offset);
        } else if self.active_block_idx + 1 < self.blocks.len() {
            self.active_block_idx += 1;
            if let BlockKind::Table(_) = self.blocks[self.active_block_idx].kind
                && !self.is_source_mode
            {
                self.active_table_cell = Some((0, 0));
                self.cursor_offset = 0;
            } else {
                self.active_table_cell = None;
                self.cursor_offset = 0;
            }
        }
    }

    /// Caret navigation: up
    pub fn move_up(&mut self) {
        if self.blocks.is_empty() {
            self.cursor_offset = 0;
            self.active_block_idx = 0;
            self.active_table_cell = None;
            return;
        }
        if self.active_block_idx > 0 {
            self.active_block_idx -= 1;
            self.active_table_cell = None;
            self.clamp_cursor_to_block(self.cursor_offset);
        } else {
            self.cursor_offset = 0;
        }
    }

    /// Caret navigation: down
    pub fn move_down(&mut self) {
        if self.blocks.is_empty() {
            self.cursor_offset = 0;
            self.active_block_idx = 0;
            self.active_table_cell = None;
            return;
        }
        if self.active_block_idx + 1 < self.blocks.len() {
            self.active_block_idx += 1;
            self.active_table_cell = None;
            self.clamp_cursor_to_block(self.cursor_offset);
        } else {
            self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
            self.active_table_cell = None;
            self.clamp_cursor_to_block(usize::MAX);
        }
    }

    /// Caret navigation: home
    pub fn move_home(&mut self) {
        self.cursor_offset = 0;
    }

    /// Caret navigation: end
    pub fn move_end(&mut self) {
        if self.blocks.is_empty() {
            self.cursor_offset = 0;
            self.active_block_idx = 0;
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        self.clamp_cursor_to_block(usize::MAX);
    }

    /// Caret navigation: jump one word left within current block or cell.
    pub fn move_word_left(&mut self) {
        if self.blocks.is_empty() {
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        if let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
            && !self.is_source_mode
        {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let cell = table.get_cell(row, col).unwrap_or("");
            let pos = floor_char_boundary(cell, self.cursor_offset);
            if pos == 0 {
                self.move_left();
            } else {
                self.cursor_offset = crate::engine::str_util::step_word_left(cell, pos);
            }
            return;
        }
        let text = self.blocks[self.active_block_idx].title.visible_text();
        let pos = floor_char_boundary(&text, self.cursor_offset);
        if pos == 0 {
            self.move_left();
        } else {
            self.cursor_offset = crate::engine::str_util::step_word_left(&text, pos);
        }
    }

    /// Caret navigation: jump one word right within current block or cell.
    pub fn move_word_right(&mut self) {
        if self.blocks.is_empty() {
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        if let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
            && !self.is_source_mode
        {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let cell = table.get_cell(row, col).unwrap_or("");
            let pos = floor_char_boundary(cell, self.cursor_offset);
            if pos >= cell.len() {
                self.move_right();
            } else {
                self.cursor_offset = crate::engine::str_util::step_word_right(cell, pos);
            }
            return;
        }
        let text = self.blocks[self.active_block_idx].title.visible_text();
        let pos = floor_char_boundary(&text, self.cursor_offset);
        if pos >= text.len() {
            self.move_right();
        } else {
            self.cursor_offset = crate::engine::str_util::step_word_right(&text, pos);
        }
    }

    /// Deletes from the previous word start up to the cursor within the active block/cell.
    pub fn delete_word_backward(&mut self) {
        if self.blocks.is_empty() {
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        if !self.is_source_mode
            && let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
        {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let current = table.get_cell(row, col).unwrap_or("").to_string();
            let pos = floor_char_boundary(&current, self.cursor_offset);
            if pos == 0 {
                self.backspace();
                return;
            }
            let target = crate::engine::str_util::step_word_left(&current, pos);
            let mut updated = current;
            updated.drain(target..pos);
            let block = std::sync::Arc::make_mut(&mut self.blocks[self.active_block_idx]);
            if let BlockKind::Table(ref mut table) = block.kind {
                if let Some(cell_mut) = table.get_cell_mut(row, col) {
                    *cell_mut = updated;
                }
                let md = table.to_markdown();
                block.title = InlineTextTree::plain(&md);
            }
            self.cursor_offset = target;
            self.invalidate_word_count();
            return;
        }
        let text = self.blocks[self.active_block_idx].title.visible_text();
        let pos = floor_char_boundary(&text, self.cursor_offset);
        if pos == 0 {
            self.backspace();
            return;
        }
        let target = crate::engine::str_util::step_word_left(&text, pos);
        let edit_result = self.blocks[self.active_block_idx]
            .title
            .replace_visible_range_with_cursor(target..pos, "", Some(target));
        let new_off = edit_result.map_offset(target);
        let block = std::sync::Arc::make_mut(&mut self.blocks[self.active_block_idx]);
        block.title = edit_result.tree;
        let len = block.title.visible_len();
        self.cursor_offset = new_off.min(len);
        self.invalidate_word_count();
        self.update_json_state();
    }

    /// Deletes from the cursor to the next word end within the active block/cell.
    pub fn delete_word_forward(&mut self) {
        if self.blocks.is_empty() {
            return;
        }
        self.active_block_idx = self.active_block_idx.min(self.blocks.len() - 1);
        if !self.is_source_mode
            && let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
        {
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            let current = table.get_cell(row, col).unwrap_or("").to_string();
            let pos = floor_char_boundary(&current, self.cursor_offset);
            if pos >= current.len() {
                self.delete();
                return;
            }
            let target = crate::engine::str_util::step_word_right(&current, pos);
            let mut updated = current;
            updated.drain(pos..target);
            let block = std::sync::Arc::make_mut(&mut self.blocks[self.active_block_idx]);
            if let BlockKind::Table(ref mut table) = block.kind {
                if let Some(cell_mut) = table.get_cell_mut(row, col) {
                    *cell_mut = updated;
                }
                let md = table.to_markdown();
                block.title = InlineTextTree::plain(&md);
            }
            self.cursor_offset = pos;
            self.invalidate_word_count();
            return;
        }
        let text = self.blocks[self.active_block_idx].title.visible_text();
        let pos = floor_char_boundary(&text, self.cursor_offset);
        if pos >= text.len() {
            self.delete();
            return;
        }
        let target = crate::engine::str_util::step_word_right(&text, pos);
        let edit_result = self.blocks[self.active_block_idx]
            .title
            .replace_visible_range_with_cursor(pos..target, "", Some(pos));
        let new_off = edit_result.map_offset(pos);
        let block = std::sync::Arc::make_mut(&mut self.blocks[self.active_block_idx]);
        block.title = edit_result.tree;
        let len = block.title.visible_len();
        self.cursor_offset = new_off.min(len);
        self.invalidate_word_count();
        self.update_json_state();
    }

    /// Toggles task checkbox state at index.
    pub fn toggle_task(&mut self, block_idx: usize) {
        if self
            .blocks
            .get(block_idx)
            .is_some_and(|b| matches!(b.kind, BlockKind::TaskListItem { .. }))
            && let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut)
            && let BlockKind::TaskListItem { checked } = &mut block.kind
        {
            *checked = !*checked;
            self.invalidate_word_count();
        }
    }

    /// Converts document to Source mode (raw markdown line-by-line).
    pub fn switch_to_source_mode(&mut self) {
        if self.is_source_mode {
            return;
        }
        let full_md = self.to_markdown();
        let lines: Vec<&str> = full_md.lines().collect();
        let mut new_blocks = Vec::with_capacity(lines.len().max(1));
        if lines.is_empty() {
            new_blocks.push(std::sync::Arc::new(BlockRecord::plain_paragraph("")));
        } else {
            for line in lines {
                new_blocks.push(std::sync::Arc::new(BlockRecord::plain_paragraph(line)));
            }
        }
        self.blocks = new_blocks;
        self.is_source_mode = true;
        self.active_table_cell = None;
        self.active_block_idx = self.active_block_idx.min(self.blocks.len().saturating_sub(1));
        self.clamp_cursor_to_block(self.cursor_offset);
        self.invalidate_word_count();
    }

    /// Converts document to Rendered mode (parsed rich semantic blocks).
    pub fn switch_to_rendered_mode(&mut self) {
        if !self.is_source_mode {
            return;
        }
        let full_md = self.to_markdown();
        self.blocks = crate::engine::state::wrap_blocks(parse_markdown_to_blocks(&full_md));
        self.is_source_mode = false;
        self.active_table_cell = None;
        self.active_block_idx = self.active_block_idx.min(self.blocks.len().saturating_sub(1));
        self.clamp_cursor_to_block(self.cursor_offset);
        self.invalidate_word_count();
    }

    /// Creates a point-in-time snapshot of the document.
    pub fn snapshot(&self, selection: Option<CrossBlockSelection>) -> HistorySnapshot {
        HistorySnapshot {
            blocks: std::sync::Arc::new(self.blocks.clone()),
            active_block_idx: self.active_block_idx,
            cursor_offset: self.cursor_offset,
            active_table_cell: self.active_table_cell,
            selection,
            is_source_mode: self.is_source_mode,
        }
    }

    /// Restores the document state from a history snapshot and returns any restored selection.
    pub fn restore_snapshot(&mut self, snapshot: HistorySnapshot) -> Option<CrossBlockSelection> {
        self.invalidate_word_count();
        if snapshot.is_source_mode && !self.is_source_mode {
            let mut out = Vec::with_capacity(snapshot.blocks.len());
            for b in snapshot.blocks.iter() {
                out.push(b.title.visible_text());
            }
            let md = out.join("\n");
            self.blocks = crate::engine::state::wrap_blocks(parse_markdown_to_blocks(&md));
        } else if !snapshot.is_source_mode && self.is_source_mode {
            let md = serialize_blocks_to_markdown(&snapshot.blocks);
            let lines: Vec<&str> = md.lines().collect();
            let mut new_blocks = Vec::with_capacity(lines.len().max(1));
            if lines.is_empty() {
                new_blocks.push(std::sync::Arc::new(BlockRecord::plain_paragraph("")));
            } else {
                for line in lines {
                    new_blocks.push(std::sync::Arc::new(BlockRecord::plain_paragraph(line)));
                }
            }
            self.blocks = new_blocks;
        } else {
            self.blocks = (*snapshot.blocks).clone();
            self.is_source_mode = snapshot.is_source_mode;
        }

        if self.blocks.is_empty() {
            self.blocks.push(std::sync::Arc::new(BlockRecord::paragraph("")));
        }
        if self.kind == DocumentKind::Json {
            self.update_json_state();
        }
        self.active_block_idx = snapshot.active_block_idx.min(self.blocks.len().saturating_sub(1));
        self.active_table_cell = if !self.is_source_mode
            && let BlockKind::Table(ref table) = self.blocks[self.active_block_idx].kind
            && let Some((row, col)) = snapshot.active_table_cell
            && table.total_row_count() > 0
            && table.column_count() > 0
        {
            Some((
                row.min(table.total_row_count() - 1),
                col.min(table.column_count() - 1),
            ))
        } else {
            None
        };
        self.clamp_cursor_to_block(snapshot.cursor_offset);
        snapshot.selection
    }

    /// Extracts text corresponding to a selection across one or multiple blocks.
    pub fn selected_text(&self, selection: &CrossBlockSelection) -> Option<String> {
        let (start, end) = selection.normalized();
        if start.block_idx == end.block_idx {
            let block = self.blocks.get(start.block_idx)?;
            let text = block.title.visible_text();
            let from = floor_char_boundary(&text, start.offset);
            let to = floor_char_boundary(&text, end.offset).max(from);
            if from < to {
                Some(safe_slice(&text, from..to).to_string())
            } else {
                None
            }
        } else {
            let mut parts = Vec::new();
            for idx in start.block_idx..=end.block_idx {
                let Some(block) = self.blocks.get(idx) else { continue };
                let text = block.title.visible_text();
                let len = text.len();
                if idx == start.block_idx {
                    let from = floor_char_boundary(&text, start.offset);
                    parts.push(safe_slice(&text, from..len).to_string());
                } else if idx == end.block_idx {
                    let to = floor_char_boundary(&text, end.offset);
                    parts.push(safe_slice(&text, 0..to).to_string());
                } else {
                    parts.push(text);
                }
            }
            Some(parts.join("\n"))
        }
    }

    /// Deletes selected text range, preserving inline formatting and using single-pass drain.
    pub fn delete_selection(&mut self, selection: CrossBlockSelection) -> bool {
        if selection.is_empty() || self.blocks.is_empty() {
            return false;
        }

        self.invalidate_word_count();
        let (start, end) = selection.normalized();
        if start.block_idx >= self.blocks.len() {
            return false;
        }

        if start.block_idx == end.block_idx {
            let is_plain_mode = self.kind != DocumentKind::Markdown
                || self.is_source_mode
                || matches!(self.blocks[start.block_idx].kind, BlockKind::CodeBlock { .. });

            let target_cursor = if matches!(self.blocks[start.block_idx].kind, BlockKind::Table(_)) && !self.is_source_mode {
                self.blocks[start.block_idx] = std::sync::Arc::new(BlockRecord::paragraph(""));
                self.active_table_cell = None;
                Some(0)
            } else if is_plain_mode {
                let text = self.blocks[start.block_idx].title.visible_text();
                let from = floor_char_boundary(&text, start.offset);
                let to = floor_char_boundary(&text, end.offset).max(from);
                if from < to {
                    let mut new_text = String::with_capacity(text.len() - (to - from));
                    new_text.push_str(&text[..from]);
                    new_text.push_str(&text[to..]);
                    std::sync::Arc::make_mut(&mut self.blocks[start.block_idx]).title = InlineTextTree::plain(&new_text);
                    Some(from)
                } else {
                    None
                }
            } else {
                let text = self.blocks[start.block_idx].title.visible_text();
                let from = floor_char_boundary(&text, start.offset);
                let to = floor_char_boundary(&text, end.offset).max(from);
                if from < to {
                    let block = std::sync::Arc::make_mut(&mut self.blocks[start.block_idx]);
                    let edit_result = block.title.replace_visible_range_with_cursor(from..to, "", Some(from));
                    let new_offset = edit_result.map_offset(from);
                    block.title = edit_result.tree;
                    let after_text = block.title.visible_text();
                    Some(floor_char_boundary(&after_text, new_offset))
                } else {
                    None
                }
            };
            if let Some(cursor) = target_cursor {
                self.set_cursor(start.block_idx, cursor);
            }
        } else {
            let end_block_idx = end.block_idx.min(self.blocks.len() - 1);
            let start_is_structural = !self.is_source_mode
                && matches!(
                    self.blocks[start.block_idx].kind,
                    BlockKind::Table(_) | BlockKind::Separator
                );
            let start_is_code = matches!(self.blocks[start.block_idx].kind, BlockKind::CodeBlock { .. });
            let start_left = if start_is_structural {
                InlineTextTree::plain("")
            } else {
                let text = self.blocks[start.block_idx].title.visible_text();
                let from = floor_char_boundary(&text, start.offset);
                self.blocks[start.block_idx].title.split_at(from).0
            };

            let end_is_table = !self.is_source_mode && matches!(self.blocks[end_block_idx].kind, BlockKind::Table(_));
            let end_right = if end_is_table {
                InlineTextTree::plain("")
            } else {
                let text = self.blocks[end_block_idx].title.visible_text();
                let to = floor_char_boundary(&text, end.offset);
                self.blocks[end_block_idx].title.split_at(to).1
            };

            let mut merged_tree = start_left;
            if self.kind != DocumentKind::Markdown || self.is_source_mode || start_is_code {
                let mut plain = merged_tree.visible_text();
                plain.push_str(&end_right.visible_text());
                merged_tree = InlineTextTree::plain(&plain);
            } else {
                merged_tree.append_tree(end_right);
            }

            let total_blocks = self.blocks.len();
            let start_block = std::sync::Arc::make_mut(&mut self.blocks[start.block_idx]);
            if start_is_structural || (merged_tree.is_empty() && start.block_idx == 0 && end_block_idx + 1 == total_blocks) {
                start_block.kind = BlockKind::Paragraph;
            }
            start_block.title = merged_tree;

            if start.block_idx < end_block_idx {
                self.blocks.drain(start.block_idx + 1..=end_block_idx);
            }
            let start_len = self.blocks[start.block_idx].title.visible_len();
            self.set_cursor(start.block_idx, start.offset.min(start_len));
        }

        if self.kind == DocumentKind::Json {
            self.update_json_state();
        } else if self.kind == DocumentKind::Markdown && !self.is_source_mode {
            if let Some(block) = self.active_block_mut() {
                block.refresh_html();
            }
            self.resolve_footnotes();
        }

        true
    }
}

fn should_split_plain_multiline_paste(lines: &[&str]) -> bool {
    if lines.iter().any(|line| line.trim().is_empty()) {
        return false;
    }
    let non_blank_count = lines.iter().filter(|line| !line.trim().is_empty()).count();
    non_blank_count >= 2 && lines.iter().all(|line| is_plain_inline_paste_line(line))
}

fn is_plain_inline_paste_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with('<') {
        return is_closed_inline_html_line(trimmed);
    }
    !(trimmed.starts_with("```")
        || trimmed.starts_with("~~~")
        || trimmed.starts_with('>')
        || trimmed.starts_with('|')
        || trimmed.starts_with("$$")
        || trimmed.starts_with("![")
        || trimmed.starts_with('\t')
        || line.starts_with("    ")
        || is_simple_list_marker(trimmed)
        || is_simple_atx_heading(trimmed)
        || is_simple_separator(trimmed)
        || is_setext_underline(trimmed)
        || is_simple_reference_definition(trimmed))
}

fn is_closed_inline_html_line(trimmed: &str) -> bool {
    let Some(tagged) = trimmed.strip_prefix('<') else {
        return false;
    };
    if tagged.starts_with('/') || tagged.starts_with('!') || tagged.starts_with('?') {
        return false;
    }
    let name_len = tagged
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .count();
    if name_len == 0 {
        return false;
    }
    let name = tagged[..name_len].to_ascii_lowercase();
    let Some(next) = tagged[name_len..].chars().next() else {
        return false;
    };
    if !matches!(next, '>' | ' ' | '\t' | '/') {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    super::html::is_inline_tag(&name)
        && !lower.contains("<script")
        && !lower.contains("<style")
        && lower.contains(&format!("</{name}>"))
}

fn is_simple_list_marker(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'-' | b'*' | b'+') && bytes[1].is_ascii_whitespace()
    {
        return true;
    }
    let Some(marker_end) = trimmed.find(['.', ')']) else {
        return false;
    };
    marker_end > 0
        && marker_end <= 9
        && trimmed[..marker_end].bytes().all(|b| b.is_ascii_digit())
        && trimmed
            .as_bytes()
            .get(marker_end + 1)
            .is_some_and(|b| b.is_ascii_whitespace())
}

fn is_simple_atx_heading(trimmed: &str) -> bool {
    let count = trimmed.bytes().take_while(|b| *b == b'#').count();
    (1..=6).contains(&count)
        && trimmed
            .as_bytes()
            .get(count)
            .is_some_and(|b| b.is_ascii_whitespace())
}

fn is_simple_separator(trimmed: &str) -> bool {
    let core: Vec<u8> = trimmed
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    core.len() >= 3
        && core.iter().all(|b| *b == core[0])
        && matches!(core[0], b'-' | b'*' | b'_')
}

fn is_setext_underline(trimmed: &str) -> bool {
    let core = trimmed.trim_end();
    core.len() >= 3 && (core.bytes().all(|b| b == b'=') || core.bytes().all(|b| b == b'-'))
}

fn is_simple_reference_definition(trimmed: &str) -> bool {
    trimmed.starts_with('[') && trimmed.contains("]:")
}
