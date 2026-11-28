//! Floating dropdown menus for File, Edit, and Settings.

use gpui::prelude::*;
use gpui::*;
use crate::app::state::{MenuItem, RitepadApp};
use crate::engine::state::DocumentKind;
use crate::theme::ThemeMode;
use crate::ui::chrome::{ActiveMenu, ActiveModal, ViewMode};
use crate::ui::components::dropdown::{dropdown_panel, menu_divider};

impl RitepadApp {
    pub(crate) fn menu_items_for(&self, menu: ActiveMenu) -> (Pixels, Vec<MenuItem>) {
        match menu {
            ActiveMenu::File => (
                px(16.0),
                vec![
                    ("New Text File".to_string(), Some("Ctrl+N"), Box::new(|this, cx| {
                        this.new_document_tab(DocumentKind::PlainText);
                        cx.notify();
                    })),
                    ("New Markdown File".to_string(), Some("Ctrl+Shift+N"), Box::new(|this, cx| {
                        this.new_document_tab(DocumentKind::Markdown);
                        cx.notify();
                    })),
                    ("---".to_string(), None, Box::new(|_, _| {})),
                    ("Open File...".to_string(), Some("Ctrl+O"), Box::new(|this, cx| {
                        this.open_file_dialog(cx);
                    })),
                    ("Save File".to_string(), Some("Ctrl+S"), Box::new(|this, cx| {
                        this.save_file_dialog(cx);
                    })),
                    ("Save As...".to_string(), Some("Ctrl+Shift+S"), Box::new(|this, cx| {
                        this.save_file_as_dialog(cx);
                    })),
                ],
            ),
            ActiveMenu::Edit => {
                let mut edit_items: Vec<MenuItem> = vec![
                    ("Undo".to_string(), Some("Ctrl+Z"), Box::new(|this, cx| {
                        this.undo(cx);
                        this.active_menu = ActiveMenu::None;
                    })),
                    ("Redo".to_string(), Some("Ctrl+Y"), Box::new(|this, cx| {
                        this.redo(cx);
                        this.active_menu = ActiveMenu::None;
                    })),
                    ("---".to_string(), None, Box::new(|_, _| {})),
                    ("Cut".to_string(), Some("Ctrl+X"), Box::new(|this, cx| {
                        if let Some(text) = this.selected_text() {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                            this.save_history_snapshot();
                            this.delete_selection();
                        }
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                    ("Copy".to_string(), Some("Ctrl+C"), Box::new(|this, cx| {
                        if let Some(text) = this.selected_text() {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        } else if let Some(block) = this.doc.active_block() {
                            let copy_text = if this.doc.kind == DocumentKind::Markdown && !this.doc.is_source_mode {
                                block.to_markdown()
                            } else {
                                block.title.visible_text()
                            };
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_text));
                        }
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                    ("Paste".to_string(), Some("Ctrl+V"), Box::new(|this, cx| {
                        if let Some(item) = cx.read_from_clipboard()
                            && let Some(text) = item.text()
                        {
                            this.save_history_snapshot();
                            this.delete_selection();
                            this.doc.paste_str(&text);
                            this.cached_block_heights.borrow_mut().clear();
                            this.split_rendered_heights.borrow_mut().clear();
                        }
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                    ("---".to_string(), None, Box::new(|_, _| {})),
                    ("Select All".to_string(), Some("Ctrl+A"), Box::new(|this, cx| {
                        this.select_all(cx);
                        this.active_menu = ActiveMenu::None;
                    })),
                    ("---".to_string(), None, Box::new(|_, _| {})),
                    ("Find...".to_string(), Some("Ctrl+F"), Box::new(|this, cx| {
                        if let Some(selected) = this.selected_text()
                            && !selected.is_empty()
                            && !selected.contains('\n')
                        {
                            this.search_state.query = selected;
                        }
                        this.search_state.open_find();
                        this.search_state.active_match_index = 0;
                        this.select_current_match();
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                    ("Replace...".to_string(), Some("Ctrl+H"), Box::new(|this, cx| {
                        if let Some(selected) = this.selected_text()
                            && !selected.is_empty()
                            && !selected.contains('\n')
                        {
                            this.search_state.query = selected;
                        }
                        this.search_state.open_replace();
                        this.search_state.active_match_index = 0;
                        this.select_current_match();
                        this.active_menu = ActiveMenu::None;
                        cx.notify();
                    })),
                ];

                if self.doc.kind == DocumentKind::Json {
                    edit_items.push(("---".to_string(), None, Box::new(|_, _| {})));
                    edit_items.push((
                        "Format JSON".to_string(),
                        Some("Ctrl+Shift+F"),
                        Box::new(|this, cx| {
                            this.save_history_snapshot();
                            if let Err(e) = this.doc.format_json_document() {
                                this.status_message = Some(e);
                            } else {
                                this.status_message = Some("Formatted JSON".into());
                            }
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        }),
                    ));
                    edit_items.push((
                        "Minify JSON".to_string(),
                        None,
                        Box::new(|this, cx| {
                            this.save_history_snapshot();
                            if let Err(e) = this.doc.minify_json_document() {
                                this.status_message = Some(e);
                            } else {
                                this.status_message = Some("Minified JSON".into());
                            }
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        }),
                    ));
                    edit_items.push((
                        "Copy JSON Path".to_string(),
                        None,
                        Box::new(|this, cx| {
                            let lines: Vec<String> = this.doc.blocks.iter().map(|b| b.title.visible_text()).collect();
                            let path = crate::engine::json::json_path_at(&lines, this.doc.active_block_idx, this.doc.cursor_offset)
                                .unwrap_or_else(|| "$".to_string());
                            cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                            this.status_message = Some(format!("Copied {}", path));
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        }),
                    ));
                }

                (px(56.0), edit_items)
            }
            ActiveMenu::Settings => {
                let theme_str = match self.theme {
                    ThemeMode::Light => "Theme: Light".to_string(),
                    ThemeMode::Dark => "Theme: Dark".to_string(),
                };
                let view_mode_str = match self.view_mode {
                    ViewMode::Compact => "View mode: Compact".to_string(),
                    ViewMode::FullWidth => "View mode: Full width".to_string(),
                };
                let font_str = format!("Font size: {:.0}px", self.source_font_size);
                (
                    px(96.0),
                    vec![
                        (theme_str, None, Box::new(|this, cx| {
                            this.theme = match this.theme {
                                ThemeMode::Light => ThemeMode::Dark,
                                ThemeMode::Dark => ThemeMode::Light,
                            };
                            this.save_app_settings();
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        })),
                        (view_mode_str, None, Box::new(|this, cx| {
                            this.view_mode = match this.view_mode {
                                ViewMode::Compact => ViewMode::FullWidth,
                                ViewMode::FullWidth => ViewMode::Compact,
                            };
                            this.save_app_settings();
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        })),
                        (font_str, None, Box::new(|this, cx| {
                            this.active_modal = ActiveModal::FontSize;
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        })),
                        ("Default File Associations...".to_string(), None, Box::new(|this, cx| {
                            this.default_apps_status = None;
                            this.active_modal = ActiveModal::DefaultApps;
                            this.active_menu = ActiveMenu::None;
                            cx.notify();
                        })),
                        ("Check for Updates".to_string(), None, Box::new(|this, cx| {
                            this.active_menu = ActiveMenu::None;
                            this.trigger_update_check(true, cx);
                        })),
                    ],
                )
            }
            ActiveMenu::None => (px(0.0), Vec::new()),
        }
    }

    pub(crate) fn render_floating_dropdown(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let (offset_left, items) = self.menu_items_for(self.active_menu);

        let top_offset = px(76.0);

        div()
            .id("menu-overlay")
            .absolute()
            .top(top_offset)
            .left_0()
            .right_0()
            .bottom_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.active_menu = ActiveMenu::None;
                cx.notify();
            }))
            .child(
                dropdown_panel(offset_left, px(0.0), px(280.0), &p)
                    .on_mouse_move(|_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .children(items.into_iter().enumerate().map({
                        let menu_selected = self.menu_selected_index;
                        move |(idx, (label, shortcut, action))| {
                            if label == "---" {
                                return menu_divider(
                                    ElementId::NamedInteger("menu-sep".into(), idx as u64),
                                    &p,
                                );
                            }

                            let is_kbd_selected = menu_selected == Some(idx);
                            div()
                                .id(ElementId::NamedInteger("menu-item".into(), idx as u64))
                                .h(px(26.0))
                                .px_2p5()
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .when(is_kbd_selected, |s| s.bg(p.bg_surface))
                                .hover(|s| s.bg(p.bg_surface))
                                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    action(this, cx);
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_main)
                                        .child(label),
                                )
                                .children(shortcut.map(|sc| {
                                    div()
                                        .text_xs()
                                        .text_color(p.text_muted)
                                        .child(sc)
                                }))
                                .into_any_element()
                        }
                    })),
            )
    }

}
