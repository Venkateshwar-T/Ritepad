//! Text geometry, line measurements, and cursor bounds for GPUI layout.

use gpui::*;
use std::ops::Range;

/// Computes byte ranges of each hard-line (`\n`-separated) segment in text.
pub fn hard_line_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (idx, _) in text.match_indices('\n') {
        ranges.push(start..idx);
        start = idx + 1;
    }
    ranges.push(start..text.len());
    ranges
}

/// Map a flat visible-text offset to `(line_index, offset_within_line)`.
pub fn line_index_for_offset(ranges: &[Range<usize>], offset: usize) -> (usize, usize) {
    if ranges.is_empty() {
        return (0, 0);
    }
    let clamped = offset.min(ranges.last().map(|r| r.end).unwrap_or(0));
    for (i, range) in ranges.iter().enumerate() {
        if clamped <= range.end {
            return (i, clamped.saturating_sub(range.start));
        }
    }
    let last = ranges.len() - 1;
    (last, ranges[last].len())
}

/// Clips a byte offset to the preceding UTF-8 scalar boundary.
pub fn floor_char_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// Computes the left edge of a shaped line within aligned text bounds.
pub fn aligned_line_left(
    line: &WrappedLine,
    bounds: Bounds<Pixels>,
    align: TextAlign,
) -> Pixels {
    let slack = (bounds.size.width - line.width()).max(px(0.0));
    match align {
        TextAlign::Left => bounds.left(),
        TextAlign::Center => bounds.left() + slack / 2.0,
        TextAlign::Right => bounds.left() + slack,
    }
}

/// Returns the full height of a hard line including its soft-wrapped rows.
pub fn wrapped_line_height(line: &WrappedLine, line_height: Pixels) -> Pixels {
    line.size(line_height).height
}

/// Computes prefix-sum vertical top offsets for a sequence of heights in O(N).
#[allow(dead_code)]
pub fn compute_line_tops(heights: &[Pixels]) -> Vec<Pixels> {
    let mut tops = Vec::with_capacity(heights.len());
    let mut current = px(0.0);
    for h in heights {
        tops.push(current);
        current += *h;
    }
    tops
}

/// Calculates the index range of items intersecting the viewport plus overscan,
/// along with top and bottom spacer heights for windowed virtualization.
pub fn calculate_visible_range(
    heights: &[Pixels],
    scroll_offset_y: Pixels,
    viewport_height: Pixels,
    overscan: Pixels,
) -> (usize, usize, Pixels, Pixels) {
    if heights.is_empty() {
        return (0, 0, px(0.0), px(0.0));
    }

    let total_height = heights.iter().copied().fold(px(0.0), |acc, h| acc + h);
    let effective_scroll = scroll_offset_y.max(px(0.0)).min(total_height);
    let view_min = (effective_scroll - overscan).max(px(0.0));
    let view_max = effective_scroll + viewport_height + overscan;

    let mut first_visible = None;
    let mut last_visible = 0;
    let mut current_y = px(0.0);
    let mut top_spacer = px(0.0);

    for (idx, &h) in heights.iter().enumerate() {
        let bottom = current_y + h;
        if bottom >= view_min && first_visible.is_none() {
            first_visible = Some(idx);
            top_spacer = current_y;
        }
        if current_y <= view_max {
            last_visible = idx;
        }
        current_y = bottom;
    }

    let (first, last, top_spacer) = match first_visible {
        Some(f) => {
            let l = last_visible.max(f).min(heights.len().saturating_sub(1));
            (f, l, top_spacer)
        }
        None => {
            let l = heights.len().saturating_sub(1);
            let ts = (total_height - heights[l]).max(px(0.0));
            (l, l, ts)
        }
    };

    let bottom_spacer = if last + 1 < heights.len() {
        heights[last + 1..].iter().copied().fold(px(0.0), |acc, h| acc + h)
    } else {
        px(0.0)
    };

    (first, last, top_spacer, bottom_spacer)
}


/// Sums heights of hard lines preceding `line_idx`.
pub fn wrapped_line_top(
    lines: &[WrappedLine],
    line_height: Pixels,
    line_idx: usize,
) -> Pixels {
    let mut top = px(0.0);
    for line in lines.iter().take(line_idx) {
        top += wrapped_line_height(line, line_height);
    }
    top
}

/// Finds the hard line containing a vertical offset and its local y position.
pub fn wrapped_line_for_y(
    lines: &[WrappedLine],
    line_height: Pixels,
    relative_y: Pixels,
) -> Option<(usize, Pixels)> {
    if lines.is_empty() {
        return None;
    }

    let mut top = px(0.0);
    for (line_idx, line) in lines.iter().enumerate() {
        let height = wrapped_line_height(line, line_height);
        if relative_y < top + height || line_idx + 1 == lines.len() {
            return Some((line_idx, (relative_y - top).max(px(0.0))));
        }
        top += height;
    }

    Some((lines.len() - 1, px(0.0)))
}

/// Returns the byte offset at a shaped soft-wrap boundary.
fn wrap_boundary_offset(line: &WrappedLine, wrap_idx: usize) -> Option<usize> {
    let boundary = line.wrap_boundaries().get(wrap_idx)?;
    let run = line.unwrapped_layout.runs.get(boundary.run_ix)?;
    let glyph = run.glyphs.get(boundary.glyph_ix)?;
    Some(glyph.index)
}

