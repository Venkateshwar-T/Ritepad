//! Modal dialogs (About, Font Size, Confirm Close).

use gpui::prelude::*;
use gpui::*;
use crate::app::state::RitepadApp;
use crate::theme::ThemePalette;
use crate::ui::chrome::{toolbar_button, ActiveModal};
use crate::ui::components::modal::{modal_backdrop, modal_panel};

fn about_section_header(title: &'static str, p: &ThemePalette) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(p.text_main)
        .pb_1()
        .border_b_1()
        .border_color(p.border)
        .child(title)
}

fn about_feature_item(title: &'static str, desc: &'static str, p: &ThemePalette) -> Div {
    div()
        .p_2p5()
        .rounded_md()
        .bg(p.bg_surface)
        .border_1()
        .border_color(p.border)
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_main)
                .child(title),
        )
        .child(
            div()
                .text_xs()
                .text_color(p.text_muted)
                .child(desc),
        )
}

fn about_shortcut_row(keys: &'static str, action: &'static str, p: &ThemePalette) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py_0p5()
        .child(
            div()
                .text_xs()
                .text_color(p.text_muted)
                .child(action),
        )
        .child(
            div()
                .flex_shrink_0()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .bg(p.bg_surface)
                .border_1()
                .border_color(p.border)
                .font_weight(FontWeight::MEDIUM)
                .text_xs()
                .text_color(p.text_main)
                .child(keys),
        )
}

