#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod actions;
mod app;
mod diagnostics;
mod model;
mod scanner;
mod services;
mod storage;
mod hotkey;
mod ui;
mod watcher;
mod tray_integration;

use app::{DesktopOrganizerApp, StartupIntent};

fn main() -> eframe::Result<()> {
    let log_path = diagnostics::init();
    let startup_intent = parse_startup_intent();
    diagnostics::log_info(&format!(
        "Application starting. launcher={}, portal={}, category={}",
        startup_intent.open_launcher,
        startup_intent.portal_mode,
        startup_intent
            .category_id
            .as_deref()
            .unwrap_or("<none>")
    ));
    let options = eframe::NativeOptions {
        viewport: build_root_viewport(&startup_intent),
        ..Default::default()
    };

    let result = eframe::run_native(
        "Desktop Organizer",
        options,
        Box::new(move |cc| Ok(Box::new(DesktopOrganizerApp::new(cc, startup_intent.clone())))),
    );

    if let Err(err) = &result {
        let message = format!(
            "Failed to start Desktop Organizer: {err}\n\nLog: {}",
            log_path.display()
        );
        diagnostics::log_error(&message);
        diagnostics::show_fatal_message("Desktop Organizer failed to start", &message);
    } else {
        diagnostics::log_info("Application exited normally");
    }

    result
}

fn build_root_viewport(startup_intent: &StartupIntent) -> egui::ViewportBuilder {
    if startup_intent.portal_mode {
        let size = egui::vec2(360.0, 320.0);
        let mut viewport = egui::ViewportBuilder::default()
            .with_title("Desktop Organizer Portal")
            .with_inner_size(size)
            .with_min_inner_size(size)
            .with_max_inner_size(size)
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top();

        if let Some(cursor_pos) = current_cursor_screen_pos() {
            let top_left = egui::pos2(
                (cursor_pos.x - size.x * 0.5).max(0.0),
                (cursor_pos.y - size.y * 0.5).max(0.0),
            );
            viewport = viewport.with_position(top_left);
        }

        return viewport;
    }

    egui::ViewportBuilder::default()
        .with_title("Desktop Organizer")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([960.0, 640.0])
}

fn parse_startup_intent() -> StartupIntent {
    let mut intent = StartupIntent::default();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--launcher" => {
                intent.open_launcher = true;
            }
            "--portal" => {
                intent.portal_mode = true;
                intent.open_launcher = true;
            }
            "--category" => {
                if let Some(category_id) = args.next() {
                    intent.category_id = Some(category_id);
                }
            }
            _ => {}
        }
    }

    if intent.category_id.is_some() {
        intent.open_launcher = true;
    }

    intent
}

fn current_cursor_screen_pos() -> Option<egui::Pos2> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::HiDpi::GetDpiForSystem;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut point = POINT::default();
        unsafe {
            GetCursorPos(&mut point).ok()?;
        }
        let scale = unsafe { GetDpiForSystem() } as f32 / 96.0;
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        Some(egui::pos2(point.x as f32 / scale, point.y as f32 / scale))
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}
