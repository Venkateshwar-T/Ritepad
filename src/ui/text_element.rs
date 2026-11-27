//! High-performance, pixel-exact GPUI text element that shapes text runs natively,
//! eliminates layout-shifting cursors, and supports multiline rendering.

use gpui::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

const MAX_SHAPE_CACHE_ENTRIES: usize = 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
struct ShapeCacheKey {
    text: String,
    runs_hash: u64,
    font_size_bits: u32,
    line_height_bits: u32,
    wrap_width_bits: Option<u32>,
}

struct ShapeCacheEntry {
    lines: Rc<Vec<WrappedLine>>,
    total_size: Size<Pixels>,
    last_used: u64,
}

#[derive(Default)]
struct ShapeCache {
    entries: HashMap<ShapeCacheKey, ShapeCacheEntry>,
    tick: u64,
}

impl ShapeCache {
    fn get(&mut self, key: &ShapeCacheKey) -> Option<(Rc<Vec<WrappedLine>>, Size<Pixels>)> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used = tick;
            return Some((entry.lines.clone(), entry.total_size));
        }
        None
    }

    fn insert(&mut self, key: ShapeCacheKey, lines: Rc<Vec<WrappedLine>>, total_size: Size<Pixels>) {
        if self.entries.len() >= MAX_SHAPE_CACHE_ENTRIES && !self.entries.contains_key(&key) {
            let cutoff = self.tick.saturating_sub((MAX_SHAPE_CACHE_ENTRIES / 2) as u64);
            self.entries.retain(|_, v| v.last_used > cutoff);
            if self.entries.len() >= MAX_SHAPE_CACHE_ENTRIES {
                self.entries.clear();
            }
        }
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        self.entries.insert(
            key,
            ShapeCacheEntry {
                lines,
                total_size,
                last_used: tick,
            },
        );
    }
}

thread_local! {
    static SHAPE_CACHE: RefCell<ShapeCache> = RefCell::new(ShapeCache::default());
}

fn hash_text_runs(runs: &[TextRun]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    runs.len().hash(&mut hasher);
    for run in runs {
        run.len.hash(&mut hasher);
        run.font.family.hash(&mut hasher);
        run.font.weight.hash(&mut hasher);
        run.font.style.hash(&mut hasher);
        run.color.h.to_bits().hash(&mut hasher);
        run.color.s.to_bits().hash(&mut hasher);
        run.color.l.to_bits().hash(&mut hasher);
        run.color.a.to_bits().hash(&mut hasher);
        run.background_color.is_some().hash(&mut hasher);
        if let Some(bg) = run.background_color {
            bg.h.to_bits().hash(&mut hasher);
            bg.s.to_bits().hash(&mut hasher);
            bg.l.to_bits().hash(&mut hasher);
            bg.a.to_bits().hash(&mut hasher);
        }
        run.underline.is_some().hash(&mut hasher);
        if let Some(ul) = run.underline {
            f32::from(ul.thickness).to_bits().hash(&mut hasher);
            ul.wavy.hash(&mut hasher);
        }
        run.strikethrough.is_some().hash(&mut hasher);
    }
    hasher.finish()
}

use super::text_layout::{
    aligned_line_left, cursor_bounds_for_offset, floor_char_boundary, hard_line_ranges,
    position_for_offset, range_segment_bounds, wrapped_line_for_y, wrapped_line_height,
    wrapped_line_top,
};
use crate::engine::inline::InlineSpan;

/// Cached layout information for an edited text block.
#[derive(Clone)]
pub struct CachedBlockLayout {
    pub lines: Rc<Vec<WrappedLine>>,
    pub bounds: Bounds<Pixels>,
    pub line_height: Pixels,
    pub text: SharedString,
    pub align: TextAlign,
}

impl CachedBlockLayout {
    /// Hit-tests a window point to a scalar-aligned UTF-8 character index.
    pub fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.text.is_empty() || self.lines.is_empty() {
            return 0;
        }

        if position.y < self.bounds.top() {
            return 0;
        }
        if position.y > self.bounds.bottom() {
            return self.text.len();
        }

        let ranges = hard_line_ranges(&self.text);
        let relative_y = position.y - self.bounds.top();
        let Some((line_idx, y_in_line)) =
            wrapped_line_for_y(&self.lines, self.line_height, relative_y)
        else {
            return 0;
        };

