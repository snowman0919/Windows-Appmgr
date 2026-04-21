use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use image::ImageEncoder;

fn main() {
    println!("cargo:rerun-if-changed=icon/icons8-mac-folder-color-96.png");

    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let icon_path = match generate_windows_icon() {
        Ok(path) => path,
        Err(err) => {
            println!("cargo:warning=Failed to generate Windows icon resource: {err}");
            return;
        }
    };

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(icon_path.to_string_lossy().as_ref());
    resource.set("ProductName", "Desktop Organizer");
    resource.set("FileDescription", "Desktop Organizer");
    resource.set("OriginalFilename", "appmgr.exe");

    if let Err(err) = resource.compile() {
        println!("cargo:warning=Failed to compile Windows resources: {err}");
    }
}

fn generate_windows_icon() -> Result<PathBuf, String> {
    let out_dir = env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| "OUT_DIR is not set".to_owned())?;
    let icon_path = out_dir.join("appmgr.ico");
    let source_path = Path::new("icon").join("icons8-mac-folder-color-96.png");
    let image = image::open(&source_path)
        .map_err(|err| format!("failed to read {}: {err}", source_path.display()))?;

    let rgba = image.to_rgba8();
    let mut encoded = Vec::new();
    image::codecs::ico::IcoEncoder::new(&mut encoded)
        .write_image(
            &rgba,
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|err| format!("failed to encode ico: {err}"))?;

    fs::write(&icon_path, encoded)
        .map_err(|err| format!("failed to write {}: {err}", icon_path.display()))?;
    Ok(icon_path)
}
