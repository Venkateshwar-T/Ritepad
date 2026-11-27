//! Undo and Redo history engine for Marklet.

use std::collections::VecDeque;
use std::sync::Arc;
use crate::engine::selection::CrossBlockSelection;
use crate::engine::state::BlockRecord;

/// A point-in-time snapshot of the document state and cursor using per-block CoW sharing.
#[derive(Clone, Debug, PartialEq)]
pub struct HistorySnapshot {
    pub blocks: Arc<Vec<Arc<BlockRecord>>>,
    pub active_block_idx: usize,
    pub cursor_offset: usize,
    pub active_table_cell: Option<(usize, usize)>,
    pub selection: Option<CrossBlockSelection>,
    pub is_source_mode: bool,
}

/// Manages undo and redo history stacks using an O(1) ring buffer.
#[derive(Clone, Debug)]
pub struct HistoryEngine {
    undo_stack: VecDeque<HistorySnapshot>,
    redo_stack: VecDeque<HistorySnapshot>,
    max_history: usize,
}

impl HistoryEngine {
    /// Creates a new history engine with the given capacity limit.
    pub fn new(max_history: usize) -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history: max_history.max(10),
        }
    }

    /// Pushes a snapshot onto the undo stack and clears the redo stack.
    /// Deduplicates identical consecutive snapshots in O(1) via Arc pointer check,
    /// falling back to content equality only if pointers differ.
    pub fn push_snapshot(&mut self, snapshot: HistorySnapshot) {
        if let Some(top) = self.undo_stack.back() {
            let blocks_equal = Arc::ptr_eq(&top.blocks, &snapshot.blocks)
                || (top.blocks.len() == snapshot.blocks.len()
                    && top
                        .blocks
                        .iter()
                        .zip(snapshot.blocks.iter())
                        .all(|(a, b)| Arc::ptr_eq(a, b) || a == b));
            if blocks_equal
                && top.active_block_idx == snapshot.active_block_idx
                && top.cursor_offset == snapshot.cursor_offset
                && top.active_table_cell == snapshot.active_table_cell
                && top.is_source_mode == snapshot.is_source_mode
                && top.selection == snapshot.selection
            {
                return;
            }
        }

        self.undo_stack.push_back(snapshot);
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
        self.redo_stack.clear();
    }

    /// Undoes the last change: pops from undo stack, saves `current` to redo stack,
    /// and returns the state to restore.
    pub fn undo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let previous = self.undo_stack.pop_back()?;
        self.redo_stack.push_back(current);
        if self.redo_stack.len() > self.max_history {
            self.redo_stack.pop_front();
        }
        Some(previous)
    }

    /// Redoes the last undone change: pops from redo stack, saves `current` to undo stack,
    /// and returns the state to restore.
    pub fn redo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let next = self.redo_stack.pop_back()?;
        self.undo_stack.push_back(current);
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
        Some(next)
    }

    /// Returns true if an undo operation is available.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns true if a redo operation is available.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Clears both undo and redo histories.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

impl Default for HistoryEngine {
    fn default() -> Self {
        Self::new(100)
    }
}
