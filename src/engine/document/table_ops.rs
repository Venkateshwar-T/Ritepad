//! GFM table cell navigation and structural row/column mutations for Document.

use super::Document;
use crate::engine::inline::InlineTextTree;
use crate::engine::state::{BlockKind, BlockRecord};
use crate::engine::str_util::floor_char_boundary;

impl Document {
    /// Parses a table cell's raw Markdown inline syntax into an `InlineTextTree` using document link refs.
    pub fn parse_table_cell_tree(&self, cell: &str) -> InlineTextTree {
        let link_refs = self.link_reference_definitions();
        InlineTextTree::parse_markdown_with_link_references(cell, &link_refs)
    }

    /// Returns the rendered visible text of a table cell at `(block_idx, row, col)`.
    pub fn table_cell_visible_text(&self, block_idx: usize, row: usize, col: usize) -> String {
        let Some(block) = self.blocks.get(block_idx) else {
            return String::new();
        };
        let BlockKind::Table(ref table) = block.kind else {
            return String::new();
        };
        let raw = table.get_cell(row, col).unwrap_or("");
        self.parse_table_cell_tree(raw).visible_text()
    }

    /// Returns the visible byte length of a table cell at `(block_idx, row, col)`.
    pub fn table_cell_visible_len(&self, block_idx: usize, row: usize, col: usize) -> usize {
        self.table_cell_visible_text(block_idx, row, col).len()
    }

    /// Maps a visible byte offset inside `(block_idx, row, col)` to its Markdown source offset in the table block.
    pub fn table_cell_source_offset(
        &self,
        block_idx: usize,
        row: usize,
        col: usize,
        visible_offset: usize,
    ) -> usize {
        let Some(block) = self.blocks.get(block_idx) else {
            return 0;
        };
        let BlockKind::Table(ref table) = block.kind else {
            return 0;
        };
        let raw = table.get_cell(row, col).unwrap_or("");
        let tree = self.parse_table_cell_tree(raw);
        let clamped = visible_offset.min(tree.visible_len());
        let md_offset = tree.visible_to_markdown_offset(clamped, true);
        table.source_offset_for_cell(row, col, md_offset)
    }

