use egui::ColorImage;
use std::path::Path;

pub fn load_icon_for_path(path: &Path) -> Option<ColorImage> {
    #[cfg(target_os = "windows")]
    {
        return windows_impl::load_icon_for_path(path);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        None
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::ColorImage;
    use std::path::Path;

    pub fn load_icon_for_path(path: &Path) -> Option<ColorImage> {
        let rgba = windows_icons::get_icon_by_path(path).ok()?;
        let size = [rgba.width() as usize, rgba.height() as usize];
        let pixels = rgba.into_raw();
        Some(ColorImage::from_rgba_unmultiplied(size, &pixels))
    }
}
