#![windows_subsystem = "windows"]
//! Lightweight, modern Markdown editor built with Rust and GPUI.

use gpui::*;
use ritepad::app::RitepadApp;

fn main() {
    let startup_paths: Vec<std::path::PathBuf> =
        std::env::args_os().skip(1).map(std::path::PathBuf::from).collect();

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
        ritepad::net::install_http_client(cx);
        let bounds = Bounds::centered(None, size(px(1040.0), px(720.0)), cx);
        let _handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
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
                        app
                    })
                },
            )
            .unwrap();

        #[cfg(target_os = "windows")]
        let _ = _handle.update(cx, |_app, window, _cx| {
            ritepad::ui::titlebar::setup_window_icon(window);
        });
    });
}
