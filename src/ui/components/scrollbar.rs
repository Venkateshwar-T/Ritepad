//! Custom scrollbar state and layout helpers for Marklet.

/// Tracks an active scrollbar drag session mapping mouse pointer to document offset.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollbarDragSession {
    pub pointer_offset_y: f32,
    pub track_height: f32,
    pub thumb_height: f32,
    pub max_scroll_y: f32,
}
