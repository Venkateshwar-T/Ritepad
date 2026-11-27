//! Auto-updater UI overlays (non-blocking Standard banner/toast & non-closable Blocking modal)
//! and async task orchestration on [`RitepadApp`].

use std::sync::mpsc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::*;

use crate::app::state::{RitepadApp, CLOSE_ICON_SVG};
use crate::theme::ThemePalette;
use crate::ui::components::modal::{modal_backdrop, modal_panel};
use crate::updater::config::{
    BlockingUiStyle, StandardCopyMode, StandardUiStyle, UPDATE_CONFIG,
};
use crate::updater::{
    check_for_updates, download_and_verify_update, launch_installer_and_prepare_exit,
    DownloadProgress, ReleaseCheckOutcome, UpdatePriority, UpdaterUiState,
};

enum DownloadChannelEvent {
    Progress(DownloadProgress),
    Finished(Result<std::path::PathBuf, String>),
}

impl RitepadApp {
    /// Launches an asynchronous release check on a background OS thread without blocking startup.
    pub(crate) fn trigger_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(
            self.updater_state,
            UpdaterUiState::Checking
                | UpdaterUiState::Downloading { .. }
                | UpdaterUiState::Verifying(_)
        ) {
            return;
        }

        self.updater_manual_check = manual;
        self.updater_banner_epoch = self.updater_banner_epoch.wrapping_add(1);
        self._updater_dismiss_task = None;
        if manual {
            self.updater_state = UpdaterUiState::Checking;
            cx.notify();
        }

        let current_version = env!("CARGO_PKG_VERSION");
        let task = cx.spawn(async move |this: WeakEntity<RitepadApp>, cx: &mut AsyncApp| {
            // Delay automatic startup checks slightly so first window paint stays instantaneous.
            if !manual {
                cx.background_executor()
                    .timer(Duration::from_millis(1200))
                    .await;
            }

            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let outcome = check_for_updates(current_version);
                let _ = tx.send(outcome);
            });

