//! Cross-block selection and auto-scroll engine for Marklet.

use std::ops::Range;

/// An endpoint of a cross-block selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionEndpoint {
    pub block_idx: usize,
    pub offset: usize,
}

impl SelectionEndpoint {
    pub fn new(block_idx: usize, offset: usize) -> Self {
        Self { block_idx, offset }
    }
}

/// A cross-block selection defined by an anchor (where drag started) and focus (where drag currently is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrossBlockSelection {
    pub anchor: SelectionEndpoint,
    pub focus: SelectionEndpoint,
}

impl CrossBlockSelection {
    pub fn new(anchor: SelectionEndpoint, focus: SelectionEndpoint) -> Self {
        Self { anchor, focus }
    }

    /// Returns `(start, end)` ordered by document sequence.
    pub fn normalized(&self) -> (SelectionEndpoint, SelectionEndpoint) {
        if self.anchor.block_idx < self.focus.block_idx
            || (self.anchor.block_idx == self.focus.block_idx && self.anchor.offset <= self.focus.offset)
        {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor.block_idx == self.focus.block_idx && self.anchor.offset == self.focus.offset
    }

    /// Whether this block index is at least partially covered by the selection.
    pub fn covers_block(&self, block_idx: usize) -> bool {
        let (start, end) = self.normalized();
        block_idx >= start.block_idx && block_idx <= end.block_idx
    }

    /// Returns the character range `0..len` selected in `block_idx`, or `None` if unselected.
    pub fn selected_range_for_block(&self, block_idx: usize, block_len: usize) -> Option<Range<usize>> {
        let (start, end) = self.normalized();
        if block_idx < start.block_idx || block_idx > end.block_idx {
            return None;
        }

        let from = if block_idx == start.block_idx {
            start.offset.min(block_len)
        } else {
            0
        };

        let to = if block_idx == end.block_idx {
            end.offset.min(block_len)
        } else {
            block_len
        };

        if from <= to {
            Some(from..to)
        } else {
            None
        }
    }
}

/// Auto-scroll controller for vertical drag selection.
#[derive(Clone, Debug, Default)]
pub struct AutoScrollController {
    /// Pixels from the edge where auto-scroll begins.
    pub edge_threshold: f32,
    /// Minimum step in pixels per frame/tick.
    pub min_step: f32,
    /// Maximum step in pixels per frame/tick.
    pub max_step: f32,
}

impl AutoScrollController {
    pub fn new() -> Self {
        Self {
            edge_threshold: 40.0,
            min_step: 6.0,
            max_step: 45.0,
        }
    }

    /// Computes the vertical scroll delta (in pixels) given current mouse y and viewport boundaries.
    /// Returns positive delta to scroll up, negative delta to scroll down, or None if in deadzone.
    pub fn compute_scroll_delta(
        &self,
        mouse_y: f32,
        viewport_top: f32,
        viewport_bottom: f32,
    ) -> Option<f32> {
        let viewport_height = viewport_bottom - viewport_top;
        if viewport_height <= 1.0 {
            return None;
        }
        let effective_threshold = self.edge_threshold.min(viewport_height / 3.0);
        if effective_threshold <= 0.0 {
            return None;
        }

        // Dragging above or near top edge
        if mouse_y < viewport_top + effective_threshold {
            let overflow = (viewport_top + effective_threshold - mouse_y).max(1.0);
            let speed = (self.min_step + overflow * 0.4).min(self.max_step);
            return Some(speed);
        }

        // Dragging below or near bottom edge
        if mouse_y > viewport_bottom - effective_threshold {
            let overflow = (mouse_y - (viewport_bottom - effective_threshold)).max(1.0);
            let speed = (self.min_step + overflow * 0.4).min(self.max_step);
            return Some(-speed);
        }

        None
    }
}