        let (Some(layout), Some(range)) = (self.lines.get(line_idx), ranges.get(line_idx)) else {
            return 0;
        };
        let origin_x = aligned_line_left(layout, self.bounds, self.align);

        let offset_in_line = match layout.closest_index_for_position(
            point(position.x - origin_x, y_in_line),
            self.line_height,
        ) {
            Ok(idx) | Err(idx) => idx,
        };

        floor_char_boundary(
            &self.text,
            range.start + offset_in_line.min(range.len()),
        )
    }

    /// Computes the horizontal pixel position of a cursor offset.
    pub fn current_cursor_x(&self, cursor_offset: usize) -> Pixels {
        let lines = &self.lines;
        if lines.is_empty() {
            return px(0.0);
        }
        let ranges = hard_line_ranges(&self.text);
        let (current_line_idx, offset_in_line) =
            super::text_layout::line_index_for_offset(&ranges, cursor_offset);
        if let Some(pos) = lines.get(current_line_idx).and_then(|current_layout| {
            position_for_offset(current_layout, offset_in_line, self.line_height, true)
        }) {
            return pos.x;
        }
        px(0.0)
    }

    /// Computes the exact screen bounds of the cursor at the given offset.
    pub fn cursor_bounds(&self, cursor_offset: usize) -> Option<Bounds<Pixels>> {
        if self.lines.is_empty() {
            return Some(Bounds::new(self.bounds.origin, size(px(1.5), self.line_height)));
        }
        cursor_bounds_for_offset(
            &self.lines,
            self.bounds,
            self.line_height,
            &self.text,
            cursor_offset,
            self.align,
            px(1.5),
        )
    }

    /// Attempts to move the cursor vertically within this block's shaped lines.
    /// Returns `Some(new_offset)` if within the block, or `None` if crossing the boundary.
    pub fn move_cursor_vertically(
        &self,
        cursor_offset: usize,
        direction: i32,
        preferred_x: Pixels,
    ) -> Option<usize> {
        let lines = &self.lines;
        if lines.is_empty() {
            return None;
        }

        let ranges = hard_line_ranges(&self.text);
        let (current_line_idx, offset_in_line) =
            super::text_layout::line_index_for_offset(&ranges, cursor_offset);
        let current_layout = lines.get(current_line_idx)?;
        let current_position = position_for_offset(
            current_layout,
            offset_in_line,
            self.line_height,
            true,
        )?;

        let current_y =
            wrapped_line_top(lines, self.line_height, current_line_idx)
                + current_position.y;
        let target_y = if direction < 0 {
            current_y - self.line_height + self.line_height / 2.0
        } else {
            current_y + self.line_height + self.line_height / 2.0
        };
        if target_y < px(0.0) {
            return None;
        }

        let total_height = lines.iter().fold(px(0.0), |height, line| {
            height + wrapped_line_height(line, self.line_height)
        });
        if target_y >= total_height {
            return None;
        }

        let (target_line_idx, target_y_in_line) =
            wrapped_line_for_y(lines, self.line_height, target_y)?;
        let target_layout = &lines[target_line_idx];
        let target_point = point(preferred_x, target_y_in_line);
        let target_offset_in_line = match target_layout
            .closest_index_for_position(target_point, self.line_height)
        {
            Ok(idx) | Err(idx) => idx,
        };

        let flat_offset = ranges[target_line_idx].start + target_offset_in_line;
        Some(floor_char_boundary(&self.text, flat_offset))
    }

    /// Computes the entry offset when focus enters this block vertically.
    pub fn entry_offset_for_vertical_focus(
        &self,
        prefer_last_line: bool,
        preferred_x: Option<Pixels>,
    ) -> usize {
        let lines = &self.lines;
        if lines.is_empty() {
            return if prefer_last_line {
                self.text.len()
            } else {
                0
            };
        }

        let ranges = hard_line_ranges(&self.text);
        let target_line_idx = if prefer_last_line { lines.len() - 1 } else { 0 };
        let target_layout = &lines[target_line_idx];
        let target_x = preferred_x.unwrap_or(px(0.0));
        let target_y = if prefer_last_line {
            wrapped_line_height(target_layout, self.line_height) - self.line_height / 2.0
        } else {
            self.line_height / 2.0
        };

        let offset_in_line = match target_layout
            .closest_index_for_position(point(target_x, target_y), self.line_height)
        {
            Ok(idx) | Err(idx) => idx,
        };
        floor_char_boundary(
            &self.text,
            ranges[target_line_idx].start + offset_in_line,
        )
    }
}