            let result = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(60))
                            .await;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        break Err("Unable to check for updates right now.".to_string());
                    }
                }
            };

            let _ = this.update(cx, |this: &mut RitepadApp, cx: &mut Context<RitepadApp>| {
                match result {
                    Ok(ReleaseCheckOutcome::UpdateAvailable(pending)) => {
                        let dismissed_same = matches!(
                            &this.updater_state,
                            UpdaterUiState::DismissedStandard { version }
                                if !manual
                                    && pending.priority == UpdatePriority::Standard
                                    && version == &pending.version
                        );
                        if !dismissed_same {
                            if pending.priority == UpdatePriority::Blocking {
                                this.active_menu = crate::ui::chrome::ActiveMenu::None;
                                this.search_state.is_open = false;
                            }
                            this.updater_state = UpdaterUiState::Available(pending);
                            cx.notify();
                        }
                    }
                    Ok(ReleaseCheckOutcome::UpToDate) => {
                        if manual {
                            this.updater_state = UpdaterUiState::UpToDateNotice;
                            this.schedule_banner_auto_dismiss(Duration::from_secs(4), cx);
                            cx.notify();
                        } else if matches!(this.updater_state, UpdaterUiState::Checking) {
                            this.updater_state = UpdaterUiState::Idle;
                        }
                    }
                    Err(err_msg) => {
                        if manual {
                            this.updater_state = UpdaterUiState::Failed {
                                update: None,
                                message: err_msg,
                            };
                            this.schedule_banner_auto_dismiss(Duration::from_secs(5), cx);
                            cx.notify();
                        } else if matches!(this.updater_state, UpdaterUiState::Checking) {
                            this.updater_state = UpdaterUiState::Idle;
                        }
                    }
                }
            });
        });

        self._updater_task = Some(task);
    }

    /// Starts downloading, verifying, and silently launching the staged update installer.
    pub(crate) fn start_update_download(&mut self, cx: &mut Context<Self>) {
        let pending = match &self.updater_state {
            UpdaterUiState::Available(u) => u.clone(),
            UpdaterUiState::Failed { update: Some(u), .. } => u.clone(),
            _ => return,
        };

        self.updater_state = UpdaterUiState::Downloading {
            update: pending.clone(),
            downloaded: 0,
            total: pending.expected_size,
            percent: 0,
        };
        cx.notify();

        let pending_for_thread = pending.clone();
        let task = cx.spawn(async move |this: WeakEntity<RitepadApp>, cx: &mut AsyncApp| {
            let (tx, rx) = mpsc::channel::<DownloadChannelEvent>();
            std::thread::spawn(move || {
                let res = download_and_verify_update(&pending_for_thread, |ev| {
                    let _ = tx.send(DownloadChannelEvent::Progress(ev));
                });
                let _ = tx.send(DownloadChannelEvent::Finished(res));
            });

            loop {
                let mut latest_progress: Option<DownloadProgress> = None;
                let mut finished: Option<Result<std::path::PathBuf, String>> = None;

                while let Ok(ev) = rx.try_recv() {
                    match ev {
                        DownloadChannelEvent::Progress(p) => latest_progress = Some(p),
                        DownloadChannelEvent::Finished(res) => {
                            finished = Some(res);
                            break;
                        }
                    }
                }

                if let Some(progress) = latest_progress {
                    let pending_snapshot = pending.clone();
                    let still_alive = this
                        .update(cx, |this: &mut RitepadApp, cx: &mut Context<RitepadApp>| {
                            match progress {
                                DownloadProgress::Starting => {}
                                DownloadProgress::Progress {
                                    downloaded,
                                    total,
                                    percent,
                                } => {
                                    this.updater_state = UpdaterUiState::Downloading {
                                        update: pending_snapshot,
                                        downloaded,
                                        total,
                                        percent,
                                    };
                                    cx.notify();
                                }
                                DownloadProgress::Verifying => {
                                    this.updater_state =
                                        UpdaterUiState::Verifying(pending_snapshot);
                                    cx.notify();
                                }
                                DownloadProgress::ReadyToInstall(_) => {}
                            }
                        })
                        .is_ok();
                    if !still_alive {
                        break;
                    }
                }

                if let Some(done_res) = finished {
                    let pending_snapshot = pending.clone();
                    let _ = this.update(cx, |this: &mut RitepadApp, cx: &mut Context<RitepadApp>| {
                        match done_res {
                            Ok(staged_path) => match launch_installer_and_prepare_exit(&staged_path) {
                                Ok(()) => std::process::exit(0),
                                Err(msg) => {
                                    this.updater_state = UpdaterUiState::Failed {
                                        update: Some(pending_snapshot),
                                        message: msg,
                                    };
                                    cx.notify();
                                }
                            },
                            Err(msg) => {
                                let is_standard = pending_snapshot.priority == UpdatePriority::Standard;
                                this.updater_state = UpdaterUiState::Failed {
                                    update: Some(pending_snapshot),
                                    message: msg,
                                };
                                if is_standard {
                                    this.schedule_banner_auto_dismiss(Duration::from_secs(5), cx);
                                }
                                cx.notify();
                            }
                        }
                    });
                    break;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
            }
        });

        self._updater_task = Some(task);
    }

    /// Schedules an automatic dismissal for transient standard banners, guarded by a generation epoch.
    pub(crate) fn schedule_banner_auto_dismiss(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.updater_banner_epoch = self.updater_banner_epoch.wrapping_add(1);
        let expected_epoch = self.updater_banner_epoch;
        let task = cx.spawn(async move |this: WeakEntity<RitepadApp>, cx: &mut AsyncApp| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this: &mut RitepadApp, cx: &mut Context<RitepadApp>| {
                if this.updater_banner_epoch == expected_epoch
                    && !this.updater_state.is_blocking_modal()
                {
                    this.dismiss_standard_update_banner(cx);
                }
            });
        });
        self._updater_dismiss_task = Some(task);
    }

    /// Dismisses a standard (non-blocking) update notification. Blocking updates cannot be dismissed.
    pub(crate) fn dismiss_standard_update_banner(&mut self, cx: &mut Context<Self>) {
        if self.updater_state.is_blocking_modal() {
            return;
        }
        self.updater_banner_epoch = self.updater_banner_epoch.wrapping_add(1);
        self._updater_dismiss_task = None;
        match &self.updater_state {
            UpdaterUiState::Available(u) => {
                self.updater_state = UpdaterUiState::DismissedStandard {
                    version: u.version.clone(),
                };
            }
            UpdaterUiState::Failed {
                update: Some(u), ..
            } => {
                self.updater_state = UpdaterUiState::DismissedStandard {
                    version: u.version.clone(),
                };
            }
            UpdaterUiState::UpToDateNotice | UpdaterUiState::Failed { update: None, .. } => {
                self.updater_state = UpdaterUiState::Idle;
            }
            _ => {}
        }
        cx.notify();
    }

    /// Renders the non-blocking top banner / toast for standard releases and manual check notices.
    pub(crate) fn render_standard_update_banner(
        &self,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut action_btn: Option<&'static str> = None;
        let mut progress_pct: Option<u8> = None;
        let mut can_dismiss = true;
        let mut is_error = false;

        let headline = match &self.updater_state {
            UpdaterUiState::Checking if self.updater_manual_check => {
                can_dismiss = false;
                "Checking for updates...".to_string()
            }
            UpdaterUiState::Available(u) if u.priority == UpdatePriority::Standard => {
                action_btn = Some(UPDATE_CONFIG.copy.update_button_label);
                match UPDATE_CONFIG.standard_copy_mode {
                    StandardCopyMode::Simple => {
                        format!("{} (v{})", UPDATE_CONFIG.copy.simple_banner_text, u.version)
                    }
                    StandardCopyMode::Value => {
                        let summary = u
                            .release_notes
                            .as_deref()
                            .and_then(|notes| notes.lines().find(|l| !l.trim().is_empty()))
                            .map(|l| l.trim().trim_start_matches('#').trim())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(UPDATE_CONFIG.copy.value_fallback_text);
                        format!("{}: {summary}", UPDATE_CONFIG.copy.standard_headline(&u.version))
                    }
                }
            }
            UpdaterUiState::Downloading {
                update, percent, ..
            } if update.priority == UpdatePriority::Standard => {
                progress_pct = Some(*percent);
                can_dismiss = false;
                UPDATE_CONFIG.copy.downloading_label(&update.version, *percent)
            }
            UpdaterUiState::Verifying(update) if update.priority == UpdatePriority::Standard => {
                progress_pct = Some(100);
                can_dismiss = false;
                format!("Verifying v{}...", update.version)
            }
            UpdaterUiState::Failed { update, message }
                if update
                    .as_ref()
                    .is_none_or(|u| u.priority == UpdatePriority::Standard) =>
            {
                is_error = true;
                if update.is_some() {
                    action_btn = Some(UPDATE_CONFIG.copy.retry_button_label);
                }
                message.clone()
            }
            UpdaterUiState::UpToDateNotice => {
                format!("Ritepad v{} is up to date.", env!("CARGO_PKG_VERSION"))
            }
            _ => return div().into_any_element(),
        };

        let border_col = if is_error { p.status_error } else { p.border };
        let row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3p5()
            .py_1p5()
            .bg(p.bg_sheet)
            .border_b_1()
            .border_color(border_col)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_error { p.status_error } else { p.text_main })
                            .child(headline),
                    )
                    .when_some(progress_pct, |el, pct| {
                        el.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(p.bg_surface)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_main)
                                .child(format!("{pct}%")),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when_some(action_btn, |el, label| {
                        el.child(
                            div()
                                .id("update-banner-action-btn")
                                .px_2p5()
                                .py_1()
                                .rounded_sm()
                                .bg(p.active_pill)
                                .text_color(p.text_on_active_pill)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .hover(|h| h.opacity(0.9))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_update_download(cx);
                                }))
                                .child(label),
                        )
                    })
                    .when(can_dismiss, |el| {
                        el.child(
                            div()
                                .id("update-banner-dismiss-btn")
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|h| h.bg(p.bg_surface))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dismiss_standard_update_banner(cx);
                                }))
                                .child(
                                    svg()
                                        .path(CLOSE_ICON_SVG)
                                        .size(px(12.0))
                                        .text_color(p.text_muted),
                                ),
                        )
                    }),
            );

        let wrapped = div()
            .w_full()
            .flex()
            .flex_col()
            .child(row)
            .when_some(progress_pct, |el, pct| {
                el.child(
                    div()
                        .w_full()
                        .h(px(2.0))
                        .bg(p.bg_surface)
                        .child(div().h_full().w(relative(pct as f32 / 100.0)).bg(p.caret)),
                )
            });

        match UPDATE_CONFIG.standard_ui_style {
            StandardUiStyle::Toast => div()
                .id("update-toast-host")
                .absolute()
                .top(px(44.0))
                .right(px(16.0))
                .w(px(380.0))
                .rounded_md()
                .border_1()
                .border_color(border_col)
                .shadow_md()
                .overflow_hidden()
                .child(wrapped)
                .into_any_element(),
            StandardUiStyle::Banner | StandardUiStyle::Modal => wrapped.into_any_element(),
        }
    }

    /// Renders the mandatory, non-closable blocking modal over an occluded backdrop.
    pub(crate) fn render_blocking_update_modal(
        &self,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if !self.updater_state.is_blocking_modal() {
            return div().into_any_element();
        }

        let (version, status_text, progress_pct, error_msg, can_trigger_download) =
            match &self.updater_state {
                UpdaterUiState::Available(u) => (u.version.clone(), None, None, None, true),
                UpdaterUiState::Downloading {
                    update, percent, ..
                } => (
                    update.version.clone(),
                    Some(UPDATE_CONFIG.copy.downloading_label(&update.version, *percent)),
                    Some(*percent),
                    None,
                    false,
                ),
                UpdaterUiState::Verifying(update) => (
                    update.version.clone(),
                    Some(format!("Verifying v{}...", update.version)),
                    Some(100),
                    None,
                    false,
                ),
                UpdaterUiState::Failed {
                    update: Some(u),
                    message,
                } => (u.version.clone(), None, None, Some(message.clone()), true),
                _ => return div().into_any_element(),
            };

        let max_w = match UPDATE_CONFIG.blocking_ui_style {
            BlockingUiStyle::Modal => px(420.0),
            BlockingUiStyle::FullPage => px(480.0),
        };

        let btn_label = if error_msg.is_some() {
            UPDATE_CONFIG.copy.retry_button_label
        } else {
            UPDATE_CONFIG.copy.update_now_button_label
        };

        let panel = modal_panel("blocking-update-modal", max_w, p)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_main)
                            .child(UPDATE_CONFIG.copy.blocking_headline),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .bg(p.bg_surface)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child(format!("v{version}")),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(p.text_muted)
                    .child(UPDATE_CONFIG.copy.blocking_body),
            )
            .when_some(error_msg, |el, msg| {
                el.child(
                    div()
                        .p_2()
                        .rounded_sm()
                        .bg(p.bg_surface)
                        .border_1()
                        .border_color(p.status_error)
                        .text_xs()
                        .text_color(p.status_error)
                        .child(msg),
                )
            })
            .when_some(status_text, |el, label| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .text_color(p.text_main)
                                .child(label)
                                .when_some(progress_pct, |row, pct| {
                                    row.child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!("{pct}%")),
                                    )
                                }),
                        )
                        .when_some(progress_pct, |col, pct| {
                            col.child(
                                div()
                                    .w_full()
                                    .h(px(6.0))
                                    .rounded_full()
                                    .overflow_hidden()
                                    .bg(p.bg_surface)
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .w(relative(pct as f32 / 100.0))
                                            .bg(p.active_pill),
                                    ),
                            )
                        }),
                )
            })
            .when(can_trigger_download, |el| {
                el.child(
                    div()
                        .pt_2()
                        .flex()
                        .justify_end()
                        .child(
                            div()
                                .id("blocking-update-install-btn")
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .bg(p.active_pill)
                                .text_color(p.text_on_active_pill)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .hover(|h| h.opacity(0.9))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_update_download(cx);
                                }))
                                .child(btn_label),
                        ),
                )
            });

        modal_backdrop(panel.into_any_element()).into_any_element()
    }
}
