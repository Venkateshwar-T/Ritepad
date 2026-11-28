//! Virtualized editor workspace rendering across Split, Rendered, Source, JSON, Code, and PlainText.

use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::state::RitepadApp;
use crate::app::state::{centered_column_width, SplitPane};
use crate::engine::selection::CrossBlockSelection;
use crate::engine::state::{is_rendered_block_suppressed, visible_to_source_offset, BlockKind, BlockRecord, DocumentKind};
use crate::theme::{Palette, ThemeMode};
use crate::ui::chrome::{EditorMode, ViewMode};
use crate::ui::text_element::CachedBlockLayout;
use crate::ui::text_layout::calculate_visible_range;
use crate::ui::{
    render_block_with_context, render_code_line, render_json_line, render_plain_line,
    render_source_line_with_fence,
};


fn estimate_line_height(
    text_len: usize,
    col_w: f32,
    font_size: f32,
    line_mult: f32,
    chrome_v: f32,
) -> f32 {
    let line_h = (font_size * line_mult).round();
    let usable_w = (col_w - 60.0).max(160.0);
    let char_w = (font_size * 0.6).max(6.0);
    let chars_per_line = (usable_w / char_w).floor().max(1.0);
    let wrapped_lines = ((text_len as f32).max(1.0) / chars_per_line).ceil().max(1.0);
    wrapped_lines * line_h + chrome_v
}

fn is_continued_quote(prev: Option<&BlockRecord>, curr: &BlockRecord) -> bool {
    prev.is_some_and(|p| p.effective_quote_depth() > 0) && curr.effective_quote_depth() > 0
}

fn rendered_block_extra_height(blocks: &[std::sync::Arc<BlockRecord>], idx: usize) -> f32 {
    let block = &blocks[idx];
    let prev = idx.checked_sub(1).map(|pi| blocks[pi].as_ref());
    let margin = if idx == 0 || is_continued_quote(prev, block) {
        0.0
    } else {
        6.0
    };
    let chrome = match &block.kind {
        BlockKind::Heading { level: 1 | 2 } => 19.0,
        BlockKind::Heading { .. } => 8.0,
        BlockKind::Quote => {
            if block.title.is_empty() {
                4.0
            } else {
                8.0
            }
        }
        BlockKind::CodeBlock { .. } => 16.0,
        BlockKind::Separator => 21.0,
        BlockKind::Table(_) => 0.0,
        BlockKind::HtmlBlock => 10.0,
        BlockKind::Comment => 6.0,
        BlockKind::LinkReferenceDef { .. } => 6.0,
        _ => 8.0,
    };
    margin + chrome
}

fn estimate_rendered_block_height(
    block: &BlockRecord,
    prev_block: Option<&BlockRecord>,
    idx: usize,
    col_w: f32,
    is_active: bool,
) -> f32 {
    let top_margin = if idx == 0 || is_continued_quote(prev_block, block) {
        0.0
    } else {
        6.0
    };
    let quote_indent = (block.effective_quote_depth() as f32) * 16.0;
    let list_indent = (block.indent_depth as f32) * 18.0;
    let usable_w = (col_w - 32.0 - quote_indent - list_indent).max(160.0);
    let body_h = match &block.kind {
        BlockKind::Heading { level } => {
            let (fs, lh, extra) = match level {
                1 => (32.0, 40.0, 19.0),
                2 => (24.0, 32.0, 19.0),
                3 => (20.0, 28.0, 8.0),
                4 => (18.0, 26.0, 8.0),
                5 => (16.0, 24.0, 8.0),
                _ => (14.0, 22.0, 8.0),
            };
            let cpl = (usable_w / (fs * 0.52)).floor().max(1.0);
            let lines = ((block.title.visible_len() as f32).max(1.0) / cpl).ceil().max(1.0);
            lines * lh + extra
        }
        BlockKind::Separator => 21.0,
        BlockKind::Table(table) => {
            let rows = table.total_row_count() as f32;
            rows * 44.0 + if is_active { 78.0 } else { 18.0 }
        }
        BlockKind::CodeBlock { .. } => {
            let text = block.title.visible_text();
            let lines = text.split('\n').count().max(1) as f32;
            lines * 24.0 + 16.0
        }
        BlockKind::HtmlBlock => {
            let lines = block.html.as_ref().map_or(1, |doc| doc.nodes.len().max(1)) as f32;
            (lines * 26.0 + 10.0).max(28.0)
        }
        BlockKind::Comment | BlockKind::LinkReferenceDef { .. } => 24.0,
        BlockKind::Quote => {
            let pad = if block.title.is_empty() { 4.0 } else { 8.0 };
            let cpl = (usable_w / 8.8).floor().max(1.0);
            let lines = ((block.title.visible_len() as f32).max(1.0) / cpl).ceil().max(1.0);
            (lines * 27.2 + pad).max(if block.title.is_empty() { 20.0 } else { 28.0 })
        }
        _ => {
            let text = block.title.visible_text();
            if crate::engine::image::parse_standalone_image(text.trim()).is_some()
                || crate::engine::image::parse_html_container_image_line(text.trim()).is_some()
            {
                if is_active { 248.0 } else { 220.0 }
            } else {
                let cpl = (usable_w / 8.8).floor().max(1.0);
                let lines = ((block.title.visible_len() as f32).max(1.0) / cpl).ceil().max(1.0);
                (lines * 27.2 + 8.0).max(28.0)
            }
        }
    };
    top_margin + body_h
}