/// Lists byte offsets that delimit the line's soft-wrapped rows.
pub fn wrapped_row_offsets(line: &WrappedLine) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(line.wrap_boundaries().len() + 2);
    offsets.push(0);
    for wrap_idx in 0..line.wrap_boundaries().len() {
        if let Some(offset) = wrap_boundary_offset(line, wrap_idx) {
            offsets.push(offset.min(line.len()));
        }
    }
    offsets.push(line.len());
    offsets.dedup();
    offsets
}

/// Computes the aligned x origin of one soft-wrapped row.
pub fn wrapped_row_origin_x(
    line: &WrappedLine,
    bounds: Bounds<Pixels>,
    align: TextAlign,
    row_start: usize,
    row_end: usize,
) -> Pixels {
    let row_width =
        line.unwrapped_layout.x_for_index(row_end) - line.unwrapped_layout.x_for_index(row_start);
    let align_width = line.width();
    let slack = (align_width - row_width).max(px(0.0));
    let line_left = aligned_line_left(line, bounds, align);
    match align {
        TextAlign::Left => line_left,
        TextAlign::Center => line_left + slack / 2.0,
        TextAlign::Right => line_left + slack,
    }
}

/// Locates a byte offset within a shaped line.
pub fn position_for_offset(
    line: &WrappedLine,
    offset: usize,
    line_height: Pixels,
    prefer_next_wrap_start: bool,
) -> Option<Point<Pixels>> {
    let offsets = wrapped_row_offsets(line);
    for row_idx in 0..offsets.len().saturating_sub(1) {
        let row_start = offsets[row_idx];
        let row_end = offsets[row_idx + 1];
        let is_start_of_wrapped_row = prefer_next_wrap_start && row_idx > 0 && offset == row_start;
        if is_start_of_wrapped_row || (offset >= row_start && offset < row_end) {
            let row_start_x = line.unwrapped_layout.x_for_index(row_start);
            let x = line.unwrapped_layout.x_for_index(offset) - row_start_x;
            return Some(point(x, line_height * row_idx as f32));
        }
    }

    line.position_for_index(offset, line_height)
}

/// Returns the cursor rectangle for a flat visible-text byte offset.
pub fn cursor_bounds_for_offset(
    lines: &[WrappedLine],
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    text: &str,
    offset: usize,
    align: TextAlign,
    cursor_width: Pixels,
) -> Option<Bounds<Pixels>> {
    let ranges = hard_line_ranges(text);
    let (line_idx, offset_in_line) = line_index_for_offset(&ranges, offset);
    let layout = lines.get(line_idx)?;
    let origin_x = aligned_line_left(layout, bounds, align);
    let cursor_pos = position_for_offset(layout, offset_in_line, line_height, true)?;
    let y_offset = bounds.top() + wrapped_line_top(lines, line_height, line_idx);
    Some(Bounds::new(
        point(origin_x + cursor_pos.x, y_offset + cursor_pos.y),
        size(cursor_width, line_height),
    ))
}

/// Splits a flat byte range into painted rectangles across hard and soft lines.
pub fn range_segment_bounds(
    lines: &[WrappedLine],
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    text: &str,
    range: Range<usize>,
    align: TextAlign,
) -> Vec<Bounds<Pixels>> {
    if range.start >= range.end || lines.is_empty() {
        return Vec::new();
    }

    let ranges = hard_line_ranges(text);
    let (start_line, start_offset) = line_index_for_offset(&ranges, range.start);
    let (end_line, end_offset) = line_index_for_offset(&ranges, range.end);
    let mut segments = Vec::new();

    for (line_idx, hard_range) in ranges
        .iter()
        .enumerate()
        .take(end_line + 1)
        .skip(start_line)
    {
        let line_start = if line_idx == start_line {
            start_offset
        } else {
            0
        };
        let line_end = if line_idx == end_line {
            end_offset
        } else {
            hard_range.len()
        };
        let Some(line) = lines.get(line_idx) else {
            continue;
        };
        let line_top = bounds.top() + wrapped_line_top(lines, line_height, line_idx);
        let offsets = wrapped_row_offsets(line);

        for row_idx in 0..offsets.len().saturating_sub(1) {
            let row_start = offsets[row_idx];
            let row_end = offsets[row_idx + 1];
            let seg_start = line_start.max(row_start).min(row_end);
            let seg_end = line_end.min(row_end).max(row_start);
            if seg_start >= seg_end {
                continue;
            }

            let row_start_x = line.unwrapped_layout.x_for_index(row_start);
            let start_x = line.unwrapped_layout.x_for_index(seg_start) - row_start_x;
            let end_x = line.unwrapped_layout.x_for_index(seg_end) - row_start_x;
            let origin_x = aligned_line_left(line, bounds, align);
            let y = line_top + line_height * row_idx as f32;
            segments.push(Bounds::from_corners(
                point(origin_x + start_x, y),
                point(origin_x + end_x, y + line_height),
            ));
        }
    }

    segments
}
