mod buffer;
mod parser;
mod theme;

use buffer::EditorBuffer;
use gpui::prelude::*;
use gpui::*;
use parser::{parse_blocks, BlockKind, InlineSpan};
use std::path::PathBuf;
use theme::ThemeMode;

type MenuAction = Box<dyn Fn(&mut NotepadApp, &mut Context<NotepadApp>)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Live,
    Source,
    Split,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveMenu {
    None,
    File,
    Export,
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveModal {
    None,
    About,
}

pub struct NotepadApp {
    pub mode: EditorMode,
    pub theme: ThemeMode,
    pub active_menu: ActiveMenu,
    pub active_modal: ActiveModal,
    pub current_file: Option<PathBuf>,
    pub buffer: EditorBuffer,
    pub focus_handle: FocusHandle,
    pub status_message: Option<String>,
}

impl NotepadApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let initial_text = "# Marklet Live Editor\n\
> Welcome to Marklet! A lightweight, modern Markdown notepad in Rust & GPUI.\n\n\
## Typora-Style In-Place Editing\n\
- In **Live Preview**, inactive lines fold into clean rich formatting.\n\
- Click any line or move your cursor with arrow keys to reveal syntax and edit in-place!\n\n\
### Interactive Checklist\n\
- [ ] Try clicking this checkbox to toggle it directly\n\
- [x] Fast, pure Rust + GPUI architecture\n\
- [ ] Minimalist warm monochrome editorial design\n\n\
```rust\n\
fn main() {\n    println!(\"Enjoy writing with Marklet!\");\n}\n\
```\n\n\
*Supports italic*, **bold**, `inline code`, and ~~strikethrough~~ effortlessly.";

        Self {
            mode: EditorMode::Live,
            theme: ThemeMode::Dark,
            active_menu: ActiveMenu::None,
            active_modal: ActiveModal::None,
            current_file: None,
            buffer: EditorBuffer::new(initial_text),
            focus_handle: cx.focus_handle(),
            status_message: None,
        }
    }

    fn toggle_menu(&mut self, target: ActiveMenu, cx: &mut Context<Self>) {
        self.active_menu = if self.active_menu == target {
            ActiveMenu::None
        } else {
            target
        };
        cx.notify();
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;

        // Escape dismisses any open modals or menus
        if key == "escape" {
            if self.active_modal != ActiveModal::None || self.active_menu != ActiveMenu::None {
                self.active_modal = ActiveModal::None;
                self.active_menu = ActiveMenu::None;
                cx.notify();
            }
            return;
        }

        // Modal blocks document typing
        if self.active_modal != ActiveModal::None {
            return;
        }

        // Handle keyboard shortcuts (Ctrl/Cmd)
        if modifiers.control || modifiers.platform {
            match key {
                "n" => {
                    self.buffer = EditorBuffer::new("");
                    self.current_file = None;
                    self.status_message = Some("Created new document".into());
                    cx.notify();
                    return;
                }
                "o" => {
                    self.open_file_dialog(cx);
                    return;
                }
                "s" => {
                    self.save_file_dialog(cx);
                    return;
                }
                _ => {}
            }
            return;
        }

        match key {
            "backspace" => {
                self.buffer.backspace();
                cx.notify();
            }
            "delete" => {
                self.buffer.delete();
                cx.notify();
            }
            "enter" => {
                self.buffer.new_line();
                cx.notify();
            }
            "space" => {
                self.buffer.insert_char(' ');
                cx.notify();
            }
            "tab" => {
                self.buffer.insert_str("    ");
                cx.notify();
            }
            "left" => {
                self.buffer.move_left();
                cx.notify();
            }
            "right" => {
                self.buffer.move_right();
                cx.notify();
            }
            "up" => {
                self.buffer.move_up();
                cx.notify();
            }
            "down" => {
                self.buffer.move_down();
                cx.notify();
            }
            "home" => {
                self.buffer.move_home();
                cx.notify();
            }
            "end" => {
                self.buffer.move_end();
                cx.notify();
            }
            _ => {
                if let Some(ch) = &event.keystroke.key_char {
                    self.buffer.insert_str(ch);
                    cx.notify();
                } else if let Some(mut c) = key.chars().next().filter(|_| key.chars().count() == 1) {
                    if modifiers.shift {
                        c = c.to_uppercase().next().unwrap_or(c);
                    }
                    self.buffer.insert_char(c);
                    cx.notify();
                }
            }
        }
    }

    fn open_file_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown", "txt"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(content) => {
                    self.buffer = EditorBuffer::new(&content);
                    self.current_file = Some(path.clone());
                    self.status_message = Some(format!("Opened {}", path.display()));
                }
                Err(e) => {
                    self.status_message = Some(format!("Error opening file: {}", e));
                }
            }
            self.active_menu = ActiveMenu::None;
            cx.notify();
        }
    }

    fn save_file_dialog(&mut self, cx: &mut Context<Self>) {
        let path = if let Some(ref current) = self.current_file {
            Some(current.clone())
        } else {
            rfd::FileDialog::new()
                .add_filter("Markdown", &["md"])
                .save_file()
        };

        if let Some(target_path) = path {
            match std::fs::write(&target_path, self.buffer.to_string()) {
                Ok(_) => {
                    self.current_file = Some(target_path.clone());
                    self.status_message = Some(format!("Saved {}", target_path.display()));
                }
                Err(e) => {
                    self.status_message = Some(format!("Error saving file: {}", e));
                }
            }
            self.active_menu = ActiveMenu::None;
            cx.notify();
        }
    }

    fn export_html_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("HTML", &["html", "htm"])
            .save_file()
        {
            let mut html_output = String::from(
                "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
                <title>Marklet Export</title>\n\
                <style>\n\
                body { font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif; max-width: 760px; margin: 40px auto; padding: 0 20px; line-height: 1.6; color: #1a1a1a; }\n\
                h1, h2, h3 { color: #111; font-weight: 600; }\n\
                code { background: #f4f4f2; padding: 2px 6px; border-radius: 4px; font-family: monospace; font-size: 0.9em; }\n\
                pre code { display: block; padding: 12px; background: #f4f4f2; overflow-x: auto; border-radius: 6px; }\n\
                blockquote { border-left: 4px solid #111; margin: 0; padding-left: 16px; color: #555; background: #fbfbfa; }\n\
                </style>\n</head>\n<body>\n",
            );
            let content = self.buffer.to_string();
            let parser = pulldown_cmark::Parser::new(&content);
            pulldown_cmark::html::push_html(&mut html_output, parser);
            html_output.push_str("\n</body>\n</html>");

            match std::fs::write(&path, html_output) {
                Ok(_) => {
                    self.status_message = Some(format!("Exported HTML to {}", path.display()));
                }
                Err(e) => {
                    self.status_message = Some(format!("Error exporting HTML: {}", e));
                }
            }
            self.active_menu = ActiveMenu::None;
            cx.notify();
        }
    }

    fn render_inline_spans(&self, spans: Vec<InlineSpan>) -> impl IntoElement {
        let p = self.theme.palette();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .children(spans.into_iter().map(move |span| match span {
                InlineSpan::Plain(text) => div().child(text),
                InlineSpan::Code(code) => div()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .bg(p.bg_code)
                    .border_1()
                    .border_color(p.border)
                    .text_color(p.text_code)
                    .text_xs()
                    .child(code),
                InlineSpan::Bold(text) => div().font_weight(FontWeight::BOLD).child(text),
                InlineSpan::Italic(text) => div().italic().child(text),
                InlineSpan::Strikethrough(text) => div().line_through().text_color(p.text_muted).child(text),
            }))
    }

    fn render_live_blocks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let cursor_row = self.buffer.cursor_row;
        let cursor_col = self.buffer.cursor_col;

        let mut elements = Vec::new();
        let mut in_code_fence = false;

        for (row_idx, line) in self.buffer.lines.iter().enumerate() {
            let is_active = row_idx == cursor_row;
            let is_fence_delimiter = line.starts_with("```");

            if is_fence_delimiter {
                in_code_fence = !in_code_fence;
            }

            if is_active {
                // ACTIVE LINE: Reveal raw syntax with accurate cursor caret!
                let char_count = line.chars().count();
                let col = cursor_col.min(char_count);
                let byte_offset = line
                    .char_indices()
                    .nth(col)
                    .map_or(line.len(), |(idx, _)| idx);

                let before_cursor = line[..byte_offset].to_string();
                let after_cursor = line[byte_offset..].to_string();

                let active_item = div()
                    .id(ElementId::NamedInteger("active-line".into(), row_idx as u64))
                    .w_full()
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2()
                    .rounded_sm()
                    .bg(p.bg_surface)
                    .border_l_2()
                    .border_color(p.caret)
                    .flex()
                    .items_center()
                    .text_sm()
                    .child(div().child(before_cursor))
                    .child(
                        div()
                            .w(px(2.0))
                            .h(px(18.0))
                            .bg(p.caret)
                            .rounded_xs(),
                    )
                    .child(div().child(after_cursor));

                elements.push(active_item.into_any_element());
                continue;
            }

            // Code fence tracking across lines
            if is_fence_delimiter {
                if in_code_fence {
                    let lang = line.trim_start_matches('`').trim().to_string();
                    let el = div()
                        .id(ElementId::NamedInteger("fence-start".into(), row_idx as u64))
                        .mt_2()
                        .px_3()
                        .py_1()
                        .bg(p.bg_code)
                        .rounded_t_md()
                        .border_t_1()
                        .border_x_1()
                        .border_color(p.border)
                        .text_xs()
                        .text_color(p.text_muted)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }))
                        .child(if lang.is_empty() { "code".to_string() } else { lang });
                    elements.push(el.into_any_element());
                } else {
                    let el = div()
                        .id(ElementId::NamedInteger("fence-end".into(), row_idx as u64))
                        .mb_2()
                        .h(px(6.0))
                        .bg(p.bg_code)
                        .rounded_b_md()
                        .border_b_1()
                        .border_x_1()
                        .border_color(p.border)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }));
                    elements.push(el.into_any_element());
                }
                continue;
            }

            if in_code_fence {
                let el = div()
                    .id(ElementId::NamedInteger("code-line".into(), row_idx as u64))
                    .px_3()
                    .py_0p5()
                    .bg(p.bg_code)
                    .border_x_1()
                    .border_color(p.border)
                    .text_color(p.text_code)
                    .text_xs()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.buffer.set_cursor(row_idx, 0);
                        cx.notify();
                    }))
                    .child(if line.is_empty() { " ".to_string() } else { line.clone() });
                elements.push(el.into_any_element());
                continue;
            }

            // Inactive line: parse and render formatted markdown blocks
            let blocks = parse_blocks(line);
            for (_sub_idx, block) in blocks {
                let block_element: AnyElement = match block {
                    BlockKind::Heading(level, spans) => {
                        let (size_px, weight) = match level {
                            1 => (px(26.0), FontWeight::BOLD),
                            2 => (px(21.0), FontWeight::BOLD),
                            3 => (px(18.0), FontWeight::SEMIBOLD),
                            _ => (px(16.0), FontWeight::SEMIBOLD),
                        };
                        div()
                            .id(ElementId::NamedInteger("heading".into(), row_idx as u64))
                            .text_size(size_px)
                            .font_weight(weight)
                            .text_color(p.text_main)
                            .py_1p5()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.buffer.set_cursor(row_idx, 0);
                                cx.notify();
                            }))
                            .child(self.render_inline_spans(spans))
                            .into_any_element()
                    }
                    BlockKind::Blockquote(spans) => div()
                        .id(ElementId::NamedInteger("quote".into(), row_idx as u64))
                        .pl_3()
                        .py_1()
                        .my_1()
                        .border_l_4()
                        .border_color(p.accent)
                        .bg(p.bg_code)
                        .rounded_r_md()
                        .text_color(p.text_muted)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }))
                        .child(self.render_inline_spans(spans))
                        .into_any_element(),
                    BlockKind::TaskList(checked, spans) => div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_0p5()
                        .child(
                            div()
                                .id(ElementId::NamedInteger("task-box".into(), row_idx as u64))
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded_sm()
                                .border_1()
                                .border_color(p.border)
                                .bg(if checked { p.accent } else { p.bg_surface })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.buffer.toggle_task(row_idx);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(if checked { rgb(0xffffff) } else { p.text_muted })
                                        .child(if checked { "✓" } else { "" }),
                                ),
                        )
                        .child(
                            div()
                                .id(ElementId::NamedInteger("task-text".into(), row_idx as u64))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.buffer.set_cursor(row_idx, 0);
                                    cx.notify();
                                }))
                                .when(checked, |el| el.line_through().text_color(p.text_muted))
                                .child(self.render_inline_spans(spans)),
                        )
                        .into_any_element(),
                    BlockKind::BulletList(spans) => div()
                        .id(ElementId::NamedInteger("bullet".into(), row_idx as u64))
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_0p5()
                        .pl_2()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }))
                        .child(div().text_color(p.text_muted).child("•"))
                        .child(self.render_inline_spans(spans))
                        .into_any_element(),
                    BlockKind::NumberedList(num, spans) => div()
                        .id(ElementId::NamedInteger("numbered".into(), row_idx as u64))
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_0p5()
                        .pl_2()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }))
                        .child(div().text_color(p.text_muted).text_sm().child(format!("{}.", num)))
                        .child(self.render_inline_spans(spans))
                        .into_any_element(),
                    BlockKind::HorizontalRule => div()
                        .id(ElementId::NamedInteger("hr".into(), row_idx as u64))
                        .my_3()
                        .h(px(1.0))
                        .bg(p.border)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }))
                        .into_any_element(),
                    BlockKind::Paragraph(spans) => div()
                        .id(ElementId::NamedInteger("para".into(), row_idx as u64))
                        .py_0p5()
                        .min_h(px(22.0))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.buffer.set_cursor(row_idx, 0);
                            cx.notify();
                        }))
                        .child(self.render_inline_spans(spans))
                        .into_any_element(),
                    _ => div().into_any_element(),
                };
                elements.push(block_element);
            }
        }

        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(elements)
    }

    fn render_source(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let cursor_row = self.buffer.cursor_row;
        let cursor_col = self.buffer.cursor_col;

        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .text_sm()
            .children(self.buffer.lines.iter().enumerate().map(|(idx, line)| {
                let is_active = idx == cursor_row;
                div()
                    .id(ElementId::NamedInteger("src-line".into(), idx as u64))
                    .flex()
                    .items_center()
                    .py_0p5()
                    .px_1()
                    .rounded_sm()
                    .when(is_active, |el| el.bg(p.bg_surface))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.buffer.set_cursor(idx, 0);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(36.0))
                            .text_color(p.text_muted)
                            .text_right()
                            .pr_3()
                            .child(format!("{}", idx + 1)),
                    )
                    .child(
                        if is_active {
                            let col = cursor_col.min(line.chars().count());
                            let byte_offset = line.char_indices().nth(col).map_or(line.len(), |(i, _)| i);
                            div()
                                .flex()
                                .items_center()
                                .text_color(p.text_main)
                                .child(div().child(line[..byte_offset].to_string()))
                                .child(div().w(px(2.0)).h(px(16.0)).bg(p.caret).rounded_xs())
                                .child(div().child(line[byte_offset..].to_string()))
                                .into_any_element()
                        } else {
                            div()
                                .text_color(p.text_main)
                                .child(if line.is_empty() { " ".to_string() } else { line.clone() })
                                .into_any_element()
                        },
                    )
            }))
    }
}