#[derive(Clone, Copy)]
struct ViewportMetrics {
    scroll_y: Pixels,
    viewport_h: Pixels,
    overscan: Pixels,
}

fn virtual_window_for_indices(
    visible_indices: &[usize],
    layouts: &[Rc<RefCell<Option<CachedBlockLayout>>>],
    heights_cache: &std::cell::RefCell<Vec<f32>>,
    total_blocks: usize,
    viewport: ViewportMetrics,
    mut extra_for_measured: impl FnMut(usize) -> f32,
    mut estimate_unmeasured: impl FnMut(usize) -> f32,
) -> (usize, usize, Pixels, Pixels) {
    if visible_indices.is_empty() {
        return (0, 0, px(0.0), px(0.0));
    }
    let mut cache = heights_cache.borrow_mut();
    if cache.len() != total_blocks {
        cache.resize(total_blocks, 0.0);
    }
    let mut vis_heights = Vec::with_capacity(visible_indices.len());
    for &idx in visible_indices {
        let measured = layouts
            .get(idx)
            .and_then(|cell| cell.borrow().as_ref().map(|l| f32::from(l.bounds.size.height)));
        let h = if let Some(mh) = measured {
            let total_h = (mh + extra_for_measured(idx)).max(4.0);
            cache[idx] = total_h;
            total_h
        } else if cache[idx] > 0.0 {
            cache[idx]
        } else {
            let est = estimate_unmeasured(idx).max(4.0);
            cache[idx] = est;
            est
        };
        vis_heights.push(px(h));
    }
    let (first_k, last_k, top_spacer, bottom_spacer) = calculate_visible_range(
        &vis_heights,
        viewport.scroll_y,
        viewport.viewport_h,
        viewport.overscan,
    );
    let min_keep_idx = visible_indices[first_k.saturating_sub(200)];
    let max_keep_idx = visible_indices[(last_k + 200).min(visible_indices.len() - 1)];
    for (idx, cell) in layouts.iter().enumerate() {
        if idx < min_keep_idx || idx > max_keep_idx {
            *cell.borrow_mut() = None;
        }
    }
    (first_k, last_k, top_spacer, bottom_spacer)
}
fn strip_quote_prefix_for_fence(line: &str) -> &str {
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches([' ', '\t']);
        if let Some(after_gt) = trimmed.strip_prefix('>') {
            rest = after_gt.strip_prefix(' ').unwrap_or(after_gt);
        } else {
            return trimmed;
        }
    }
}

fn compute_source_fence_mask(
    blocks: &[std::sync::Arc<BlockRecord>],
    is_source_mode: bool,
    last_idx: usize,
) -> Vec<bool> {
    if !is_source_mode || blocks.is_empty() {
        return Vec::new();
    }
    let end = last_idx.min(blocks.len() - 1);
    let mut mask = Vec::with_capacity(end + 1);
    let mut active_fence: Option<&'static str> = None;
    for block in &blocks[..=end] {
        let text = block.title.visible_text();
        let trimmed = strip_quote_prefix_for_fence(&text);
        if let Some(fence) = active_fence {
            if trimmed.starts_with(fence) {
                mask.push(false);
                active_fence = None;
            } else {
                mask.push(true);
            }
        } else {
            mask.push(false);
            if trimmed.starts_with("```") {
                active_fence = Some("```");
            } else if trimmed.starts_with("~~~") {
                active_fence = Some("~~~");
            }
        }
    }
    mask
}