/// Color and line decoration settings for building text runs.
#[derive(Clone, Copy, Debug)]
pub struct TextRunStyles {
    pub text_color: Hsla,
    pub code_color: Hsla,
    pub link_color: Hsla,
    pub underline_thickness: Pixels,
}

/// Builds GPUI text runs from inline spans, rich inline metadata (links, footnotes, HTML CSS), and bare links.
pub fn build_text_runs(
    text: &str,
    spans: &[InlineSpan],
    base_font: Font,
    code_font: Font,
    styles: TextRunStyles,
) -> Vec<TextRun> {
    let link_ranges = crate::engine::markdown::find_all_links(text);

    if spans.is_empty() && link_ranges.is_empty() {
        return vec![TextRun {
            len: text.len(),
            font: base_font,
            color: styles.text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
    }

    let mut boundaries = Vec::with_capacity(2 + (spans.len() + link_ranges.len()) * 2);
    boundaries.push(0);
    boundaries.push(text.len());
    for span in spans {
        boundaries.push(span.range.start.min(text.len()));
        boundaries.push(span.range.end.min(text.len()));
    }
    for (range, _) in &link_ranges {
        boundaries.push(range.start.min(text.len()));
        boundaries.push(range.end.min(text.len()));
    }
    boundaries.sort_unstable();
    boundaries.dedup();

    let mut runs = Vec::new();
    let mut span_idx = 0usize;

    for boundary_pair in boundaries.windows(2) {
        let start = boundary_pair[0];
        let end = boundary_pair[1];
        if start >= end {
            continue;
        }

        while span_idx < spans.len() && spans[span_idx].range.end <= start {
            span_idx += 1;
        }
        let active_span = spans
            .get(span_idx)
            .filter(|span| span.range.start <= start && start < span.range.end);

        let inline_style = active_span.map(|s| s.style).unwrap_or_default();
        let html_style = active_span.and_then(|s| s.html_style);
        let has_metadata_link = active_span.is_some_and(|s| s.link.is_some());
        let has_footnote = active_span.is_some_and(|s| s.footnote.is_some());
        let is_in_link =
            has_metadata_link || link_ranges.iter().any(|(r, _)| r.start <= start && end <= r.end);

        let mut font = if inline_style.code {
            code_font.clone()
        } else {
            base_font.clone()
        };

        if inline_style.bold {
            font.weight = FontWeight::BOLD;
        }
        if inline_style.italic {
            font.style = FontStyle::Italic;
        }

        let mut run_color = if is_in_link || has_footnote {
            styles.link_color
        } else if inline_style.code {
            styles.code_color
        } else {
            styles.text_color
        };

        let mut background_color = None;
        if let Some(hs) = html_style {
            if let Some(crate::engine::html::HtmlCssColor::Rgba(c)) = hs.color {
                run_color = rgba(
                    ((c.red as u32) << 24)
                        | ((c.green as u32) << 16)
                        | ((c.blue as u32) << 8)
                        | ((c.alpha.clamp(0.0, 1.0) * 255.0).round() as u32),
                )
                .into();
            }
            if let Some(crate::engine::html::HtmlCssColor::Rgba(bg)) = hs.background_color {
                background_color = Some(
                    rgba(
                        ((bg.red as u32) << 24)
                            | ((bg.green as u32) << 16)
                            | ((bg.blue as u32) << 8)
                            | ((bg.alpha.clamp(0.0, 1.0) * 255.0).round() as u32),
                    )
                    .into(),
                );
            }
        }

        let underline = if is_in_link || inline_style.underline {
            Some(UnderlineStyle {
                color: Some(run_color),
                thickness: styles.underline_thickness,
                wavy: false,
            })
        } else {
            None
        };

        let strikethrough = inline_style.strikethrough.then_some(StrikethroughStyle {
            color: Some(run_color),
            thickness: styles.underline_thickness,
        });

        runs.push(TextRun {
            len: end - start,
            font,
            color: run_color,
            background_color,
            underline,
            strikethrough,
        });
    }

    if runs.is_empty() {
        vec![TextRun {
            len: text.len(),
            font: base_font,
            color: styles.text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }]
    } else {
        runs
    }
}

/// A native text layout element rendering continuous shaped text with non-shifting caret.
pub struct BlockTextElement {
    text: SharedString,
    runs: Vec<TextRun>,
    font_size: Pixels,
    line_height: Pixels,
    align: TextAlign,
    cursor_offset: Option<usize>,
    selection_range: Option<Range<usize>>,
    cursor_color: Hsla,
    selection_color: Hsla,
    cursor_width: Pixels,
    inline_code_spans: Vec<Range<usize>>,
    code_bg_color: Hsla,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    id: Option<ElementId>,
}

impl BlockTextElement {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        text: SharedString,
        runs: Vec<TextRun>,
        font_size: Pixels,
        line_height: Pixels,
        align: TextAlign,
        cursor_offset: Option<usize>,
        selection_range: Option<Range<usize>>,
        cursor_color: Hsla,
        selection_color: Hsla,
        cursor_width: Pixels,
        inline_code_spans: Vec<Range<usize>>,
        code_bg_color: Hsla,
        layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    ) -> Self {
        Self {
            text,
            runs,
            font_size,
            line_height,
            align,
            cursor_offset,
            selection_range,
            cursor_color,
            selection_color,
            cursor_width,
            inline_code_spans,
            code_bg_color,
            layout_receiver,
            id: None,
        }
    }

    #[allow(dead_code)]
    pub fn with_id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }
}

