use crate::model::{DesktopEntry, EntryMetadata};
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
use crate::storage;

#[cfg(not(target_os = "windows"))]
use std::fs;

pub fn open_entry(entry: &DesktopEntry, _metadata: &EntryMetadata) -> Result<(), String> {
    let result = if let Some(url) = &entry.target_url {
        open::that(url)
    } else {
        open::that(&entry.path)
    };

    result
        .map(|_| ())
        .map_err(|err| format!("Failed to open {}: {err}", entry.path.display()))
}

pub fn open_file_location(entry: &DesktopEntry) -> Result<(), String> {
    let parent = entry
        .path
        .parent()
        .ok_or_else(|| format!("No parent directory for {}", entry.path.display()))?;
    open::that(parent)
        .map(|_| ())
        .map_err(|err| format!("Failed to open folder {}: {err}", parent.display()))
}

pub fn set_entry_hidden_on_disk(entry: &DesktopEntry, hidden: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return set_hidden_attribute_windows(&entry.path, hidden);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (entry, hidden);
        Ok(())
    }
}

pub fn create_category_desktop_portal(
    category_name: &str,
    category_id: &str,
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
    icon_path: Option<&str>,
) -> Result<PathBuf, String> {
    let desktop = desktop_dir().ok_or_else(|| "Desktop path is unavailable".to_owned())?;
    let file_stem = sanitize_portal_name(category_name);

    #[cfg(target_os = "windows")]
    {
        let portal_path = desktop.join(format!("{file_stem}.lnk"));
        create_windows_shortcut(
            &portal_path,
            ShortcutSpec {
                category_id: Some(category_id.to_owned()),
                description: format!(
                    "Open the {category_name} workspace folder in Desktop Organizer"
                ),
                arguments: format!("--portal --category \"{}\"", category_id.replace('"', "")),
                icon_path: icon_path.map(ToOwned::to_owned),
            },
        )?;
        return Ok(portal_path);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let portal_path = desktop.join(format!("{file_stem}.cmd"));
        create_script_portal(&portal_path, category_id)?;
        Ok(portal_path)
    }
}

pub fn set_launch_at_sign_in(enabled: bool) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        let startup_dir =
            startup_programs_dir().ok_or_else(|| "Startup folder is unavailable".to_owned())?;
        let shortcut_path = startup_dir.join("Desktop Organizer.lnk");

        if enabled {
            create_windows_shortcut(
                &shortcut_path,
                ShortcutSpec {
                    category_id: None,
                    description: "Start Desktop Organizer in the background".to_owned(),
                    arguments: "--background".to_owned(),
                    icon_path: None,
                },
            )?;
            return Ok(Some(shortcut_path));
        }

        if shortcut_path.exists() {
            std::fs::remove_file(&shortcut_path).map_err(|err| {
                format!(
                    "Failed to remove startup shortcut {}: {err}",
                    shortcut_path.display()
                )
            })?;
        }

        Ok(Some(shortcut_path))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
        Ok(None)
    }
}

fn desktop_dir() -> Option<PathBuf> {
    directories::UserDirs::new()
        .map(|dirs| dirs.desktop_dir().unwrap_or(dirs.home_dir()).to_path_buf())
}

fn sanitize_portal_name(category_name: &str) -> String {
    let mut output = String::from("Workspace ");
    for ch in category_name.chars() {
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            output.push('-');
        } else {
            output.push(ch);
        }
    }

    let trimmed = output.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() {
        "Workspace Folder".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(not(target_os = "windows"))]
fn create_script_portal(portal_path: &Path, category_id: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| format!("Failed to resolve current exe: {err}"))?;
    let script = format!(
        "@echo off\r\n\"{}\" --portal --category \"{}\"\r\n",
        exe.display(),
        category_id.replace('"', "")
    );
    fs::write(portal_path, script)
        .map_err(|err| format!("Failed to write desktop portal {}: {err}", portal_path.display()))
}

#[cfg(target_os = "windows")]
struct ShortcutSpec {
    category_id: Option<String>,
    description: String,
    arguments: String,
    icon_path: Option<String>,
}

