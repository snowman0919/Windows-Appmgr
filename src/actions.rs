use crate::model::{DesktopEntry, EntryMetadata};
use std::path::{Path, PathBuf};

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
                    description: "Start Desktop Organizer in the background".to_owned(),
                    arguments: "--launcher".to_owned(),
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
    let custom_icon = spec
        .icon_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.exists());
    let icon_target = custom_icon.as_deref().unwrap_or(&exe);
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
fn startup_programs_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata).join("Microsoft/Windows/Start Menu/Programs/Startup")
    })
}