    /// Applies a visible-range edit inside a rendered table cell, triggering inline Markdown normalization.
    pub(crate) fn replace_table_cell_visible_range(
        &mut self,
        block_idx: usize,
        row: usize,
        col: usize,
        visible_range: std::ops::Range<usize>,
        replacement: &str,
        target_cursor: Option<usize>,
    ) -> bool {
        let link_refs = self.link_reference_definitions();
        let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut) else {
            return false;
        };
        let BlockKind::Table(ref mut table) = block.kind else {
            return false;
        };
        let Some(cell_mut) = table.get_cell_mut(row, col) else {
            return false;
        };
        let tree = InlineTextTree::parse_markdown_with_link_references(cell_mut, &link_refs);
        let visible = tree.visible_text();
        let from = floor_char_boundary(&visible, visible_range.start);
        let to = floor_char_boundary(&visible, visible_range.end).max(from);
        let desired = target_cursor.unwrap_or(from + replacement.len());
        let edit_result =
            tree.replace_visible_range_with_cursor_and_refs(from..to, replacement, Some(desired), &link_refs);
        let mapped = edit_result.map_offset(desired);
        let new_visible_len = edit_result.tree.visible_len();
        *cell_mut = edit_result.tree.to_markdown();
        block.title = InlineTextTree::plain(table.to_markdown());
        self.cursor_offset = mapped.min(new_visible_len);
        self.invalidate_word_count();
        true
    }

    /// Sets active table cell and positions cursor at visible cell end.
    pub fn set_active_table_cell(&mut self, block_idx: usize, row: usize, col: usize) {
        self.active_block_idx = block_idx;
        self.active_table_cell = Some((row, col));
        self.cursor_offset = self.table_cell_visible_len(block_idx, row, col);
    }

    /// Moves focus to next table cell (or creates a new row if at end of table).
    pub fn table_next_cell(&mut self) {
        let block_idx = self.active_block_idx;
        let Some((cols, total_rows)) = self.blocks.get(block_idx).and_then(|b| {
            if let BlockKind::Table(ref table) = b.kind {
                Some((table.column_count(), table.total_row_count()))
            } else {
                None
            }
        }) else {
            return;
        };
        if cols == 0 || total_rows == 0 {
            return;
        }
        let (row, col) = self.active_table_cell.unwrap_or((0, 0));
        if col + 1 < cols {
            self.set_active_table_cell(block_idx, row, col + 1);
        } else if row + 1 < total_rows {
            self.set_active_table_cell(block_idx, row + 1, 0);
        } else if let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut)
            && let BlockKind::Table(ref mut table) = block.kind
        {
            table.add_row();
            self.active_table_cell = Some((total_rows, 0));
            self.cursor_offset = 0;
            block.title = InlineTextTree::plain(table.to_markdown());
            self.invalidate_word_count();
        }
    }

    /// Moves focus to previous table cell.
    pub fn table_prev_cell(&mut self) {
        let block_idx = self.active_block_idx;
        let Some(cols) = self.blocks.get(block_idx).and_then(|b| {
            if let BlockKind::Table(ref table) = b.kind {
                Some(table.column_count())
            } else {
                None
            }
        }) else {
            return;
        };
        if cols == 0 {
            return;
        }
        let (row, col) = self.active_table_cell.unwrap_or((0, 0));
        if col > 0 {
            self.set_active_table_cell(block_idx, row, col - 1);
        } else if row > 0 {
            self.set_active_table_cell(block_idx, row - 1, cols - 1);
        }
    }

    /// Ensures that if the document ends on a structural block (Table or Separator)
    /// that cannot host typing below it, a blank paragraph is appended.
    pub fn ensure_trailing_paragraph_after_structural(&mut self) {
        if let Some(last) = self.blocks.last()
            && matches!(last.kind, BlockKind::Table(_) | BlockKind::Separator)
        {
            self.blocks.push(std::sync::Arc::new(BlockRecord::paragraph("")));
            self.invalidate_word_count();
        }
    }

    /// Appends a new column to the table at `block_idx`.
    pub fn add_table_column(&mut self, block_idx: usize) {
        self.invalidate_word_count();
        if self
            .blocks
            .get(block_idx)
            .is_some_and(|b| matches!(b.kind, BlockKind::Table(_)))
            && let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut)
            && let BlockKind::Table(ref mut table) = block.kind
        {
            table.append_column(crate::engine::table::TableAlign::Left);
            let new_col = table.column_count().saturating_sub(1);
            block.title = InlineTextTree::plain(table.to_markdown());
            let current_row = self.active_table_cell.map(|(r, _)| r).unwrap_or(0);
            self.set_active_table_cell(block_idx, current_row, new_col);
        }
    }

    /// Appends a new body row to the table at `block_idx`.
    pub fn add_table_row(&mut self, block_idx: usize) {
        self.invalidate_word_count();
        if self
            .blocks
            .get(block_idx)
            .is_some_and(|b| matches!(b.kind, BlockKind::Table(_)))
            && let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut)
            && let BlockKind::Table(ref mut table) = block.kind
        {
            table.add_row();
            let new_row = table.rows.len();
            block.title = InlineTextTree::plain(table.to_markdown());
            let current_col = self.active_table_cell.map(|(_, c)| c).unwrap_or(0);
            self.set_active_table_cell(block_idx, new_row, current_col);
        }
    }

    /// Deletes a row (visual index: 0 = header, 1.. = body rows).
    pub fn delete_table_row(&mut self, block_idx: usize, visual_row: usize) {
        self.invalidate_word_count();
        if !self
            .blocks
            .get(block_idx)
            .is_some_and(|b| matches!(b.kind, BlockKind::Table(_)))
        {
            return;
        }
        let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut) else {
            return;
        };
        let BlockKind::Table(ref mut table) = block.kind else {
            return;
        };

        if visual_row == 0 {
            // Header row deletion: promote first body row to header if body rows exist
            if table.rows.is_empty() {
                // Deleting header of a 0-body-row table empties it -> replace with empty paragraph
                self.delete_table(block_idx);
                return;
            }
            table.headers = table.rows.remove(0);
        } else {
            let body_idx = visual_row - 1;
            if body_idx < table.rows.len() {
                table.remove_row(body_idx);
            }
        }

        block.title = InlineTextTree::plain(table.to_markdown());
        let total_rows = table.total_row_count();
        let current_col = self.active_table_cell.map(|(_, c)| c).unwrap_or(0).min(table.column_count().saturating_sub(1));
        let next_row = visual_row.min(total_rows.saturating_sub(1));
        self.set_active_table_cell(block_idx, next_row, current_col);
    }

    /// Deletes a column at `col_idx` from the table at `block_idx`.
    pub fn delete_table_column(&mut self, block_idx: usize, col_idx: usize) {
        self.invalidate_word_count();
        if !self
            .blocks
            .get(block_idx)
            .is_some_and(|b| matches!(b.kind, BlockKind::Table(_)))
        {
            return;
        }
        let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut) else {
            return;
        };
        let BlockKind::Table(ref mut table) = block.kind else {
            return;
        };

        if table.column_count() <= 1 {
            // Removing the last column empties the table -> replace with empty paragraph
            self.delete_table(block_idx);
            return;
        }

        table.remove_column(col_idx);
        block.title = InlineTextTree::plain(table.to_markdown());
        let new_cols = table.column_count();
        let current_row = self.active_table_cell.map(|(r, _)| r).unwrap_or(0);
        let next_col = col_idx.min(new_cols.saturating_sub(1));
        self.set_active_table_cell(block_idx, current_row, next_col);
    }

    /// Deletes the table block entirely, replacing it with an empty paragraph.
    pub fn delete_table(&mut self, block_idx: usize) {
        self.invalidate_word_count();
        if block_idx < self.blocks.len() {
            self.blocks[block_idx] = std::sync::Arc::new(BlockRecord::paragraph(""));
            self.active_block_idx = block_idx;
            self.active_table_cell = None;
            self.cursor_offset = 0;
        }
    }

    /// Sets column alignment for column `col_idx` in the table at `block_idx`.
    pub fn set_table_column_alignment(&mut self, block_idx: usize, col_idx: usize, align: crate::engine::table::TableAlign) {
        self.invalidate_word_count();
        if self
            .blocks
            .get(block_idx)
            .is_some_and(|b| matches!(b.kind, BlockKind::Table(_)))
            && let Some(block) = self.blocks.get_mut(block_idx).map(std::sync::Arc::make_mut)
            && let BlockKind::Table(ref mut table) = block.kind
        {
            table.set_alignment(col_idx, align);
            block.title = InlineTextTree::plain(table.to_markdown());
        }
    }
}