impl Render for NotepadApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        if !self.focus_handle.is_focused(window) {
            self.focus_handle.focus(window);
        }

        let doc_name = if let Some(ref path) = self.current_file {
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("untitled.md")
                .to_string()
        } else {
            "untitled.md".to_string()
        };

        div()
            .id("app-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg_canvas)
            .text_color(p.text_main)
            // Top Toolbar (38px height)
            .child(
                div()
                    .h(px(38.0))
                    .w_full()
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(p.bg_toolbar)
                    .border_b_1()
                    .border_color(p.border)
                    // Left: Brand & Document
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_sm()
                                    .text_color(p.text_main)
                                    .child("Marklet"),
                            )
                            .child(
                                div()
                                    .h(px(12.0))
                                    .w(px(1.0))
                                    .bg(p.border),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child(doc_name),
                            ),
                    )
                    // Center: Segmented Mode Pill
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .bg(p.bg_surface)
                            .p_0p5()
                            .rounded_md()
                            .border_1()
                            .border_color(p.border)
                            .child(self.mode_pill("Live Preview", EditorMode::Live, cx))
                            .child(self.mode_pill("Source", EditorMode::Source, cx))
                            .child(self.mode_pill("Split", EditorMode::Split, cx)),
                    )
                    // Right: Actions
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(self.toolbar_btn("file-btn", "File", cx.listener(|this, _, _, cx| {
                                this.toggle_menu(ActiveMenu::File, cx);
                            })))
                            .child(self.toolbar_btn("export-btn", "Export", cx.listener(|this, _, _, cx| {
                                this.toggle_menu(ActiveMenu::Export, cx);
                            })))
                            .child(self.toolbar_btn(
                                "theme-btn",
                                match self.theme {
                                    ThemeMode::Dark => "☀ Light",
                                    ThemeMode::Light => "🌙 Dark",
                                },
                                cx.listener(|this, _, _, cx| {
                                    this.theme = match this.theme {
                                        ThemeMode::Dark => ThemeMode::Light,
                                        ThemeMode::Light => ThemeMode::Dark,
                                    };
                                    this.active_menu = ActiveMenu::None;
                                    cx.notify();
                                }),
                            ))
                            .child(self.toolbar_btn("help-btn", "Help", cx.listener(|this, _, _, cx| {
                                this.toggle_menu(ActiveMenu::Help, cx);
                            }))),
                    ),
            )
            // Floating Popovers
            .when(self.active_menu != ActiveMenu::None, |el| {
                el.child(self.render_floating_dropdown(cx))
            })
            // Main Editor Workspace (Centered Editorial Sheet)
            .child(
                div()
                    .id("editor-scroll")
                    .overflow_y_scroll()
                    .flex_1()
                    .w_full()
                    .p_6()
                    .child(
                        div()
                            .max_w(px(760.0))
                            .w_full()
                            .mx_auto()
                            .min_h(px(500.0))
                            .p_8()
                            .bg(p.bg_sheet)
                            .rounded_lg()
                            .border_1()
                            .border_color(p.border)
                            .child(match self.mode {
                                EditorMode::Live => self.render_live_blocks(cx).into_any_element(),
                                EditorMode::Source => self.render_source(cx).into_any_element(),
                                EditorMode::Split => div()
                                    .size_full()
                                    .flex()
                                    .gap_6()
                                    .child(
                                        div()
                                            .flex_1()
                                            .p_3()
                                            .bg(p.bg_code)
                                            .rounded_md()
                                            .border_1()
                                            .border_color(p.border)
                                            .child(self.render_source(cx)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .p_3()
                                            .child(self.render_live_blocks(cx)),
                                    )
                                    .into_any_element(),
                            }),
                    ),
            )
            // Status Bar (26px height)
            .child(
                div()
                    .h(px(26.0))
                    .w_full()
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(p.bg_toolbar)
                    .border_t_1()
                    .border_color(p.border)
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(format!(
                                "{} words · {} characters",
                                self.buffer.word_count(),
                                self.buffer.char_count()
                            ))
                            .when_some(self.status_message.as_ref(), |el, msg| {
                                el.child(div().text_color(p.accent).child(format!("• {}", msg)))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(format!(
                                "Ln {}, Col {}",
                                self.buffer.cursor_row + 1,
                                self.buffer.cursor_col + 1
                            ))
                            .child("Markdown (UTF-8)"),
                    ),
            )
            // Modal dialog if active
            .when(self.active_modal != ActiveModal::None, |el| {
                el.child(self.render_modal(cx))
            })
    }
}

