//! JSON formatting, minification, and validation operations for Document.

use std::sync::Arc;
use super::Document;
use crate::engine::json::{format_json, minify_json, validate_json};
use crate::engine::state::{BlockRecord, DocumentKind};

impl Document {
    /// Updates internal JSON folding state and syntax validation diagnostics.
    pub fn update_json_state(&mut self) {
        if self.kind == DocumentKind::Json {
            let raw_lines: Vec<String> = self.blocks.iter().map(|b| b.title.visible_text()).collect();
            self.json_fold.update_from_lines(&raw_lines);
            self.json_diagnostic = validate_json(&self.to_markdown());
        }
    }

    pub fn format_json_document(&mut self) -> Result<(), String> {
        if self.kind != DocumentKind::Json {
            return Ok(());
        }
        let full_text = self.to_markdown();
        let formatted = format_json(&full_text)?;
        let lines: Vec<&str> = formatted.lines().collect();
        let blocks: Vec<Arc<BlockRecord>> = lines
            .into_iter()
            .map(|l| Arc::new(BlockRecord::plain_paragraph(l)))
            .collect();
        if blocks.is_empty() {
            self.blocks = vec![Arc::new(BlockRecord::plain_paragraph(""))];
        } else {
            self.blocks = blocks;
        }
        self.invalidate_word_count();
        self.update_json_state();
        self.active_block_idx = self.active_block_idx.min(self.blocks.len().saturating_sub(1));
        self.clamp_cursor_to_block(self.cursor_offset);
        Ok(())
    }

    pub fn minify_json_document(&mut self) -> Result<(), String> {
        if self.kind != DocumentKind::Json {
            return Ok(());
        }
        let full_text = self.to_markdown();
        let minified = minify_json(&full_text)?;
        self.blocks = vec![Arc::new(BlockRecord::plain_paragraph(&minified))];
        self.invalidate_word_count();
        self.update_json_state();
        self.active_block_idx = 0;
        self.clamp_cursor_to_block(self.cursor_offset);
        Ok(())
    }
}
