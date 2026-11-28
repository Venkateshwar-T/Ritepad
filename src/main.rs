#![windows_subsystem = "windows"]
//! Lightweight, modern Markdown editor built with Rust and GPUI.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::*;
use ritepad::app::settings::{load_settings, resolve_initial_window_bounds};
use ritepad::app::RitepadApp;

fn main() {
    let startup_paths: Vec<std::path::PathBuf> =
        std::env::args_os().skip(1).map(std::path::PathBuf::from).collect();

    let queued_urls: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let queued_urls_for_cb = queued_urls.clone();

    let application = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    application.on_open_urls(move |urls| {
        queued_urls_for_cb.borrow_mut().extend(urls);
    });
    application.run(move |cx: &mut App| {
            ritepad::net::install_http_client(cx);
            let initial_settings = load_settings();
            let initial_bounds = resolve_initial_window_bounds(&initial_settings, cx);
            let initial_pinned = initial_settings.is_pinned;

            let queued_for_open = queued_urls.clone();
            let handle = cx
                .open_window(
                    WindowOptions {
                        window_bounds: Some(initial_bounds),
                        titlebar: Some(TitlebarOptions {
                            title: Some("Ritepad".into()),
                            appears_transparent: true,
                            traffic_light_position: None,
                        }),
                        window_background: WindowBackgroundAppearance::Opaque,
                        ..Default::default()
                    },
                    |_, cx| {
                        cx.new(|cx| {
                            let mut app = RitepadApp::new(cx);
                            for path in startup_paths {
                                app.open_path_on_startup(path, cx);
                            }
                            for url in queued_for_open.borrow_mut().drain(..) {
                                app.open_url_or_path(&url, cx);
                            }
                            app
                        })
                    },
                )
                .unwrap();

            // Poll queued OS `on_open_urls` events so Finder "Open With" also works after launch.
            let weak_poll = handle.entity(cx).ok().map(|e| e.downgrade());
            let queued_for_poll = queued_urls.clone();
            if let Some(weak_app) = weak_poll {
                cx.spawn(async move |cx: &mut AsyncApp| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(200))
                            .await;
                        let pending: Vec<String> = {
                            let mut q = queued_for_poll.borrow_mut();
                            if q.is_empty() {
                                continue;
                            }
                            q.drain(..).collect()
                        };
                        let alive = weak_app
                            .update(cx, |app, cx| {
                                for url in pending {
                                    app.open_url_or_path(&url, cx);
                                }
                            })
                            .is_ok();
                        if !alive {
                            break;
                        }
                    }
                })
                .detach();
            }

            let _ = handle.update(cx, |_app, window, _cx| {
                #[cfg(target_os = "windows")]
                ritepad::ui::titlebar::setup_window_icon(window);
                if initial_pinned {
                    ritepad::ui::titlebar::set_window_always_on_top(window, true);
                }
            });
        });
}
