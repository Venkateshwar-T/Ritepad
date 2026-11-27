//! Editor status bar and quick format-switcher popup.

use gpui::prelude::*;
use gpui::*;

use crate::app::state::RitepadApp;
use crate::engine::state::DocumentKind;
use crate::theme::{Palette, ThemeMode};

impl RitepadApp {
    pub(crate) fn render_status_bar(&self, active_block_idx: usize, cursor_offset: usize, words: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
                let active_link = self.doc.blocks.get(active_block_idx).and_then(|b| {
                    b.title
                        .link_at(cursor_offset)
                        .map(|l| l.open_target().to_string())
                        .or_else(|| {
                            crate::engine::markdown::find_link_at(
                                &b.title.visible_text(),
                                cursor_offset,
                            )
                        })
                });

                let json_path = if self.doc.kind == DocumentKind::Json {
                    self.with_json_cache(|lines, _| {
                        crate::engine::json::json_path_at(lines, active_block_idx, cursor_offset)
                    })
                } else {
                    None
                };

                let validation_err = if self.doc.kind == DocumentKind::Json {
                    self.doc.json_diagnostic.as_ref().map(|d| {
                        format!("JSON: Ln {}, Col {} - {}", d.line + 1, d.column + 1, d.message)
                    })
                } else {
                    None
                };

                let right_text_color: Hsla = if self.status_message.is_some() {
                    p.text_main.into()
                } else if validation_err.is_some() {
                    if self.theme == ThemeMode::Dark {
                        hsla(0.0, 0.85, 0.65, 1.0)
                    } else {
                        hsla(0.0, 0.75, 0.45, 1.0)
                    }
                } else if active_link.is_some() {
                    p.text_link.into()
                } else {
                    p.text_muted.into()
                };

                let mode_tag = match self.doc.kind {
                    DocumentKind::Markdown => "MARKDOWN",
                    DocumentKind::PlainText => "TEXT",
                    DocumentKind::Json => "JSON",
                    DocumentKind::Code(lang) => lang.display_name(),
                };

                let right_text = if let Some(ref msg) = self.status_message {
                    if msg == "MARKDOWN" || msg == "TEXT" || msg == "JSON" {
                        String::new()
                    } else if msg.starts_with("Opened ") {
                        if let Some(ref file_path) = self.current_file {
                            if msg.ends_with(&file_path.display().to_string()) {
                                msg.clone()
                            } else {
                                String::new()
                            }
                        } else {
                            String::new()
                        }
                    } else {
                        msg.clone()
                    }
                } else if let Some(ref err) = validation_err {
                    err.clone()
                } else if let Some(ref link) = active_link {
                    let shortcut = if cfg!(target_os = "macos") {
                        "Cmd+Click"
                    } else {
                        "Ctrl+Click"
                    };
                    format!("Link: {} ({} to open)", link, shortcut)
                } else {
                    String::new()
                };

                let mut left_children = Vec::new();
                left_children.push(
                    div().child(format!("Ln {}, Col {}", active_block_idx + 1, cursor_offset + 1)).into_any_element(),
                );

                if self.doc.kind == DocumentKind::Json {
                    left_children.push(div().child("Spaces: 2").into_any_element());
                    if let Some(path) = json_path {
                        left_children.push(div().text_color(p.text_main).child(path).into_any_element());
                    }
                } else {
                    left_children.push(div().child(format!("{} words", words)).into_any_element());
                }

                left_children.push(div().child("UTF-8").into_any_element());

                let switchable = self.is_format_switchable();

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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .text_color(p.text_muted)
                            .children(left_children),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .when(!right_text.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_color(right_text_color)
                                        .child(right_text),
                                )
                            })
                            .when(self.status_message.as_ref().is_some_and(|m| m.starts_with("Saved")), |el| {
                                el.child(
                                    div()
                                        .id("status-saved-text")
                                        .text_color(rgba(0x22c55eff))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Saved"),
                                )
                            })
                            .child(if switchable {
                                div()
                                    .id("format-switcher-btn")
                                    .cursor_pointer()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(3.0))
                                    .hover(|h| h.bg(p.bg_surface).text_color(p.text_main))
                                    .text_color(p.text_muted)
                                    .font_weight(FontWeight::MEDIUM)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.format_popup_open = !this.format_popup_open;
                                        cx.notify();
                                    }))
                                    .child(mode_tag)
                            } else {
                                div()
                                    .id("format-switcher-btn-locked")
                                    .cursor_default()
                                    .px_2()
                                    .py_0p5()
                                    .text_color(p.text_muted.opacity(0.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(mode_tag)
                            }),
                    )
                    .into_any_element()
    }

    pub(crate) fn render_format_switcher_overlay(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let options: &[(&'static str, DocumentKind)] = &[
            ("Plain Text (.txt)", DocumentKind::PlainText),
            ("Markdown (.md)", DocumentKind::Markdown),
        ];
        div()
            .id("format-popup-overlay")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            this.format_popup_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("format-popup-menu")
                                .absolute()
                                .bottom(px(32.0))
                                .right(px(16.0))
                                .w(px(170.0))
                                .bg(p.bg_sheet)
                                .border_1()
                                .border_color(p.border)
                                .rounded(px(6.0))
                                .shadow_lg()
                                .p_1()
                                .flex()
                                .flex_col()
                                .gap(px(1.0))
                                .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                                    cx.stop_propagation();
                                })
                                .children(options.iter().enumerate().map(|(opt_idx, (label, kind))| {
                                    let is_current = self.doc.kind == *kind;
                                    let target_kind = *kind;
                                    div()
                                        .id(ElementId::NamedInteger("fmt-opt".into(), opt_idx as u64))
                                        .px_2()
                                        .py_1()
                                        .rounded(px(4.0))
                                        .text_size(px(12.0))
                                        .cursor_pointer()
                                        .when(is_current, |s| s.bg(p.bg_surface).text_color(p.text_main).font_weight(FontWeight::SEMIBOLD))
                                        .when(!is_current, |s| s.text_color(p.text_muted).hover(|h| h.bg(p.bg_surface).text_color(p.text_main)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.tab_manager.switch_active_kind(target_kind);
                                            this.doc = this.tab_manager.active_tab().doc.clone();
                                            this.block_layouts.clear();
                                            this.format_popup_open = false;
                                            cx.notify();
                                        }))
                                        .child(*label)
                                })),
                        )
                        .into_any_element()
    }
}
