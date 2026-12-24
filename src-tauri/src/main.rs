// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use portside_core::History;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow, WindowEvent};

/// When the window last hid itself because it lost focus. Clicking the tray
/// icon takes focus first, and that click must not reopen the window.
#[derive(Default)]
struct BlurHidden(Mutex<Option<Instant>>);

fn show(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

/// Centres the window on the click, below a top bar or above a bottom taskbar.
fn place_at(window: &WebviewWindow, click: PhysicalPosition<f64>) {
    let (Ok(size), Ok(Some(monitor))) = (
        window.outer_size(),
        window.app_handle().monitor_from_point(click.x, click.y),
    ) else {
        return;
    };
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let left = f64::from(monitor.position().x);
    let top = f64::from(monitor.position().y);
    let right = left + f64::from(monitor.size().width);
    let x = (click.x - width / 2.0).min(right - width).max(left);
    let in_top_half = click.y < top + f64::from(monitor.size().height) / 2.0;
    let y = if in_top_half {
        click.y
    } else {
        click.y - height
    };
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

fn toggle(app: &AppHandle, click: PhysicalPosition<f64>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let just_hidden = app
        .state::<BlurHidden>()
        .0
        .lock()
        .ok()
        .and_then(|at| *at)
        .is_some_and(|at| at.elapsed() < Duration::from_millis(300));
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else if !just_hidden {
        place_at(&window, click);
        show(&window);
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Mutex::new(History::default()))
        .manage(BlurHidden::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_servers,
            commands::open_server,
            commands::stop_server,
            commands::restart_server
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let open = MenuItem::with_id(app, "show", "Show Portside", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Portside")
                .menu(&Menu::with_items(app, &[&open, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            show(&window);
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                // Linux delivers no click events; its menu is the way in.
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        position,
                        ..
                    } = event
                    {
                        toggle(tray.app_handle(), position);
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(false) if !cfg!(target_os = "linux") => {
                if let Ok(mut at) = window.state::<BlurHidden>().0.lock() {
                    *at = Some(Instant::now());
                }
                let _ = window.hide();
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("could not start Portside");
}