pub struct BlockTextPrepaint {
    lines: Rc<Vec<WrappedLine>>,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
    code_backgrounds: Vec<PaintQuad>,
    line_height: Pixels,
    hitbox: Hitbox,
}

impl IntoElement for BlockTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for BlockTextElement {
    type RequestLayoutState = Rc<RefCell<Option<Rc<Vec<WrappedLine>>>>>;
    type PrepaintState = BlockTextPrepaint;

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let display_text = self.text.clone();
        let runs = self.runs.clone();
        let font_size = self.font_size;
        let line_height = self.line_height;
        let runs_hash = hash_text_runs(&runs);

        let shared_lines: Rc<RefCell<Option<Rc<Vec<WrappedLine>>>>> = Rc::new(RefCell::new(None));
        let shared_lines_clone = shared_lines.clone();

        let mut layout_style = Style::default();
        layout_style.size.width = relative(1.).into();
        layout_style.min_size.width = px(0.0).into();
        layout_style.max_size.width = relative(1.).into();

        let layout_id = window.request_measured_layout(
            layout_style,
            move |known_dimensions, available_space, window, _cx| {
                let wrap_width = known_dimensions.width.or(match available_space.width {
                    AvailableSpace::Definite(x) => Some(x),
                    AvailableSpace::MinContent => None,
                    AvailableSpace::MaxContent => Some(window.viewport_size().width.max(px(1.0))),
                });

                if display_text.is_empty() {
                    let total_size = Size {
                        width: px(0.0),
                        height: line_height,
                    };
                    *shared_lines_clone.borrow_mut() = Some(Rc::new(Vec::new()));
                    return total_size;
                }

                let cache_key = ShapeCacheKey {
                    text: display_text.as_ref().to_owned(),
                    runs_hash,
                    font_size_bits: f32::from(font_size).to_bits(),
                    line_height_bits: f32::from(line_height).to_bits(),
                    wrap_width_bits: wrap_width.map(|w| f32::from(w).to_bits()),
                };

                if let Some((cached_lines, cached_size)) =
                    SHAPE_CACHE.with(|cache| cache.borrow_mut().get(&cache_key))
                {
                    *shared_lines_clone.borrow_mut() = Some(cached_lines);
                    return cached_size;
                }

                match window.text_system().shape_text(
                    display_text.clone(),
                    font_size,
                    &runs,
                    wrap_width,
                    None,
                ) {
                    Ok(lines) => {
                        let mut total_size: Size<Pixels> = Size::default();
                        for line in &lines {
                            let ls = line.size(line_height);
                            total_size.height += ls.height;
                            total_size.width = total_size.width.max(ls.width);
                        }
                        total_size.height = total_size.height.max(line_height);
                        let lines_rc = Rc::new(lines.into_vec());
                        SHAPE_CACHE.with(|cache| {
                            cache.borrow_mut().insert(cache_key, lines_rc.clone(), total_size);
                        });
                        *shared_lines_clone.borrow_mut() = Some(lines_rc);
                        total_size
                    }
                    Err(_) => Size {
                        width: px(0.0),
                        height: line_height,
                    },
                }
            },
        );