impl RitepadApp {
    pub(crate) fn render_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        modal_backdrop(match self.active_modal {
            ActiveModal::None => div().into_any_element(),
            ActiveModal::FontSize => {
                let font_size_val = self.source_font_size.round() as u32;
                modal_panel("font-size-modal", px(320.0), &p)
                    .bg(p.bg_canvas)
                    .shadow_md()
                    .p_5()
                    .gap_4()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text_main)
                                        .child("Source Mode Font Size"),
                                )
                                .child(
                                    div()
                                        .id("close-font-modal")
                                        .text_xs()
                                        .text_color(p.text_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(p.text_main))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.active_modal = ActiveModal::None;
                                            cx.notify();
                                        }))
                                        .child("✕"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap_4()
                                .py_2()
                                .child(
                                    div()
                                        .id("font-minus")
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .rounded_md()
                                        .bg(p.bg_surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.border))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.source_font_size > 10.0 {
                                                this.source_font_size -= 1.0;
                                                this.save_app_settings();
                                                cx.notify();
                                            }
                                        }))
                                        .child("−"),
                                )
                                .child(
                                    div()
                                        .w(px(90.0))
                                        .text_center()
                                        .text_xl()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text_main)
                                        .child(format!("{} px", font_size_val)),
                                )
                                .child(
                                    div()
                                        .id("font-plus")
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .rounded_md()
                                        .bg(p.bg_surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.border))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.source_font_size < 36.0 {
                                                this.source_font_size += 1.0;
                                                this.save_app_settings();
                                                cx.notify();
                                            }
                                        }))
                                        .child("+"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .children([12.0, 14.0, 16.0, 18.0, 20.0, 24.0].map(|preset| {
                                    let is_active = (self.source_font_size - preset).abs() < 0.5;
                                    div()
                                        .id(ElementId::NamedInteger("preset".into(), preset as u64))
                                        .px_2()
                                        .py_1()
                                        .rounded_sm()
                                        .text_xs()
                                        .cursor_pointer()
                                        .when(is_active, |el| el.bg(p.active_pill).text_color(p.text_on_active_pill))
                                        .when(!is_active, |el| {
                                            el.bg(p.bg_surface)
                                                .text_color(p.text_muted)
                                                .hover(|s| s.text_color(p.text_main))
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.source_font_size = preset;
                                            this.save_app_settings();
                                            cx.notify();
                                        }))
                                        .child(format!("{preset:.0}"))
                                })),
                        )
                        .child(
                            div()
                                .id("font-done")
                                .mt_2()
                                .h(px(32.0))
                                .w_full()
                                .rounded_md()
                                .bg(p.active_pill)
                                .text_color(p.text_on_active_pill)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dismiss_modal();
                                    cx.notify();
                                }))
                                .child("Done"),
                        )
                        .into_any_element()
                }
            ActiveModal::ConfirmCloseTab { tab_index } | ActiveModal::ConfirmCloseWindow { tab_index } => {
                let is_window_close = matches!(self.active_modal, ActiveModal::ConfirmCloseWindow { .. });
                let tab_title = self
                    .tab_manager
                    .tabs
                    .get(tab_index)
                    .map(|t| t.title.clone())
                    .unwrap_or_else(|| "Untitled".to_string());

                modal_panel("confirm-close-modal-panel", px(460.0), &p)
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_base()
                                .text_color(p.text_main)
                                .child(format!("Save changes to \"{}\"?", tab_title)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.text_muted)
                                .child("Your changes will be lost if you don't save them."),
                        )
                        .child(
                            div()
                                .mt_3()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap_2()
                                .child(
                                    div()
                                        .id("btn-confirm-save")
                                        .px_4()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(p.active_pill)
                                        .text_color(p.text_on_active_pill)
                                        .when(self.modal_selected_button == Some(0), |s| s.border_2().border_color(p.caret))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.confirm_close_save(tab_index, is_window_close, window, cx);
                                        }))
                                        .child("Save"),
                                )
                                .child(
                                    div()
                                        .id("btn-confirm-dont-save")
                                        .px_4()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(p.bg_surface)
                                        .border_1()
                                        .border_color(if self.modal_selected_button == Some(1) { p.caret } else { p.border })
                                        .text_color(p.text_main)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.bg_toolbar))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.confirm_close_dont_save(tab_index, is_window_close, window, cx);
                                        }))
                                        .child("Don't Save"),
                                )
                                .child(
                                    div()
                                        .id("btn-confirm-cancel")
                                        .px_4()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(p.bg_surface)
                                        .border_1()
                                        .border_color(if self.modal_selected_button == Some(2) { p.caret } else { p.border })
                                        .text_color(p.text_muted)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(p.text_main).bg(p.bg_toolbar))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_modal();
                                            cx.notify();
                                        }))
                                        .child("Cancel"),
                                ),
                        )
                        .into_any_element()
                }
            ActiveModal::About => {
                modal_panel("about-modal-panel", px(480.0), &p)
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_base()
                                            .text_color(p.text_main)
                                            .child("Ritepad"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("Lightweight, minimalist Markdown, JSON, Plain Text, and code editor built with Rust and GPUI."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(about_feature_item(
                                "Rendered, Source & Split Markdown",
                                "Switch seamlessly between rich live-preview editing, raw Markdown source, or synced side-by-side Split view, including tables, quotes, nested lists, images, HTML blocks, and footnotes.",
                                &p,
                            ))
                            .child(about_feature_item(
                                "JSON, Plain Text & 23 Code Languages",
                                "Includes live JSON validation and folding, plain text editing, multi-tab unsaved protection, and syntax highlighting.",
                                &p,
                            )),
                    )
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(toolbar_button(
                                "close-about-modal",
                                "Close",
                                px(64.0),
                                &p,
                                cx.listener(|this, _, _, cx| {
                                    this.dismiss_modal();
                                    cx.notify();
                                }),
                            )),
                    )
                    .into_any_element()
            }
            ActiveModal::DefaultApps => {
                let status = self.default_apps_status.clone();
                let open_settings_label = if cfg!(target_os = "windows") {
                    "Open Default Apps"
                } else if cfg!(target_os = "macos") {
                    "How to Set Default"
                } else {
                    "Set Markdown Default"
                };

                modal_panel("default-apps-modal-panel", px(460.0), &p)
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_base()
                                    .text_color(p.text_main)
                                    .child("Default File Associations"),
                            )
                            .child(
                                div()
                                    .id("close-default-apps-x")
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(p.text_main))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dismiss_modal();
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_muted)
                            .child("Register Ritepad with your operating system so it appears in \"Open with\" menus and Default Apps settings for Markdown (.md, .markdown), Plain Text (.txt), JSON (.json), and code files."),
                    )
                    .when_some(status, |el, msg| {
                        el.child(
                            div()
                                .p_2p5()
                                .rounded_md()
                                .bg(p.bg_surface)
                                .border_1()
                                .border_color(p.border)
                                .text_xs()
                                .text_color(p.text_main)
                                .child(msg),
                        )
                    })
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("btn-register-file-types")
                                            .px_3()
                                            .py_1p5()
                                            .rounded_md()
                                            .bg(p.active_pill)
                                            .text_color(p.text_on_active_pill)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.9))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let result = crate::app::file_assoc::register_with_os();
                                                this.default_apps_status = Some(match result {
                                                    Ok(msg) | Err(msg) => msg,
                                                });
                                                cx.notify();
                                            }))
                                            .child("Register File Types"),
                                    )
                                    .child(
                                        div()
                                            .id("btn-open-default-apps")
                                            .px_3()
                                            .py_1p5()
                                            .rounded_md()
                                            .bg(p.bg_surface)
                                            .border_1()
                                            .border_color(p.border)
                                            .text_color(p.text_main)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.bg_toolbar))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let result = crate::app::file_assoc::open_os_default_apps_settings();
                                                this.default_apps_status = Some(match result {
                                                    Ok(msg) | Err(msg) => msg,
                                                });
                                                cx.notify();
                                            }))
                                            .child(open_settings_label),
                                    ),
                            )
                            .child(toolbar_button(
                                "close-default-apps-modal",
                                "Close",
                                px(64.0),
                                &p,
                                cx.listener(|this, _, _, cx| {
                                    this.dismiss_modal();
                                    cx.notify();
                                }),
                            )),
                    )
                    .into_any_element()
            }
            ActiveModal::Help => {
                modal_panel("help-modal-panel", px(680.0), &p)
                    .max_h(relative(0.88))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_base()
                                    .text_color(p.text_main)
                                    .child("Help & Keyboard Shortcuts"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("Quick reference for Markdown syntax triggers, file & tab controls, and editor shortcuts."),
                            ),
                    )
                    .child(
                        div()
                            .id("help-modal-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.about_scroll_handle)
                            .pr_2()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(about_section_header("Markdown Triggers & Inline Syntax", &p))
                                    .child(about_shortcut_row("#  ..  ###### ", "Headings 1 to 6", &p))
                                    .child(about_shortcut_row(">  /  > >  /  --- ", "Blockquote / Nested quote / Horizontal divider", &p))
                                    .child(about_shortcut_row("-  or *  /  1.  or 1) ", "Bulleted / Numbered list", &p))
                                    .child(about_shortcut_row("Tab / Shift+Tab", "Indent / Outdent nested lists & paragraphs", &p))
                                    .child(about_shortcut_row("- [ ]  /  - [x] ", "Task checklist (click checkbox to toggle)", &p))
                                    .child(about_shortcut_row("``` or ~~~", "Fenced code block (Shift+Enter inserts newline)", &p))
                                    .child(about_shortcut_row("*italic*  **bold**  `code`  ~~strike~~", "Live inline formatting & [label](url) links (Ctrl+Click to open)", &p))
                                    .child(about_shortcut_row("![alt](src)  /  [^id]  /  [^id]:", "Local or remote images & interactive footnotes", &p)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(about_section_header("Files, Tabs & Editing Shortcuts", &p))
                                    .child(about_shortcut_row("Ctrl+N / Ctrl+Shift+N", "New Plain Text / New Markdown tab", &p))
                                    .child(about_shortcut_row("Ctrl+T / Ctrl+W", "New tab / Close current tab", &p))
                                    .child(about_shortcut_row("Ctrl+Tab / Ctrl+Shift+Tab", "Next / Previous tab", &p))
                                    .child(about_shortcut_row("Ctrl+O / Ctrl+S / Ctrl+Shift+S", "Open / Save / Save As", &p))
                                    .child(about_shortcut_row("Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z)", "Undo / Redo", &p))
                                    .child(about_shortcut_row("Ctrl+X / Ctrl+C / Ctrl+V", "Cut / Copy / Paste (pasting a URL over selection links it)", &p))
                                    .child(about_shortcut_row("Ctrl+A / Alt+A", "Select entire document", &p))
                                    .child(about_shortcut_row("Ctrl+K", "Insert or wrap selection in a Markdown link", &p))
                                    .child(about_shortcut_row("Ctrl+Left/Right (+Shift)", "Jump or select by word", &p))
                                    .child(about_shortcut_row("Ctrl+Backspace / Ctrl+Delete", "Delete previous / next word", &p))
                                    .child(about_shortcut_row("PageUp / PageDown", "Scroll & move cursor by page", &p)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(about_section_header("Search, Tables & JSON Shortcuts", &p))
                                    .child(about_shortcut_row("Ctrl+F / Ctrl+H", "Open Find / Replace palette", &p))
                                    .child(about_shortcut_row("Enter / Shift+Enter", "Next / Previous match (in Find bar)", &p))
                                    .child(about_shortcut_row("Alt+C / Alt+W / Alt+R", "Toggle Case / Whole Word / Regex (in Find bar)", &p))
                                    .child(about_shortcut_row("Tab / Shift+Tab", "Next / Previous cell inside a table", &p))
                                    .child(about_shortcut_row("Ctrl+Shift+F", "Pretty-format JSON document", &p)),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("Scroll with wheel or Up/Down/PageUp/PageDown • Esc or Enter to close"),
                            )
                            .child(toolbar_button(
                                "close-help-modal",
                                "Close",
                                px(64.0),
                                &p,
                                cx.listener(|this, _, _, cx| {
                                    this.dismiss_modal();
                                    cx.notify();
                                }),
                            )),
                    )
                    .into_any_element()
            }
        }.into_any_element())
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.dismiss_modal();
            cx.notify();
        }))
    }
}
