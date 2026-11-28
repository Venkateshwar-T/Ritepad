//! Interactive GFM table renderer.

use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::state::RitepadApp;
use crate::app::state::{SplitPane, ALIGN_CENTER_SVG, ALIGN_LEFT_SVG, ALIGN_RIGHT_SVG, MINUS_ICON_SVG, PLUS_ICON_SVG, TRASH_ICON_SVG};
use crate::engine::state::BlockId;
use crate::ui::chrome::EditorMode;
use crate::ui::components::table_view::table_align_to_gpui;
use crate::ui::text_element::BlockTextElement;

impl RitepadApp {
    /// Renders an interactive GFM table with click-to-focus cells, alignments, exact caret positioning, and bounded horizontal scrolling.
    pub(crate) fn render_interactive_table(
        &self,
        idx: usize,
        block_id: BlockId,
        table: &crate::engine::table::TableData,
        p: &crate::theme::ThemePalette,
        is_active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_cell = if is_active { self.doc.active_table_cell } else { None };
        let is_table_focused = is_active
            && active_cell.is_some()
            && (self.mode != EditorMode::Split || self.split_active_pane == SplitPane::RightRendered);
        let col_count = table.column_count();
        let cur_row = active_cell.map(|(r, _)| r).unwrap_or(0);
        let cur_col = active_cell.map(|(_, c)| c).unwrap_or(0);
        let cur_align = table.alignments.get(cur_col).copied().unwrap_or_default();

        let table_toolbar = if is_table_focused {
            Some(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .mb(px(6.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .bg(p.bg_surface)
                    .border_1()
                    .border_color(p.border)
                    .text_size(px(11.0))
                    .text_color(p.text_main)
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-add-row-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(p.bg_sheet)
                            .border_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.add_table_row(idx);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(PLUS_ICON_SVG.as_bytes()).size(px(11.0)).text_color(p.text_muted))
                            .child("Row")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-del-row-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(p.bg_sheet)
                            .border_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.delete_table_row(idx, cur_row);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(MINUS_ICON_SVG.as_bytes()).size(px(11.0)).text_color(p.text_muted))
                            .child("Row")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-add-col-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(p.bg_sheet)
                            .border_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.add_table_column(idx);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(PLUS_ICON_SVG.as_bytes()).size(px(11.0)).text_color(p.text_muted))
                            .child("Col")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-del-col-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(p.bg_sheet)
                            .border_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.delete_table_column(idx, cur_col);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(MINUS_ICON_SVG.as_bytes()).size(px(11.0)).text_color(p.text_muted))
                            .child("Col")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-align-left-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(if cur_align == crate::engine::table::TableAlign::Left { p.caret.opacity(0.14) } else { p.bg_sheet })
                            .border_1()
                            .border_color(if cur_align == crate::engine::table::TableAlign::Left { p.caret.opacity(0.35) } else { p.border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.set_table_column_alignment(idx, cur_col, crate::engine::table::TableAlign::Left);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(ALIGN_LEFT_SVG.as_bytes()).size(px(12.0)).text_color(if cur_align == crate::engine::table::TableAlign::Left { p.caret } else { p.text_muted }))
                            .child("Left")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-align-center-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(if cur_align == crate::engine::table::TableAlign::Center { p.caret.opacity(0.14) } else { p.bg_sheet })
                            .border_1()
                            .border_color(if cur_align == crate::engine::table::TableAlign::Center { p.caret.opacity(0.35) } else { p.border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.set_table_column_alignment(idx, cur_col, crate::engine::table::TableAlign::Center);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(ALIGN_CENTER_SVG.as_bytes()).size(px(12.0)).text_color(if cur_align == crate::engine::table::TableAlign::Center { p.caret } else { p.text_muted }))
                            .child("Center")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-align-right-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(if cur_align == crate::engine::table::TableAlign::Right { p.caret.opacity(0.14) } else { p.bg_sheet })
                            .border_1()
                            .border_color(if cur_align == crate::engine::table::TableAlign::Right { p.caret.opacity(0.35) } else { p.border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.set_table_column_alignment(idx, cur_col, crate::engine::table::TableAlign::Right);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(ALIGN_RIGHT_SVG.as_bytes()).size(px(12.0)).text_color(if cur_align == crate::engine::table::TableAlign::Right { p.caret } else { p.text_muted }))
                            .child("Right")
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("tbl-btn-del-table-{}", block_id.0).into()))
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(p.bg_sheet)
                            .border_1()
                            .border_color(p.border)
                            .text_color(p.text_muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.5))
                            .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_history_snapshot();
                                this.doc.delete_table(idx);
                                this.invalidate_table_layouts();
                                cx.notify();
                            }))
                            .child(svg().data(TRASH_ICON_SVG.as_bytes()).size(px(12.0)).text_color(p.text_muted))
                            .child("Delete Table")
                    )
            )
        } else {
            None
        };

        let link_refs = self.doc.link_reference_definitions();
        let header_font = crate::theme::ui_font(FontWeight::MEDIUM);
        let body_font = crate::theme::ui_font(FontWeight::NORMAL);

        let mut header_cells = Vec::new();
        for col in 0..col_count {
            let text = table.headers.get(col).cloned().unwrap_or_default();
            let align = table.alignments.get(col).copied().unwrap_or_default();
            header_cells.push(self.render_table_cell(
                TableCellRenderArgs {
                    block_id,
                    block_idx: idx,
                    row: 0,
                    col,
                    col_count,
                    raw_text: &text,
                    align,
                    base_font: header_font.clone(),
                    is_focused: active_cell == Some((0, col)),
                    link_refs: &link_refs,
                },
                p,
                cx,
            ));
        }

        // Add column button on right edge of header (only visible when table is focused)
        if is_table_focused {
            let add_col_btn = div()
                .id(ElementId::Name(format!("add-col-btn-{}", block_id.0).into()))
                .w(px(28.0))
                .min_h(px(42.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border_l_1()
                .border_color(p.border)
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(p.text_muted)
                .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.save_history_snapshot();
                    this.doc.add_table_column(idx);
                    this.invalidate_table_layouts();
                    cx.notify();
                }))
                .child("+");
            header_cells.push(add_col_btn.into_any_element());
        }

        let header_row = div()
            .flex()
            .bg(p.bg_surface.opacity(0.85))
            .border_b_1()
            .border_color(p.border)
            .children(header_cells);

        let mut body_rows = Vec::new();
        let total_data_rows = table.rows.len();

        for (row_idx, row) in table.rows.iter().enumerate() {
            let is_last_row = row_idx + 1 == total_data_rows;
            let mut row_cells = Vec::new();
            let r = row_idx + 1;

            for col in 0..col_count {
                let text = row.get(col).cloned().unwrap_or_default();
                let align = table.alignments.get(col).copied().unwrap_or_default();
                row_cells.push(self.render_table_cell(
                    TableCellRenderArgs {
                        block_id,
                        block_idx: idx,
                        row: r,
                        col,
                        col_count,
                        raw_text: &text,
                        align,
                        base_font: body_font.clone(),
                        is_focused: active_cell == Some((r, col)),
                        link_refs: &link_refs,
                    },
                    p,
                    cx,
                ));
            }

            // Only add col spacer if table is focused (balances header add_col_btn)
            if is_table_focused {
                let col_spacer = div()
                    .w(px(28.0))
                    .min_h(px(42.0))
                    .border_l_1()
                    .border_color(p.border);
                row_cells.push(col_spacer.into_any_element());
            }

            let mut row_container = div().flex();
            if !is_last_row {
                row_container = row_container.border_b_1().border_color(p.border);
            }
            body_rows.push(row_container.children(row_cells).into_any_element());
        }

        // Add row button at bottom of table (only visible when table is focused)
        let add_row_btn = if is_table_focused {
            Some(
                div()
                    .id(ElementId::Name(format!("add-row-btn-{}", block_id.0).into()))
                    .w_full()
                    .h(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .border_t_1()
                    .border_color(p.border)
                    .bg(p.bg_surface.opacity(0.4))
                    .hover(|s| s.bg(p.caret.opacity(0.12)).text_color(p.caret))
                    .text_size(px(13.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.save_history_snapshot();
                        this.doc.add_table_row(idx);
                        this.invalidate_table_layouts();
                        cx.notify();
                    }))
                    .child("+")
            )
        } else {
            None
        };

        let bottom_hit_zone = div()
            .id(ElementId::Name(format!("table-bottom-hit-{}", block_id.0).into()))
            .w_full()
            .h(px(16.0))
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.doc.active_table_cell = None;
                if idx + 1 < this.doc.blocks.len() {
                    this.doc.set_cursor(idx + 1, 0);
                } else {
                    this.doc.ensure_trailing_paragraph_after_structural();
                    let next_idx = this.doc.blocks.len().saturating_sub(1);
                    this.doc.set_cursor(next_idx, 0);
                }
                this.cursor_blink_epoch = std::time::Instant::now();
                this.cursor_visible = true;
                cx.notify();
            }));

        div()
            .id(ElementId::NamedInteger("interactive-table-wrap".into(), idx as u64))
            .w_full()
            .flex()
            .flex_col()
            .children(table_toolbar)
            .child(
                div()
                    .id(ElementId::NamedInteger("interactive-table".into(), idx as u64))
                    .w_full()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .border_1()
                            .border_color(p.border)
                            .rounded(px(5.0))
                            .bg(p.bg_sheet)
                            .child(header_row)
                            .children(body_rows)
                            .children(add_row_btn),
                    ),
            )
            .child(bottom_hit_zone)
            .into_any_element()
    }

    /// Renders a single rendered header or body table cell with inline Markdown formatting and cursor support.
    fn render_table_cell(
        &self,
        args: TableCellRenderArgs<'_>,
        p: &crate::theme::ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cell_receiver = self
            .table_cell_layouts
            .borrow_mut()
            .entry((args.block_id, args.row, args.col))
            .or_insert_with(|| Rc::new(RefCell::new(None)))
            .clone();

        let tree = crate::engine::inline::InlineTextTree::parse_markdown_with_link_references(
            args.raw_text,
            args.link_refs,
        );
        let visible_text = tree.visible_text();
        let spans = tree.spans();
        let inline_code_spans: Vec<std::ops::Range<usize>> = spans
            .iter()
            .filter(|s| s.style.code)
            .map(|s| s.range.clone())
            .collect();

        let font_size = px(17.0);
        let line_height = px(27.2);
        let text_align = table_align_to_gpui(args.align);
        let cursor = args.is_focused.then(|| self.doc.cursor_offset.min(visible_text.len()));
        let mut cursor_color: Hsla = p.caret.into();
        if !self.cursor_visible || !args.is_focused || self.search_state.is_open {
            cursor_color.a = 0.0;
        }

        let runs = crate::ui::text_element::build_text_runs(
            &visible_text,
            &spans,
            args.base_font,
            crate::theme::mono_font(),
            crate::ui::text_element::TextRunStyles {
                text_color: p.text_main.into(),
                code_color: p.text_code.into(),
                link_color: p.text_link.into(),
                underline_thickness: px(1.0),
            },
        );

        let cell_selection = if self.search_state.is_open {
            self.search_state
                .active_table_match
                .as_ref()
                .and_then(|(bi, mr, mc, rng)| {
                    (*bi == args.block_idx && *mr == args.row && *mc == args.col)
                        .then_some(rng.clone())
                })
        } else {
            None
        };

        let cell_element = BlockTextElement::new(
            visible_text.into(),
            runs,
            font_size,
            line_height,
            text_align,
            cursor,
            cell_selection,
            cursor_color,
            p.selection.into(),
            px(1.5),
            inline_code_spans,
            p.bg_code.into(),
            Some(cell_receiver.clone()),
        );

        let cell_id = if args.row == 0 {
            format!("th-cell-{}-{}", args.block_id.0, args.col)
        } else {
            format!("td-cell-{}-{}-{}", args.block_id.0, args.row, args.col)
        };
        let block_idx = args.block_idx;
        let row = args.row;
        let col = args.col;

        let mut cell_div = div()
            .id(ElementId::Name(cell_id.into()))
            .px(px(10.0))
            .py(px(8.0))
            .min_h(px(42.0))
            .flex_1()
            .min_w(px(80.0))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.search_state.has_focus = false;
                    this.ime_marked_range = None;
                    this.split_active_pane = SplitPane::RightRendered;
                    let hit_offset = cell_receiver
                        .borrow()
                        .as_ref()
                        .map(|l| l.index_for_mouse_position(event.position))
                        .unwrap_or(0);
                    if event.modifiers.secondary()
                        && this.check_and_open_table_cell_link(block_idx, row, col, hit_offset, cx)
                    {
                        return;
                    }
                    this.doc.set_active_table_cell(block_idx, row, col);
                    this.doc.cursor_offset = hit_offset;
                    this.cursor_blink_epoch = std::time::Instant::now();
                    this.cursor_visible = true;
                    this.preferred_x = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.split_active_pane = SplitPane::RightRendered;
                    this.doc.set_active_table_cell(block_idx, row, col);
                    this.cursor_blink_epoch = std::time::Instant::now();
                    this.cursor_visible = true;
                    cx.notify();
                }),
            );

        if col + 1 < args.col_count {
            cell_div = cell_div.border_r_1().border_color(p.border);
        }
        if args.is_focused {
            cell_div = cell_div.bg(p.caret.opacity(0.12));
        }

        cell_div.child(cell_element).into_any_element()
    }
}

struct TableCellRenderArgs<'a> {
    block_id: crate::engine::state::BlockId,
    block_idx: usize,
    row: usize,
    col: usize,
    col_count: usize,
    raw_text: &'a str,
    align: crate::engine::table::TableAlign,
    base_font: Font,
    is_focused: bool,
    link_refs: &'a crate::engine::link::LinkReferenceDefinitions,
}
