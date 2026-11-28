//! Custom minimal GPUI titlebar with window controls, app icon, and always-on-top pinning.

use gpui::prelude::*;
use gpui::*;
use crate::theme::ThemePalette;

#[cfg(target_os = "windows")]
pub fn get_window_hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::HasWindowHandle;
    if let Ok(handle) = <Window as HasWindowHandle>::window_handle(window)
        && let raw_window_handle::RawWindowHandle::Win32(win32_handle) = handle.as_raw()
    {
        Some(win32_handle.hwnd.get())
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
#[allow(clippy::manual_dangling_ptr)]
pub fn setup_window_icon(window: &Window) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static INITIALIZED_HWNDS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    if let Some(hwnd) = get_window_hwnd(window) {
        let map = INITIALIZED_HWNDS.get_or_init(|| Mutex::new(HashSet::new()));
        if let Ok(mut guard) = map.lock()
            && !guard.insert(hwnd)
        {
            return;
        }
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON,
                LR_SHARED, SM_CXICON, SM_CYICON, SM_CXSMICON, SM_CYSMICON, WM_SETICON,
            };

            let hinstance = GetModuleHandleW(std::ptr::null());
            // Use larger icon dimensions (48x48+ for big icon, 24x24+ for small icon)
            // to ensure the favicon looks prominent, crisp, and properly sized on modern Windows taskbars.
            let big_w = GetSystemMetrics(SM_CXICON).max(48);
            let big_h = GetSystemMetrics(SM_CYICON).max(48);
            let icon_big = LoadImageW(
                hinstance,
                1 as *const u16,
                IMAGE_ICON,
                big_w,
                big_h,
                LR_SHARED,
            );
            let sm_w = (GetSystemMetrics(SM_CXSMICON) * 3 / 2).max(24);
            let sm_h = (GetSystemMetrics(SM_CYSMICON) * 3 / 2).max(24);
            let icon_small = LoadImageW(
                hinstance,
                1 as *const u16,
                IMAGE_ICON,
                sm_w,
                sm_h,
                LR_SHARED,
            );
            if !icon_big.is_null() {
                SendMessageW(hwnd as _, WM_SETICON, ICON_BIG as usize, icon_big as isize);
            }
            if !icon_small.is_null() {
                SendMessageW(hwnd as _, WM_SETICON, ICON_SMALL as usize, icon_small as isize);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn setup_window_icon(_window: &Window) {}

#[cfg(target_os = "windows")]
pub fn set_window_always_on_top(window: &Window, pinned: bool) {
    if let Some(hwnd) = get_window_hwnd(window) {
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
            };
            let insert_after = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
            SetWindowPos(hwnd as _, insert_after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_window_always_on_top(_window: &Window, _pinned: bool) {}

#[cfg(target_os = "windows")]
pub fn toggle_maximize_window(window: &mut Window) {
    if window.is_maximized() {
        if let Some(hwnd) = get_window_hwnd(window) {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_RESTORE};
                ShowWindowAsync(hwnd as _, SW_RESTORE);
            }
        } else {
            window.zoom_window();
        }
    } else {
        window.zoom_window();
    }
}

#[cfg(not(target_os = "windows"))]
pub fn toggle_maximize_window(window: &mut Window) {
    window.zoom_window();
}

const PIN_SVG_OUTLINED: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><path d="M554.62 781.53A51.69 51.69 0 0 1 518 766.31L274.67 523a52.08 52.08 0 0 1 8.93-80.73c57.57-36.75 116-22.37 171.53-1L594.56 301.9l5.07-60.51a36.51 36.51 0 0 1 62.21-22.78l160.53 160.53a36.52 36.52 0 0 1-22.78 62.21l-60.51 5.07-139.43 139.42c21.4 55.52 35.78 114-1 171.54a52.24 52.24 0 0 1-44.07 24.15zM360.55 464.7a94.71 94.71 0 0 0-52.74 15.52 7.14 7.14 0 0 0-3.32 5.31 6.77 6.77 0 0 0 2 5.67l243.29 243.29a6.77 6.77 0 0 0 5.67 2 7.11 7.11 0 0 0 5.3-3.32c25.79-40.39 17-81.89-8.31-144.34a22.47 22.47 0 0 1 4.94-24.35l150.15-150.15A44.05 44.05 0 0 1 735 401.6l42.62-3.6-134.68-134.64-3.57 42.64a44 44 0 0 1-12.72 27.42L476.5 483.6a22.49 22.49 0 0 1-24.35 4.94c-36.32-14.7-65.55-23.84-91.6-23.84z" fill="currentColor"/><path d="M242 821.49a22.5 22.5 0 0 1-15.91-38.41l170.22-170.24a22.5 22.5 0 1 1 31.82 31.82L257.9 814.9a22.44 22.44 0 0 1-15.9 6.59z" fill="currentColor"/></svg>"#;

const PIN_SVG_FILLED: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><path d="M554.62 781.53A51.69 51.69 0 0 1 518 766.31L274.67 523a52.08 52.08 0 0 1 8.93-80.73c57.57-36.75 116-22.37 171.53-1L594.56 301.9l5.07-60.51a36.51 36.51 0 0 1 62.21-22.78l160.53 160.53a36.52 36.52 0 0 1-22.78 62.21l-60.51 5.07-139.43 139.42c21.4 55.52 35.78 114-1 171.54a52.24 52.24 0 0 1-44.07 24.15z" fill="currentColor"/><path d="M242 821.49a22.5 22.5 0 0 1-15.91-38.41l170.22-170.24a22.5 22.5 0 1 1 31.82 31.82L257.9 814.9a22.44 22.44 0 0 1-15.9 6.59z" fill="currentColor"/></svg>"#;

const MAXIMIZE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M2 4.5A2.5 2.5 0 0 1 4.5 2h7A2.5 2.5 0 0 1 14 4.5v7a2.5 2.5 0 0 1-2.5 2.5h-7A2.5 2.5 0 0 1 2 11.5zM4.5 3A1.5 1.5 0 0 0 3 4.5v7A1.5 1.5 0 0 0 4.5 13h7a1.5 1.5 0 0 0 1.5-1.5v-7A1.5 1.5 0 0 0 11.5 3z"/></svg>"#;

const RESTORE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M5.085 4A1.5 1.5 0 0 1 6.5 3H10a3 3 0 0 1 3 3v3.5a1.5 1.5 0 0 1-1 1.415V6a2 2 0 0 0-2-2zM4.5 5h5A1.5 1.5 0 0 1 11 6.5v5A1.5 1.5 0 0 1 9.5 13h-5A1.5 1.5 0 0 1 3 11.5v-5A1.5 1.5 0 0 1 4.5 5m0 1a.5.5 0 0 0-.5.5v5a.5.5 0 0 0 .5.5h5a.5.5 0 0 0 .5-.5v-5a.5.5 0 0 0-.5-.5z"/></svg>"#;

/// Renders the minimal custom titlebar containing tabs and window controls.
#[allow(clippy::too_many_arguments)]
pub fn render_custom_titlebar<V: 'static>(
    tabs_element: AnyElement,
    is_pinned: bool,
    _is_pin_hovered: bool,
    is_maximized: bool,
    _is_dark: bool,
    palette: &ThemePalette,
    cx: &mut Context<V>,
    on_toggle_pin: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static + Clone,
    on_pin_hover: impl Fn(&mut V, bool, &mut Context<V>) + 'static + Clone,
    on_minimize: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static + Clone,
    on_maximize: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static + Clone,
    on_close: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let pin_color = if is_pinned {
        palette.text_main // Filled with theme main color (pure black in light mode, pure white in dark mode)
    } else {
        palette.text_muted
    };

    let pin_svg_data = if is_pinned {
        PIN_SVG_FILLED.as_bytes()
    } else {
        PIN_SVG_OUTLINED.as_bytes()
    };

    let pin_icon = svg()
        .data(pin_svg_data)
        .w(px(18.0))
        .h(px(18.0))
        .text_color(pin_color);

    // Minimize icon: horizontal dash
    let min_icon = div()
        .w(px(10.0))
        .h(px(1.2))
        .bg(palette.text_main);

    // Maximize / Restore icon
    let max_icon = if is_maximized {
        svg()
            .data(RESTORE_SVG.as_bytes())
            .size(px(11.0))
            .text_color(palette.text_main)
            .into_any_element()
    } else {
        svg()
            .data(MAXIMIZE_SVG.as_bytes())
            .size(px(11.0))
            .text_color(palette.text_main)
            .into_any_element()
    };

    // Close icon: minimal cross
    let close_icon = div()
        .text_size(px(12.0))
        .font_weight(FontWeight::LIGHT)
        .text_color(palette.text_main)
        .child("✕");

    let button_h = px(38.0);
    let button_w = px(44.0);
    let pin_btn_w = px(40.0);

    div()
        .id("custom-titlebar")
        .h(px(38.0))
        .w_full()
        .when(cfg!(target_os = "macos"), |el| el.pl(px(72.0)))
        .flex()
        .items_center()
        .justify_between()
        .bg(palette.bg_surface) // Titlebar gets the active tab color (interchanged!)
        // Left: Embedded Tabs Strip (shrinks and scrolls cleanly without hiding controls)
        .child(
            div()
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .overflow_hidden()
                .h_full()
                .flex()
                .items_end()
                .child(tabs_element),
        )
        // Center: Drag Area between tabs and window controls
        .child({
            let drag_area = div()
                .id("titlebar-drag-area")
                .h_full()
                .flex_1()
                .min_w(px(28.0))
                .window_control_area(WindowControlArea::Drag);
            if cfg!(any(target_os = "linux", target_os = "freebsd")) {
                drag_area
                    .on_mouse_down(MouseButton::Left, |event, window, cx| {
                        if event.click_count >= 2 {
                            toggle_maximize_window(window);
                        } else {
                            window.start_window_move();
                        }
                        cx.stop_propagation();
                    })
                    .on_click(|event, window, _cx| {
                        if event.is_right_click() {
                            window.show_window_menu(event.position());
                        }
                    })
            } else {
                drag_area
            }
        })
        // Right: Window controls (Pin, Min, Max, Close)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .h_full()
                // Pin button
                .child(
                    div()
                        .id("titlebar-pin-btn")
                        .w(pin_btn_w)
                        .h(button_h)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.bg_toolbar))
                        .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                            on_pin_hover(this, *hovered, cx);
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_toggle_pin(this, window, cx);
                        }))
                        .child(pin_icon),
                )
                // Minimize button
                .child(
                    div()
                        .id("titlebar-min-btn")
                        .w(button_w)
                        .h(button_h)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.bg_toolbar))
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_minimize(this, window, cx);
                        }))
                        .child(min_icon),
                )
                // Maximize / Restore button
                .child(
                    div()
                        .id("titlebar-max-btn")
                        .w(button_w)
                        .h(button_h)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.bg_toolbar))
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_maximize(this, window, cx);
                        }))
                        .child(max_icon),
                )
                // Close button
                .child(
                    div()
                        .id("titlebar-close-btn")
                        .w(button_w)
                        .h(button_h)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0xe81123ff)).text_color(rgba(0xffffffff)))
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            if event.standard_click() {
                                on_close(this, window, cx);
                            }
                        }))
                        .child(close_icon),
                ),
        )
        .into_any_element()
}