impl NotepadApp {
    fn toolbar_btn(
        &self,
        id: &'static str,
        label: &'static str,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let p = self.theme.palette();
        div()
            .id(id)
            .px_2p5()
            .py_1()
            .rounded_sm()
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(p.bg_surface))
            .on_click(on_click)
            .child(label)
    }

    fn mode_pill(
        &self,
        label: &'static str,
        target: EditorMode,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.theme.palette();
        let is_active = self.mode == target;
        div()
            .id(label)
            .px_3()
            .py_0p5()
            .rounded_sm()
            .text_xs()
            .cursor_pointer()
            .when(is_active, |el| {
                el.bg(p.active_pill).text_color(rgb(0xffffff)).font_weight(FontWeight::SEMIBOLD)
            })
            .when(!is_active, |el| {
                el.text_color(p.text_muted).hover(|s| s.text_color(p.text_main))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mode = target;
                this.active_menu = ActiveMenu::None;
                cx.notify();
            }))
            .child(label)
    }

    fn render_floating_dropdown(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let (offset_right, items): (Pixels, Vec<(&str, MenuAction)>) = match self.active_menu {
            ActiveMenu::File => (
                px(160.0),
                vec![
                    ("New Document (Ctrl+N)", Box::new(|this, cx| {
                        this.buffer = EditorBuffer::new("");
                        this.current_file = None;
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                    ("Open File... (Ctrl+O)", Box::new(|this, cx| {
                        this.open_file_dialog(cx);
                    })),
                    ("Save File (Ctrl+S)", Box::new(|this, cx| {
                        this.save_file_dialog(cx);
                    })),
                ],
            ),
            ActiveMenu::Export => (
                px(110.0),
                vec![
                    ("Export as HTML", Box::new(|this, cx| {
                        this.export_html_dialog(cx);
                    })),
                ],
            ),
            ActiveMenu::Help => (
                px(20.0),
                vec![
                    ("About Marklet", Box::new(|this, cx| {
                        this.active_modal = ActiveModal::About;
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                ],
            ),
            ActiveMenu::None => (px(0.0), Vec::new()),
        };

        div()
            .absolute()
            .top(px(40.0))
            .right(offset_right)
            .w(px(200.0))
            .p_1p5()
            .bg(p.bg_sheet)
            .rounded_md()
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap_1()
            .children(items.into_iter().enumerate().map(move |(idx, (label, action))| {
                div()
                    .id(ElementId::NamedInteger("menu-item".into(), idx as u64))
                    .px_3()
                    .py_1p5()
                    .rounded_sm()
                    .text_xs()
                    .text_color(p.text_main)
                    .cursor_pointer()
                    .hover(|s| s.bg(p.bg_surface))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        action(this, cx);
                    }))
                    .child(label)
            }))
    }

    fn render_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        div()
            .absolute()
            .top(px(100.0))
            .left(px(200.0))
            .right(px(200.0))
            .p_6()
            .rounded_lg()
            .bg(p.bg_sheet)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap_3()
            .child(div().font_weight(FontWeight::BOLD).text_base().child("About Marklet"))
            .child(
                div()
                    .text_sm()
                    .text_color(p.text_muted)
                    .child("Marklet is an ultra-lightweight, distraction-free Markdown notepad built with Rust and GPUI.\nFeaturing Typora-style hybrid in-place live editing and minimalist design."),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(self.toolbar_btn("close-modal", "Close", cx.listener(|this, _, _, cx| {
                        this.active_modal = ActiveModal::None;
                        cx.notify();
                    }))),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1040.0), px(720.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(NotepadApp::new),
        )
        .unwrap();
    });
}