#[cfg(target_os = "windows")]
fn create_windows_shortcut(portal_path: &Path, spec: ShortcutSpec) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    struct Apartment;

    impl Apartment {
        fn init() -> Result<Self, String> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                    .ok()
                    .map_err(|err| format!("Failed to initialize COM for desktop portal: {err}"))?;
            }
            Ok(Self)
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }

    fn to_wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let _apartment = Apartment::init()?;
    let exe = std::env::current_exe().map_err(|err| format!("Failed to resolve current exe: {err}"))?;
    let shell_link: IShellLinkW = unsafe {
        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|err| format!("Failed to create shell link: {err}"))?
    };
    let persist_file: IPersistFile = shell_link
        .cast()
        .map_err(|err| format!("Failed to cast shell link: {err}"))?;

    let exe_wide = to_wide(exe.as_os_str());
    let portal_wide = to_wide(portal_path.as_os_str());
    let arguments_wide = to_wide(OsStr::new(&spec.arguments));
    let description_wide = to_wide(OsStr::new(&spec.description));
    let icon_target = resolve_shortcut_icon_path(spec.category_id.as_deref(), spec.icon_path.as_deref())
        .unwrap_or(exe.clone());
    let icon_wide = to_wide(icon_target.as_os_str());

    unsafe {
        shell_link
            .SetPath(PCWSTR(exe_wide.as_ptr()))
            .map_err(|err| format!("Failed to set desktop portal target: {err}"))?;
        shell_link
            .SetArguments(PCWSTR(arguments_wide.as_ptr()))
            .map_err(|err| format!("Failed to set desktop portal arguments: {err}"))?;
        shell_link
            .SetDescription(PCWSTR(description_wide.as_ptr()))
            .map_err(|err| format!("Failed to set desktop portal description: {err}"))?;
        shell_link
            .SetIconLocation(PCWSTR(icon_wide.as_ptr()), 0)
            .map_err(|err| format!("Failed to set desktop portal icon: {err}"))?;
        persist_file
            .Save(PCWSTR(portal_wide.as_ptr()), true)
            .map_err(|err| format!("Failed to save desktop portal {}: {err}", portal_path.display()))?;
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn resolve_shortcut_icon_path(category_id: Option<&str>, icon_path: Option<&str>) -> Option<PathBuf> {
    let custom_icon = icon_path
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.exists());

    if let Some(icon_path) = custom_icon {
        return normalize_shortcut_icon_source(&icon_path, category_id.unwrap_or("custom")).ok();
    }

    category_id
        .and_then(default_category_icon_bytes)
        .and_then(|(name, bytes)| write_embedded_icon_cache(category_id.unwrap_or("default"), name, bytes).ok())
}

#[cfg(target_os = "windows")]
fn normalize_shortcut_icon_source(path: &Path, cache_key: &str) -> Result<PathBuf, String> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "ico" | "exe" | "lnk" | "dll" => Ok(path.to_path_buf()),
        "png" | "jpg" | "jpeg" | "bmp" | "webp" => {
            let image =
                image::open(path).map_err(|err| format!("Failed to load icon image {}: {err}", path.display()))?;
            let output_path = icon_cache_dir().join(format!("{}-custom.ico", sanitize_file_component(cache_key)));
            write_icon_file(&image, &output_path)?;
            Ok(output_path)
        }
        _ => Ok(path.to_path_buf()),
    }
}

#[cfg(target_os = "windows")]
fn default_category_icon_bytes(category_id: &str) -> Option<(&'static str, &'static [u8])> {
    const ICONS: [(&str, &[u8]); 4] = [
        ("folder-16.png", include_bytes!("../icon/icons8-mac-folder-color-16.png")),
        ("folder-32.png", include_bytes!("../icon/icons8-mac-folder-color-32.png")),
        ("folder-70.png", include_bytes!("../icon/icons8-mac-folder-color-70.png")),
        ("folder-96.png", include_bytes!("../icon/icons8-mac-folder-color-96.png")),
    ];

    let hash = blake3::hash(category_id.as_bytes());
    let index = (hash.as_bytes()[0] as usize) % ICONS.len();
    ICONS.get(index).copied()
}

#[cfg(target_os = "windows")]
fn write_embedded_icon_cache(
    cache_key: &str,
    source_name: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let image = image::load_from_memory(bytes)
        .map_err(|err| format!("Failed to decode bundled icon {source_name}: {err}"))?;
    let output_path = icon_cache_dir().join(format!("{}-default.ico", sanitize_file_component(cache_key)));
    write_icon_file(&image, &output_path)?;
    Ok(output_path)
}

#[cfg(target_os = "windows")]
fn write_icon_file(image: &image::DynamicImage, output_path: &Path) -> Result<(), String> {
    use image::codecs::ico::IcoEncoder;
    use image::ImageEncoder;

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create icon cache directory {}: {err}", parent.display()))?;
    }

    let rgba = image.to_rgba8();
    let mut encoded = Vec::new();
    IcoEncoder::new(&mut encoded)
        .write_image(
            &rgba,
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|err| format!("Failed to encode icon {}: {err}", output_path.display()))?;
    std::fs::write(output_path, encoded)
        .map_err(|err| format!("Failed to write icon cache {}: {err}", output_path.display()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn icon_cache_dir() -> PathBuf {
    storage::app_data_dir().join("assets").join("icons")
}

#[cfg(target_os = "windows")]
fn sanitize_file_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(target_os = "windows")]
fn startup_programs_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata).join("Microsoft/Windows/Start Menu/Programs/Startup")
    })
}

#[cfg(target_os = "windows")]
fn set_hidden_attribute_windows(path: &Path, hidden: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
        FILE_FLAGS_AND_ATTRIBUTES,
    };

    let wide = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<u16>>();

    let attributes = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attributes == u32::MAX {
        return Err(format!(
            "Failed to read file attributes for {}",
            path.display()
        ));
    }

    let mut new_attributes = attributes;
    if hidden {
        new_attributes |= FILE_ATTRIBUTE_HIDDEN.0;
    } else {
        new_attributes &= !FILE_ATTRIBUTE_HIDDEN.0;
        if new_attributes == 0 {
            new_attributes = FILE_ATTRIBUTE_NORMAL.0;
        }
    }

    unsafe {
        SetFileAttributesW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(new_attributes),
        )
    }
        .map_err(|err| format!("Failed to update hidden attribute for {}: {err}", path.display()))
}