impl RitepadApp {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_workspace_content(
        &self,
        window: &Window,
        p: &Palette,
        total_blocks: usize,
        active_block_idx: usize,
        cursor_offset: usize,
        current_sel: Option<CrossBlockSelection>,
        doc_cursor_visible: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let raw_scroll_y = (-self.scroll_handle.offset().y).max(px(0.0));
        let max_scroll_y = self.scroll_handle.max_offset().y;
        let viewport = ViewportMetrics {
            scroll_y: if max_scroll_y > px(0.0) {
                raw_scroll_y.min(max_scroll_y)
            } else {
                raw_scroll_y
            },
            viewport_h: {
                let raw_vh = self.scroll_handle.bounds().size.height;
                if raw_vh > px(0.0) {
                    raw_vh
                } else {
                    window.viewport_size().height.max(px(600.0))
                }
            },
            overscan: px(400.0),
        };

                                if self.mode == EditorMode::Split && self.doc.kind == DocumentKind::Markdown {
                                    let split_pane_w = (f32::from(window.viewport_size().width.max(px(1.0))) * 0.5 - 40.0).max(200.0);
                                    let all_indices: Vec<usize> = (0..total_blocks).collect();
                                    let (s_first, s_last, s_top, s_bottom) = virtual_window_for_indices(
                                        &all_indices,
                                        &self.block_layouts,
                                        &self.cached_block_heights,
                                        total_blocks,
                                        viewport,
                                        |_| 4.0,
                                        |idx| {
                                            let b = &self.doc.blocks[idx];
                                            let len = if self.doc.is_source_mode {
                                                b.title.visible_len()
                                            } else {
                                                b.to_markdown().len()
                                            };
                                            estimate_line_height(len, split_pane_w, self.source_font_size, 1.625, 4.0)
                                        },
                                    );

                                    let mut rendered_indices = Vec::with_capacity(total_blocks);
                                    for idx in 0..total_blocks {
                                        if is_rendered_block_suppressed(&self.doc.blocks, idx) {
                                            if let Some(cell) = self.split_rendered_layouts.get(idx) {
                                                *cell.borrow_mut() = None;
                                            }
                                        } else {
                                            rendered_indices.push(idx);
                                        }
                                    }
                                    let (r_first_k, r_last_k, r_top, r_bottom) = virtual_window_for_indices(
                                        &rendered_indices,
                                        &self.split_rendered_layouts,
                                        &self.split_rendered_heights,
                                        total_blocks,
                                        viewport,
                                        |idx| rendered_block_extra_height(&self.doc.blocks, idx),
                                        |idx| {
                                            let prev_block = idx.checked_sub(1).map(|pi| self.doc.blocks[pi].as_ref());
                                            estimate_rendered_block_height(
                                                &self.doc.blocks[idx],
                                                prev_block,
                                                idx,
                                                split_pane_w,
                                                idx == active_block_idx,
                                            )
                                        },
                                    );
                                    let link_refs = self.doc.link_reference_definitions();
                                    let doc_dir = self.current_file.as_deref().and_then(|path| path.parent());

                                    let mut left_children: Vec<AnyElement> = Vec::new();
                                    if s_top > px(0.0) {
                                        left_children.push(div().h(s_top).flex_shrink_0().into_any_element());
                                    }
                                    if !all_indices.is_empty() {
                                        let fence_mask = compute_source_fence_mask(
                                            &self.doc.blocks,
                                            self.doc.is_source_mode,
                                            s_last,
                                        );
                                        for &idx in &all_indices[s_first..=s_last] {
                                            let block = &self.doc.blocks[idx];
                                            let is_active = idx == active_block_idx;
                                            let line = if self.doc.is_source_mode { block.title.visible_text() } else { block.to_markdown() };
                                            let receiver = self.block_layouts.get(idx).cloned();
                                            let src_cursor = if is_active {
                                                if matches!(block.kind, BlockKind::Table(_)) {
                                                    if let Some((r, c)) = self.doc.active_table_cell {
                                                        Some(self.doc.table_cell_source_offset(idx, r, c, cursor_offset))
                                                    } else {
                                                        Some(0)
                                                    }
                                                } else {
                                                    Some(visible_to_source_offset(block, cursor_offset))
                                                }
                                            } else {
                                                None
                                            };
                                            let sel_range = if self.split_active_pane == SplitPane::LeftSource {
                                                current_sel.and_then(|s| {
                                                    if matches!(block.kind, BlockKind::Separator | BlockKind::Table(_)) {
                                                        s.covers_block(idx).then_some(0..line.len())
                                                    } else {
                                                        s.selected_range_for_block(idx, block.title.visible_len())
                                                            .and_then(|r| {
                                                                let start = visible_to_source_offset(block, r.start);
                                                                let end = visible_to_source_offset(block, r.end);
                                                                (start < end).then_some(start..end)
                                                            })
                                                    }
                                                })
                                            } else {
                                                None
                                            };
                                            let inside_fence = fence_mask.get(idx).copied().unwrap_or(false);

                                            left_children.push(
                                                div()
                                                    .id(ElementId::NamedInteger("split-src".into(), idx as u64))
                                                    .pb(px(2.0))
                                                    .cursor_text()
                                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                        cx.stop_propagation();
                                                        this.handle_block_mouse_down(idx, event, Some(SplitPane::LeftSource), cx);
                                                    }))
                                                    .child(render_source_line_with_fence(
                                                        idx + 1,
                                                        &line,
                                                        inside_fence,
                                                        p,
                                                        is_active,
                                                        src_cursor,
                                                        doc_cursor_visible,
                                                        sel_range,
                                                        receiver,
                                                        self.source_font_size,
                                                        self.theme == ThemeMode::Dark,
                                                    ))
                                                    .into_any_element(),
                                            );
                                        }
                                    }
                                    if s_bottom > px(0.0) {
                                        left_children.push(div().h(s_bottom).flex_shrink_0().into_any_element());
                                    }

                                    let mut right_children: Vec<AnyElement> = Vec::new();
                                    if r_top > px(0.0) {
                                        right_children.push(div().h(r_top).flex_shrink_0().into_any_element());
                                    }
                                    if !rendered_indices.is_empty() {
                                        for &idx in &rendered_indices[r_first_k..=r_last_k] {
                                            let block = &self.doc.blocks[idx];
                                            let is_active = idx == active_block_idx;
                                            let block_len = block.title.visible_len();
                                            let sel_range = if self.split_active_pane == SplitPane::RightRendered {
                                                current_sel.and_then(|s| s.selected_range_for_block(idx, block_len))
                                            } else {
                                                None
                                            };
                                            let receiver = self.split_rendered_layouts.get(idx).cloned();

                                            let top_margin = if idx == 0
                                                || is_continued_quote(Some(self.doc.blocks[idx - 1].as_ref()), block)
                                            {
                                                px(0.0)
                                            } else {
                                                px(6.0)
                                            };

                                            let task_checkbox = if let BlockKind::TaskListItem { checked } = &block.kind {
                                                let is_checked = *checked;
                                                Some(
                                                    div()
                                                        .min_w(px(14.0))
                                                        .h(px(27.2))
                                                        .flex()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .id(ElementId::NamedInteger("split-task-cb".into(), idx as u64))
                                                                .size(px(14.0))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .rounded(px(4.0))
                                                                .border_1()
                                                                .border_color(if is_checked { p.caret } else { p.text_muted })
                                                                .bg(if is_checked { p.caret.opacity(0.15) } else { p.caret.opacity(0.0) })
                                                                .cursor_pointer()
                                                                .text_size(px(10.0))
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_color(p.caret)
                                                                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.save_history_snapshot();
                                                                    this.doc.toggle_task(idx);
                                                                    cx.notify();
                                                                }))
                                                                .child(if is_checked { "✓" } else { "" }),
                                                        )
                                                        .into_any_element(),
                                                )
                                            } else {
                                                None
                                            };

                                            right_children.push(
                                                div()
                                                    .id(ElementId::NamedInteger("split-render".into(), idx as u64))
                                                    .cursor_text()
                                                    .mt(top_margin)
                                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                        cx.stop_propagation();
                                                        this.split_active_pane = SplitPane::RightRendered;
                                                        if let Some(b) = this.doc.blocks.get(idx) && matches!(b.kind, BlockKind::Table(_)) {
                                                            this.search_state.has_focus = false;
                                                            this.ime_marked_range = None;
                                                            cx.notify();
                                                            return;
                                                        }
                                                        this.handle_block_mouse_down(idx, event, Some(SplitPane::RightRendered), cx);
                                                    }))
                                                    .child({
                                                        if let BlockKind::Table(table) = &block.kind {
                                                            self.render_interactive_table(idx, block.id, table, p, is_active, cx)
                                                        } else {
                                                            render_block_with_context(
                                                                block,
                                                                idx,
                                                                p,
                                                                is_active,
                                                                Some(cursor_offset),
                                                                doc_cursor_visible,
                                                                sel_range,
                                                                receiver,
                                                                task_checkbox,
                                                                doc_dir,
                                                                &link_refs,
                                                            )
                                                        }
                                                    })
                                                    .into_any_element(),
                                            );
                                        }
                                    }
                                    if r_bottom > px(0.0) {
                                        right_children.push(div().h(r_bottom).flex_shrink_0().into_any_element());
                                    }

                                    div()
                                        .flex()
                                        .flex_row()
                                        .w_full()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .overflow_x_hidden()
                                                .border_r_1()
                                                .border_color(p.border)
                                                .pr_4()
                                                .cursor_text()
                                                .child(div().flex().flex_col().children(left_children)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .overflow_x_hidden()
                                                .pl_4()
                                                .cursor_text()
                                                .child(div().flex().flex_col().children(right_children)),
                                        )
                                        .into_any_element()
                                } else {
                                    let viewport_width = f32::from(window.viewport_size().width.max(px(1.0)));
                                    let col_w = if self.view_mode == ViewMode::Compact {
                                        centered_column_width(viewport_width)
                                    } else {
                                        (viewport_width - 48.0).max(320.0)
                                    };
                                    let container = div().w(px(col_w)).mx_auto().cursor_text();

                                    let content = match self.doc.kind {
                                        DocumentKind::Json => {
                                            let is_dark = self.theme == ThemeMode::Dark;
                                            let mut visible_indices = Vec::with_capacity(total_blocks);
                                            for idx in 0..total_blocks {
                                                if self.doc.json_fold.is_line_hidden(idx) {
                                                    if let Some(cell) = self.block_layouts.get(idx) {
                                                        *cell.borrow_mut() = None;
                                                    }
                                                } else {
                                                    visible_indices.push(idx);
                                                }
                                            }
                                            let (first_k, last_k, top_spacer, bottom_spacer) = virtual_window_for_indices(
                                                &visible_indices,
                                                &self.block_layouts,
                                                &self.cached_block_heights,
                                                total_blocks,
                                                viewport,
                                                |_| 4.0,
                                                |idx| {
                                                    let len = self.doc.blocks[idx].title.visible_len();
                                                    estimate_line_height(len, col_w, self.source_font_size, 1.625, 4.0)
                                                },
                                            );

                                            self.with_json_cache(|json_lines, start_depths| {
                                                let matched_bracket_pair = crate::engine::json::find_matching_bracket(
                                                    json_lines,
                                                    active_block_idx,
                                                    cursor_offset,
                                                );
                                                let mut rows: Vec<AnyElement> = Vec::new();
                                                if top_spacer > px(0.0) {
                                                    rows.push(div().h(top_spacer).flex_shrink_0().into_any_element());
                                                }
                                                if !visible_indices.is_empty() {
                                                    for &idx in &visible_indices[first_k..=last_k] {
                                                        let raw_line = &json_lines[idx];
                                                        let start_depth = start_depths.get(idx).copied().unwrap_or(0);
                                                        let is_foldable = self.doc.json_fold.get_fold_end(idx).is_some();
                                                        let is_folded = self.doc.json_fold.is_folded(idx);
                                                        let display_text = if is_folded {
                                                            self.doc.json_fold.collapsed_preview_text(idx, raw_line)
                                                        } else {
                                                            raw_line.clone()
                                                        };

                                                        let is_active = idx == active_block_idx;
                                                        let line_len = display_text.len();
                                                        let sel_range = current_sel.and_then(|s| s.selected_range_for_block(idx, line_len));
                                                        let receiver = self.block_layouts.get(idx).cloned();

                                                        let has_error = self.doc.json_diagnostic.as_ref().is_some_and(|d| d.line == idx);
                                                        let mut matched_cols = Vec::new();
                                                        if let Some(((l1, c1), (l2, c2))) = matched_bracket_pair {
                                                            if l1 == idx {
                                                                matched_cols.push(c1);
                                                            }
                                                            if l2 == idx {
                                                                matched_cols.push(c2);
                                                            }
                                                        }

                                                        let fold_chevron = if is_foldable {
                                                            let icon = if is_folded { "▶" } else { "▼" };
                                                            Some(
                                                                div()
                                                                    .id(ElementId::NamedInteger("json-fold".into(), idx as u64))
                                                                    .w(px(14.0))
                                                                    .h(px((self.source_font_size * 1.625).round()))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(10.0))
                                                                    .text_color(p.text_muted)
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.text_color(p.text_main))
                                                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                                                        cx.stop_propagation();
                                                                        this.doc.json_fold.toggle_fold(idx);
                                                                        cx.notify();
                                                                    }))
                                                                    .child(icon)
                                                                    .into_any_element(),
                                                            )
                                                        } else {
                                                            None
                                                        };

                                                        rows.push(
                                                            div()
                                                                .id(ElementId::NamedInteger("json-row".into(), idx as u64))
                                                                .pb(px(2.0))
                                                                .cursor_text()
                                                                .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.handle_block_mouse_down(idx, event, None, cx);
                                                                }))
                                                                .child(render_json_line(
                                                                    idx + 1,
                                                                    &display_text,
                                                                    fold_chevron,
                                                                    p,
                                                                    is_active,
                                                                    Some(cursor_offset),
                                                                    doc_cursor_visible,
                                                                    sel_range,
                                                                    receiver,
                                                                    self.source_font_size,
                                                                    start_depth,
                                                                    is_dark,
                                                                    has_error,
                                                                    &matched_cols,
                                                                ))
                                                                .into_any_element(),
                                                        );
                                                    }
                                                }
                                                if bottom_spacer > px(0.0) {
                                                    rows.push(div().h(bottom_spacer).flex_shrink_0().into_any_element());
                                                }
                                                div().flex().flex_col().children(rows).into_any_element()
                                            })
                                        }
                                        DocumentKind::PlainText => {
                                            let all_indices: Vec<usize> = (0..total_blocks).collect();
                                            let (first, last, top_spacer, bottom_spacer) = virtual_window_for_indices(
                                                &all_indices,
                                                &self.block_layouts,
                                                &self.cached_block_heights,
                                                total_blocks,
                                                viewport,
                                                |_| 3.0,
                                                |idx| {
                                                    let len = self.doc.blocks[idx].title.visible_len();
                                                    estimate_line_height(len, col_w, self.source_font_size, 1.5, 3.0)
                                                },
                                            );
                                            let mut rows: Vec<AnyElement> = Vec::new();
                                            if top_spacer > px(0.0) {
                                                rows.push(div().h(top_spacer).flex_shrink_0().into_any_element());
                                            }
                                            if !all_indices.is_empty() {
                                                for &idx in &all_indices[first..=last] {
                                                    let block = &self.doc.blocks[idx];
                                                    let is_active = idx == active_block_idx;
                                                    let line = block.title.visible_text();
                                                    let line_len = line.len();
                                                    let sel_range = current_sel.and_then(|s| s.selected_range_for_block(idx, line_len));
                                                    let receiver = self.block_layouts.get(idx).cloned();

                                                    rows.push(
                                                        div()
                                                            .id(ElementId::NamedInteger("plain-row".into(), idx as u64))
                                                            .pb(px(2.0))
                                                            .cursor_text()
                                                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                                cx.stop_propagation();
                                                                this.handle_block_mouse_down(idx, event, None, cx);
                                                            }))
                                                            .child(render_plain_line(
                                                                &line,
                                                                p,
                                                                is_active,
                                                                Some(cursor_offset),
                                                                doc_cursor_visible,
                                                                sel_range,
                                                                receiver,
                                                                self.source_font_size,
                                                            ))
                                                            .into_any_element(),
                                                    );
                                                }
                                            }
                                            if bottom_spacer > px(0.0) {
                                                rows.push(div().h(bottom_spacer).flex_shrink_0().into_any_element());
                                            }
                                            div().flex().flex_col().children(rows).into_any_element()
                                        }
                                        DocumentKind::Code(lang) => {
                                            let all_indices: Vec<usize> = (0..total_blocks).collect();
                                            let (first, last, top_spacer, bottom_spacer) = virtual_window_for_indices(
                                                &all_indices,
                                                &self.block_layouts,
                                                &self.cached_block_heights,
                                                total_blocks,
                                                viewport,
                                                |_| 3.0,
                                                |idx| {
                                                    let len = self.doc.blocks[idx].title.visible_len();
                                                    estimate_line_height(len, col_w, self.source_font_size, 1.5, 3.0)
                                                },
                                            );
                                            let mut rows: Vec<AnyElement> = Vec::new();
                                            if top_spacer > px(0.0) {
                                                rows.push(div().h(top_spacer).flex_shrink_0().into_any_element());
                                            }
                                            if !all_indices.is_empty() {
                                                for &idx in &all_indices[first..=last] {
                                                    let block = &self.doc.blocks[idx];
                                                    let is_active = idx == active_block_idx;
                                                    let line = block.title.visible_text();
                                                    let line_len = line.len();
                                                    let sel_range = current_sel.and_then(|s| s.selected_range_for_block(idx, line_len));
                                                    let receiver = self.block_layouts.get(idx).cloned();

                                                    rows.push(
                                                        div()
                                                            .id(ElementId::NamedInteger("code-row".into(), idx as u64))
                                                            .pb(px(2.0))
                                                            .cursor_text()
                                                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                                cx.stop_propagation();
                                                                this.handle_block_mouse_down(idx, event, None, cx);
                                                            }))
                                                            .child(render_code_line(
                                                                idx + 1,
                                                                &line,
                                                                lang,
                                                                p,
                                                                is_active,
                                                                Some(cursor_offset),
                                                                doc_cursor_visible,
                                                                sel_range,
                                                                receiver,
                                                                self.source_font_size,
                                                            ))
                                                            .into_any_element(),
                                                    );
                                                }
                                            }
                                            if bottom_spacer > px(0.0) {
                                                rows.push(div().h(bottom_spacer).flex_shrink_0().into_any_element());
                                            }
                                            div().flex().flex_col().children(rows).into_any_element()
                                        }
                                        DocumentKind::Markdown => match self.mode {
                                            EditorMode::Rendered => {
                                                let mut visible_indices = Vec::with_capacity(total_blocks);
                                                for idx in 0..total_blocks {
                                                    if is_rendered_block_suppressed(&self.doc.blocks, idx) {
                                                        if let Some(cell) = self.block_layouts.get(idx) {
                                                            *cell.borrow_mut() = None;
                                                        }
                                                    } else {
                                                        visible_indices.push(idx);
                                                    }
                                                }
                                                let (first_k, last_k, top_spacer, bottom_spacer) = virtual_window_for_indices(
                                                    &visible_indices,
                                                    &self.block_layouts,
                                                    &self.cached_block_heights,
                                                    total_blocks,
                                                    viewport,
                                                    |idx| rendered_block_extra_height(&self.doc.blocks, idx),
                                                    |idx| {
                                                        let prev_block = idx.checked_sub(1).map(|pi| self.doc.blocks[pi].as_ref());
                                                        estimate_rendered_block_height(
                                                            &self.doc.blocks[idx],
                                                            prev_block,
                                                            idx,
                                                            col_w,
                                                            idx == active_block_idx,
                                                        )
                                                    },
                                                );
                                                let link_refs = self.doc.link_reference_definitions();
                                                let doc_dir = self.current_file.as_deref().and_then(|path| path.parent());
                                                let mut rows: Vec<AnyElement> = Vec::new();
                                                if top_spacer > px(0.0) {
                                                    rows.push(div().h(top_spacer).flex_shrink_0().into_any_element());
                                                }
                                                if !visible_indices.is_empty() {
                                                    for &idx in &visible_indices[first_k..=last_k] {
                                                        let block = &self.doc.blocks[idx];
                                                        let is_active = idx == active_block_idx;
                                                        let block_len = block.title.visible_len();
                                                        let sel_range = current_sel.and_then(|s| s.selected_range_for_block(idx, block_len));
                                                        let receiver = self.block_layouts.get(idx).cloned();

                                                        let top_margin = if idx == 0
                                                            || is_continued_quote(Some(self.doc.blocks[idx - 1].as_ref()), block)
                                                        {
                                                            px(0.0)
                                                        } else {
                                                            px(6.0)
                                                        };

                                                        let task_checkbox = if let BlockKind::TaskListItem { checked } = &block.kind {
                                                            let is_checked = *checked;
                                                            Some(
                                                                div()
                                                                    .min_w(px(14.0))
                                                                    .h(px(27.2))
                                                                    .flex()
                                                                    .items_center()
                                                                    .child(
                                                                        div()
                                                                            .id(ElementId::NamedInteger("task-cb".into(), idx as u64))
                                                                            .size(px(14.0))
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .rounded(px(4.0))
                                                                            .border_1()
                                                                            .border_color(if is_checked { p.caret } else { p.text_muted })
                                                                            .bg(if is_checked { p.caret.opacity(0.15) } else { p.caret.opacity(0.0) })
                                                                            .cursor_pointer()
                                                                            .text_size(px(10.0))
                                                                            .font_weight(FontWeight::BOLD)
                                                                            .text_color(p.caret)
                                                                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.save_history_snapshot();
                                                                                this.doc.toggle_task(idx);
                                                                                cx.notify();
                                                                            }))
                                                                            .child(if is_checked { "✓" } else { "" }),
                                                                    )
                                                                    .into_any_element(),
                                                            )
                                                        } else {
                                                            None
                                                        };

                                                        rows.push(
                                                            div()
                                                                .id(ElementId::NamedInteger("block-row".into(), idx as u64))
                                                                .cursor_text()
                                                                .mt(top_margin)
                                                                .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                                    cx.stop_propagation();
                                                                    if let Some(b) = this.doc.blocks.get(idx) && matches!(b.kind, BlockKind::Table(_)) {
                                                                        this.search_state.has_focus = false;
                                                                        this.ime_marked_range = None;
                                                                        return;
                                                                    }
                                                                    this.handle_block_mouse_down(idx, event, None, cx);
                                                                }))
                                                                .child({
                                                                    if let BlockKind::Table(table) = &block.kind {
                                                                        self.render_interactive_table(idx, block.id, table, p, is_active, cx)
                                                                    } else {
                                                                        render_block_with_context(
                                                                            block,
                                                                            idx,
                                                                            p,
                                                                            is_active,
                                                                            Some(cursor_offset),
                                                                            doc_cursor_visible,
                                                                            sel_range,
                                                                            receiver,
                                                                            task_checkbox,
                                                                            doc_dir,
                                                                            &link_refs,
                                                                        )
                                                                    }
                                                                })
                                                                .into_any_element(),
                                                        );
                                                    }
                                                }
                                                if bottom_spacer > px(0.0) {
                                                    rows.push(div().h(bottom_spacer).flex_shrink_0().into_any_element());
                                                }
                                                div().flex().flex_col().children(rows).into_any_element()
                                            }
                                            EditorMode::Source => {
                                                let all_indices: Vec<usize> = (0..total_blocks).collect();
                                                let (first, last, top_spacer, bottom_spacer) = virtual_window_for_indices(
                                                    &all_indices,
                                                    &self.block_layouts,
                                                    &self.cached_block_heights,
                                                    total_blocks,
                                                    viewport,
                                                    |_| 4.0,
                                                    |idx| {
                                                        let b = &self.doc.blocks[idx];
                                                        let len = if self.doc.is_source_mode {
                                                            b.title.visible_len()
                                                        } else {
                                                            b.to_markdown().len()
                                                        };
                                                        estimate_line_height(len, col_w, self.source_font_size, 1.625, 4.0)
                                                    },
                                                );
                                                let mut rows: Vec<AnyElement> = Vec::new();
                                                if top_spacer > px(0.0) {
                                                    rows.push(div().h(top_spacer).flex_shrink_0().into_any_element());
                                                }
                                                if !all_indices.is_empty() {
                                                    let fence_mask = compute_source_fence_mask(
                                                        &self.doc.blocks,
                                                        self.doc.is_source_mode,
                                                        last,
                                                    );
                                                    for &idx in &all_indices[first..=last] {
                                                        let block = &self.doc.blocks[idx];
                                                        let is_active = idx == active_block_idx;
                                                        let line = if self.doc.is_source_mode { block.title.visible_text() } else { block.to_markdown() };
                                                        let line_len = line.len();
                                                        let sel_range = current_sel.and_then(|s| s.selected_range_for_block(idx, line_len));
                                                        let receiver = self.block_layouts.get(idx).cloned();
                                                        let inside_fence = fence_mask.get(idx).copied().unwrap_or(false);

                                                        rows.push(
                                                            div()
                                                                .id(ElementId::NamedInteger("src-row".into(), idx as u64))
                                                                .pb(px(2.0))
                                                                .cursor_text()
                                                                .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.handle_block_mouse_down(idx, event, None, cx);
                                                                }))
                                                                .child(render_source_line_with_fence(
                                                                    idx + 1,
                                                                    &line,
                                                                    inside_fence,
                                                                    p,
                                                                    is_active,
                                                                    Some(cursor_offset),
                                                                    doc_cursor_visible,
                                                                    sel_range,
                                                                    receiver,
                                                                    self.source_font_size,
                                                                    self.theme == ThemeMode::Dark,
                                                                ))
                                                                .into_any_element(),
                                                        );
                                                    }
                                                }
                                                if bottom_spacer > px(0.0) {
                                                    rows.push(div().h(bottom_spacer).flex_shrink_0().into_any_element());
                                                }
                                                div().flex().flex_col().children(rows).into_any_element()
                                            }
                                            EditorMode::Split => unreachable!(),
                                        }
                                        .into_any_element(),
                                    };
                                    container.child(content).into_any_element()
                                }
    }
}
