//! Interactive GFM table layout and styling definitions.

use gpui::*;
use crate::engine::table::TableAlign;

/// Returns the GPUI text alignment matching the semantic table column alignment.
#[inline]
pub fn table_align_to_gpui(align: TableAlign) -> TextAlign {
    match align {
        TableAlign::Left => TextAlign::Left,
        TableAlign::Center => TextAlign::Center,
        TableAlign::Right => TextAlign::Right,
    }
}
