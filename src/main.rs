mod buffer;
mod parser;
mod theme;

use gpui::prelude::*;
use gpui::*;
use parser::{parse_blocks, BlockKind, InlineSpan};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Direct,
    Source,
    Split,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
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
    Updates,
    About,
}

pub struct Palette {
    pub bg_main: Rgba,
    pub bg_toolbar: Rgba,
    pub bg_surface: Rgba,
    pub bg_code: Rgba,
    pub text_main: Rgba,
    pub text_muted: Rgba,
    pub text_code: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
}

impl ThemeMode {
    pub fn palette(&self) -> Palette {
        match self {
            ThemeMode::Dark => Palette {
                bg_main: rgb(0x18181b),
                bg_toolbar: rgb(0x202024),
                bg_surface: rgb(0x27272a),
                bg_code: rgb(0x111113),
                text_main: rgb(0xf4f4f5),
                text_muted: rgb(0xa1a1aa),
                text_code: rgb(0x38bdf8),
                border: rgb(0x3f3f46),
                accent: rgb(0x3b82f6),
            },
            ThemeMode::Light => Palette {
                bg_main: rgb(0xffffff),
                bg_toolbar: rgb(0xf4f4f5),
                bg_surface: rgb(0xe4e4e7),
                bg_code: rgb(0xf1f5f9),
                text_main: rgb(0x18181b),
                text_muted: rgb(0x52525b),
                text_code: rgb(0x0284c7),
                border: rgb(0xd4d4d8),
                accent: rgb(0x2563eb),
            },
        }
    }
}

pub struct NotepadApp {
    pub mode: EditorMode,
    pub theme: ThemeMode,
    pub active_menu: ActiveMenu,
    pub active_modal: ActiveModal,
    pub current_file: Option<PathBuf>,
    pub raw_text: String,
    pub focus_handle: FocusHandle,
}

impl NotepadApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            mode: EditorMode::Direct,
            theme: ThemeMode::Dark,
            active_menu: ActiveMenu::None,
            active_modal: ActiveModal::None,
            current_file: None,
            raw_text: String::from(
                "# Marklet Live Editor\n> Type > and space to create a quote block\nType `print(\"hello\")` and press space to render inline code!\n```rust\nfn main() {\n    println!(\"Code block!\");\n}\n```",
            ),
            focus_handle: cx.focus_handle(),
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

        if modifiers.control || modifiers.platform {
            return;
        }

        match key {
            "backspace" => {
                self.raw_text.pop();
                cx.notify();
            }
            "enter" => {
                self.raw_text.push('\n');
                cx.notify();
            }
            "space" => {
                self.raw_text.push(' ');
                cx.notify();
            }
            "tab" => {
                self.raw_text.push_str("    ");
                cx.notify();
            }
            _ => {
                if let Some(ch) = &event.keystroke.key_char {
                    self.raw_text.push_str(ch);
                    cx.notify();
                } else if key.len() == 1 {
                    let mut c = key.chars().next().unwrap();
                    if modifiers.shift {
                        c = c.to_ascii_uppercase();
                    }
                    self.raw_text.push(c);
                    cx.notify();
                }
            }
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
                    .text_sm()
                    .child(code),
                InlineSpan::Bold(text) => div().font_weight(FontWeight::BOLD).child(text),
                InlineSpan::Italic(text) => div().italic().child(text),
                InlineSpan::Strikethrough(text) => div().line_through().child(text),
            }))
    }

    fn render_direct_blocks(&self) -> impl IntoElement {
        let p = self.theme.palette();
        let blocks = parse_blocks(&self.raw_text);

        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .children(blocks.into_iter().map(|(_line_idx, block)| match block {
                BlockKind::Heading(level, spans) => {
                    let size_px = match level {
                        1 => px(26.0),
                        2 => px(21.0),
                        _ => px(18.0),
                    };
                    div()
                        .text_size(size_px)
                        .font_weight(FontWeight::BOLD)
                        .py_1()
                        .child(self.render_inline_spans(spans))
                }
                BlockKind::Blockquote(spans) => div()
                    .pl_3()
                    .py_1()
                    .border_l_4()
                    .border_color(p.accent)
                    .bg(p.bg_surface)
                    .rounded_r_md()
                    .text_color(p.text_muted)
                    .child(self.render_inline_spans(spans)),
                BlockKind::CodeFenceStart(lang) => div()
                    .mt_1()
                    .px_3()
                    .py_1()
                    .bg(p.bg_code)
                    .rounded_t_md()
                    .border_t_1()
                    .border_x_1()
                    .border_color(p.border)
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(if lang.is_empty() {
                        "code".to_string()
                    } else {
                        lang
                    }),
                BlockKind::CodeLine(code) => div()
                    .px_3()
                    .py_0p5()
                    .bg(p.bg_code)
                    .border_x_1()
                    .border_color(p.border)
                    .text_color(p.text_code)
                    .text_sm()
                    .child(code),
                BlockKind::CodeFenceEnd => div()
                    .mb_1()
                    .h(px(6.0))
                    .bg(p.bg_code)
                    .rounded_b_md()
                    .border_b_1()
                    .border_x_1()
                    .border_color(p.border),
                BlockKind::TaskList(checked, spans) => div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_0p5()
                    .child(div().child(if checked { "☑" } else { "☐" }))
                    .child(self.render_inline_spans(spans)),
                BlockKind::BulletList(spans) => div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_0p5()
                    .child(div().text_color(p.text_muted).child("•"))
                    .child(self.render_inline_spans(spans)),
                BlockKind::NumberedList(num, spans) => div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_0p5()
                    .child(div().text_color(p.text_muted).child(format!("{}.", num)))
                    .child(self.render_inline_spans(spans)),
                BlockKind::HorizontalRule => div()
                    .my_2()
                    .h(px(1.0))
                    .bg(p.border),
                BlockKind::Paragraph(spans) => div().py_0p5().child(self.render_inline_spans(spans)),
            }))
    }
}