        (layout_id, shared_lines)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let lines = request_layout
            .borrow_mut()
            .take()
            .unwrap_or_else(|| Rc::new(Vec::new()));
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let line_height = self.line_height;
        let text = self.text.as_ref();
        let align = self.align;
        let cursor_width = self.cursor_width;
        let cursor_color = self.cursor_color;
        let selection_color = self.selection_color;

        let has_nonempty_selection = self
            .selection_range
            .as_ref()
            .is_some_and(|range| range.start < range.end);

        let selection_quads = if let Some(range) = &self.selection_range {
            if range.start < range.end && !lines.is_empty() {
                range_segment_bounds(&lines, bounds, line_height, text, range.clone(), align)
                    .into_iter()
                    .map(|b| fill(b, selection_color))
                    .collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        let cursor_quad = if !has_nonempty_selection {
            if let Some(cursor) = self.cursor_offset {
                if text.is_empty() || lines.is_empty() {
                    Some(fill(
                        Bounds::new(bounds.origin, size(cursor_width, line_height)),
                        cursor_color,
                    ))
                } else {
                    cursor_bounds_for_offset(
                        &lines,
                        bounds,
                        line_height,
                        text,
                        cursor,
                        align,
                        cursor_width,
                    )
                    .map(|b| fill(b, cursor_color))
                }
            } else {
                None
            }
        } else {
            None
        };

        // Inline code background quads with exact Velotype padding (pad_x: 3.0, pad_y: 1.0, radius: 4.0, no border)
        let mut code_backgrounds = Vec::new();
        if !self.inline_code_spans.is_empty() && !lines.is_empty() {
            let pad_x = px(3.0);
            let pad_y = px(1.0);
            let radius = px(4.0);
            for span_range in &self.inline_code_spans {
                if span_range.start >= span_range.end {
                    continue;
                }
                for segment in range_segment_bounds(
                    &lines,
                    bounds,
                    line_height,
                    text,
                    span_range.clone(),
                    align,
                ) {
                    let quad_bounds = Bounds::from_corners(
                        point(segment.left() - pad_x, segment.top() - pad_y),
                        point(segment.right() + pad_x, segment.bottom() + pad_y),
                    );
                    let mut q = fill(quad_bounds, self.code_bg_color);
                    q.corner_radii = Corners::all(radius);
                    code_backgrounds.push(q);
                }
            }
        }

        BlockTextPrepaint {
            lines,
            cursor: cursor_quad,
            selection: selection_quads,
            code_backgrounds,
            line_height,
            hitbox,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if prepaint.hitbox.is_hovered(window) {
            window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        }

        // 1. Paint inline code backgrounds behind text
        for code_bg in prepaint.code_backgrounds.drain(..) {
            window.paint_quad(code_bg);
        }

        // 2. Paint selection quads behind text
        for sel in prepaint.selection.drain(..) {
            window.paint_quad(sel);
        }

        // 3. Paint text lines
        let line_height = prepaint.line_height;
        let lines_rc = prepaint.lines.clone();
        let align = self.align;

        let mut y_offset = Pixels::default();
        for line in lines_rc.iter() {
            let origin_x = aligned_line_left(line, bounds, align);
            line.paint(
                point(origin_x, bounds.origin.y + y_offset),
                line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
            y_offset += wrapped_line_height(line, line_height);
        }

        // 4. Paint cursor quad on top of text (never moves any letter!)
        if let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }

        // 5. Store cached layout for mouse hit testing
        if let Some(receiver) = &self.layout_receiver {
            *receiver.borrow_mut() = Some(CachedBlockLayout {
                lines: lines_rc,
                bounds,
                line_height,
                text: self.text.clone(),
                align,
            });
        }
    }
}
