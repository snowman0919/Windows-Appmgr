pub fn current_cursor_screen_pos() -> Option<egui::Pos2> {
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
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        Some(egui::pos2(point.x as f32 / scale, point.y as f32 / scale))
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}
