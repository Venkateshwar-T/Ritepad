//! GFM table cell navigation and structural row/column mutations for Document.

use super::Document;
use crate::engine::inline::InlineTextTree;
use crate::engine::state::{BlockKind, BlockRecord};

impl Document {
    /// Sets active table cell and positions cursor at cell end.
    pub fn set_active_table_cell(&mut self, block_idx: usize, row: usize, col: usize) {
        self.active_block_idx = block_idx;
        self.active_table_cell = Some((row, col));
        if let Some(block) = self.blocks.get(block_idx)
            && let BlockKind::Table(ref table) = block.kind
        {
            self.cursor_offset = table.get_cell(row, col).map(|s| s.len()).unwrap_or(0);
        }
    }

    /// Moves focus to next table cell (or creates a new row if at end of table).
    pub fn table_next_cell(&mut self) {
        let Some(block_ref) = self.blocks.get(self.active_block_idx) else {
            return;
        };
        let BlockKind::Table(ref table) = block_ref.kind else {
            return;
        };
        let cols = table.column_count();
        let total_rows = table.total_row_count();
        if cols == 0 || total_rows == 0 {
            return;
        }
        let (row, col) = self.active_table_cell.unwrap_or((0, 0));
        if col + 1 < cols {
            self.active_table_cell = Some((row, col + 1));
            self.cursor_offset = table.get_cell(row, col + 1).map(|s| s.len()).unwrap_or(0);
        } else if row + 1 < total_rows {
            self.active_table_cell = Some((row + 1, 0));
            self.cursor_offset = table.get_cell(row + 1, 0).map(|s| s.len()).unwrap_or(0);
        } else if let Some(block) = self.blocks.get_mut(self.active_block_idx).map(std::sync::Arc::make_mut)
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
        if let Some(block) = self.blocks.get(self.active_block_idx)
            && let BlockKind::Table(ref table) = block.kind
        {
            let cols = table.column_count();
            if cols == 0 {
                return;
            }
            let (row, col) = self.active_table_cell.unwrap_or((0, 0));
            if col > 0 {
                self.active_table_cell = Some((row, col - 1));
                self.cursor_offset = table.get_cell(row, col - 1).map(|s| s.len()).unwrap_or(0);
            } else if row > 0 {
                self.active_table_cell = Some((row - 1, cols - 1));
                self.cursor_offset = table.get_cell(row - 1, cols - 1).map(|s| s.len()).unwrap_or(0);
            }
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