impl Render for NotepadApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        if !self.focus_handle.is_focused(window) {
            self.focus_handle.focus(window);
        }

        div()
            .id("app-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg_main)
            .text_color(p.text_main)
            // Top Toolbar
            .child(
                div()
                    .h(px(40.0))
                    .w_full()
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(p.bg_toolbar)
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.toolbar_btn("file-btn", "File", cx.listener(|this, _, _, cx| {
                                this.toggle_menu(ActiveMenu::File, cx);
                            })))
                            .child(self.toolbar_btn("export-btn", "Export", cx.listener(|this, _, _, cx| {
                                this.toggle_menu(ActiveMenu::Export, cx);
                            })))
                            .child(self.toolbar_btn(
                                "theme-btn",
                                match self.theme {
                                    ThemeMode::Dark => "Theme: Dark",
                                    ThemeMode::Light => "Theme: Light",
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
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(self.mode_btn("mode-direct", "Direct", EditorMode::Direct, cx))
                            .child(self.mode_btn("mode-source", "Source", EditorMode::Source, cx))
                            .child(self.mode_btn("mode-split", "Split", EditorMode::Split, cx)),
                    ),
            )
            .when(self.active_menu != ActiveMenu::None, |el| {
                el.child(self.render_dropdown(cx))
            })
            // Main Editor Workspace
            .child(
                div()
                    .id("editor-scroll")
                    .overflow_y_scroll()
                    .flex_1()
                    .w_full()
                    .p_4()
                    .child(match self.mode {
                        EditorMode::Direct => self.render_direct_blocks().into_any_element(),
                        EditorMode::Source => div()
                            .text_sm()
                            .text_color(p.text_main)
                            .child(format!("{}█", self.raw_text))
                            .into_any_element(),
                        EditorMode::Split => div()
                            .size_full()
                            .flex()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .p_3()
                                    .bg(p.bg_code)
                                    .rounded_md()
                                    .border_1()
                                    .border_color(p.border)
                                    .text_sm()
                                    .child(format!("{}█", self.raw_text)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .p_3()
                                    .child(self.render_direct_blocks()),
                            )
                            .into_any_element(),
                    }),
            )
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
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|s| s.bg(p.bg_surface))
            .on_click(on_click)
            .child(label)
    }

    fn mode_btn(
        &self,
        id: &'static str,
        label: &'static str,
        target: EditorMode,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.theme.palette();
        let active = self.mode == target;
        div()
            .id(id)
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .bg(if active { p.accent } else { p.bg_surface })
            .text_color(if active { rgb(0xffffff) } else { p.text_main })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mode = target;
                this.active_menu = ActiveMenu::None;
                cx.notify();
            }))
            .child(label)
    }

    fn render_dropdown(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        div()
            .w_full()
            .px_3()
            .py_2()
            .bg(p.bg_surface)
            .border_b_1()
            .border_color(p.border)
            .flex()
            .gap_3()
            .child(match self.active_menu {
                ActiveMenu::File => div()
                    .flex()
                    .gap_3()
                    .child(self.toolbar_btn("file-new", "New", cx.listener(|this, _, _, cx| {
                        this.raw_text.clear();
                        this.current_file = None;
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })))
                    .child(self.toolbar_btn("file-open", "Open...", cx.listener(|this, _, _, cx| {
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })))
                    .child(self.toolbar_btn("file-save", "Save", cx.listener(|this, _, _, cx| {
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    }))),
                ActiveMenu::Export => div()
                    .flex()
                    .gap_3()
                    .child(self.toolbar_btn("exp-html", "Export as HTML", cx.listener(|this, _, _, cx| {
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })))
                    .child(self.toolbar_btn("exp-pdf", "Export as PDF", cx.listener(|this, _, _, cx| {
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    }))),
                ActiveMenu::Help => div()
                    .flex()
                    .gap_3()
                    .child(self.toolbar_btn("help-updates", "Check for Updates", cx.listener(|this, _, _, cx| {
                        this.active_modal = ActiveModal::Updates;
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })))
                    .child(self.toolbar_btn("help-about", "About", cx.listener(|this, _, _, cx| {
                        this.active_modal = ActiveModal::About;
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    }))),
                ActiveMenu::None => div(),
            })
    }

    fn render_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let (title, body) = match self.active_modal {
            ActiveModal::Updates => ("Updates", "Marklet v0.1.0 is up to date."),
            ActiveModal::About => (
                "About Marklet",
                "Ultra-lightweight Rust + GPUI Markdown Notepad.\nModes: Direct | Source | Split.",
            ),
            ActiveModal::None => ("", ""),
        };

        div()
            .p_4()
            .m_4()
            .rounded_md()
            .bg(p.bg_surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap_2()
            .child(div().font_weight(FontWeight::BOLD).child(title))
            .child(div().text_color(p.text_muted).child(body))
            .child(self.toolbar_btn("close-modal", "Close", cx.listener(|this, _, _, cx| {
                this.active_modal = ActiveModal::None;
                cx.notify();
            })))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.0), px(640.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| NotepadApp::new(cx)),
        )
        .unwrap();
    });
}