use crate::model::{DesktopEntry, DesktopRoot, EntryKind};
use blake3::Hasher;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn scan_desktop_entries() -> Vec<DesktopEntry> {
    let mut entries = Vec::new();

    for (root, path) in desktop_roots() {
        entries.extend(scan_root(root, &path));
    }

    entries.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.normalized_path.cmp(&b.normalized_path))
    });
    entries
}

pub fn watched_desktop_roots() -> Vec<PathBuf> {
    desktop_roots().into_iter().map(|(_, path)| path).collect()
}

fn scan_root(root: DesktopRoot, root_path: &Path) -> Vec<DesktopEntry> {
    let Ok(read_dir) = fs::read_dir(root_path) else {
        return Vec::new();
    };

    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let path = item.path();
        if let Some(entry) = build_entry(root, path) {
            entries.push(entry);
        }
    }
    entries
}

fn build_entry(root: DesktopRoot, path: PathBuf) -> Option<DesktopEntry> {
    if should_skip_path(&path) {
        return None;
    }

    let metadata = fs::metadata(&path).ok();
    let exists = metadata.is_some();
    let size_bytes = metadata.as_ref().map(|meta| meta.len());
    let modified_unix_secs = metadata
        .as_ref()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs());
    let normalized_path = normalize_path(&path);
    let id = hash_id(&normalized_path);
    let file_name = path.file_stem().or_else(|| path.file_name())?;
    let name = file_name.to_string_lossy().trim().to_owned();
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase());
    let kind = infer_entry_kind(&path, extension.as_deref());
    let target_path = if kind == EntryKind::Shortcut {
        try_read_shortcut_target(&path)
    } else {
        None
    };
    let target_url = if kind == EntryKind::Url {
        try_read_url_target(&path)
    } else {
        None
    };

    Some(DesktopEntry {
        id,
        root,
        name,
        path,
        normalized_path,
        kind,
        target_path,
        target_url,
        extension,
        exists,
        size_bytes,
        modified_unix_secs,
    })
}

fn should_skip_path(path: &Path) -> bool {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase());

    match file_name.as_deref() {
        Some("desktop.ini") => return true,
        Some("desktop organizer.lnk") => return true,
        Some(name) if name.starts_with("workspace ") && name.ends_with(".lnk") => return true,
        _ => {}
    }

    false
}

fn infer_entry_kind(path: &Path, extension: Option<&str>) -> EntryKind {
    if path.is_dir() {
        return EntryKind::Folder;
    }

    match extension.unwrap_or_default() {
        "lnk" => EntryKind::Shortcut,
        "exe" => EntryKind::Executable,
        "url" => EntryKind::Url,
        "txt" | "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "zip" | "7z"
        | "rar" | "png" | "jpg" | "jpeg" | "gif" | "bmp" | "md" | "rtf" => EntryKind::Document,
        "" => EntryKind::Other,
        _ => EntryKind::Document,
    }
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_ascii_lowercase()
}

fn hash_id(normalized_path: &str) -> String {
    let mut hasher = Hasher::new();
    hasher.update(normalized_path.as_bytes());
    format!("entry-{}", hasher.finalize().to_hex())
}

fn try_read_url_target(path: &Path) -> Option<String> {
    let contents = fs::read_to_string(path).ok()?;
    contents
        .lines()
        .find_map(|line| line.strip_prefix("URL=").map(str::trim))
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
}

fn try_read_shortcut_target(path: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        return windows_shortcut_target::resolve_shortcut_target(path);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        None
    }
}

fn desktop_roots() -> Vec<(DesktopRoot, PathBuf)> {
    let mut roots = Vec::new();

    if let Some(user_desktop) = user_desktop_dir() {
        roots.push((DesktopRoot::UserDesktop, user_desktop));
    }

    if let Some(public_desktop) = public_desktop_dir() {
        roots.push((DesktopRoot::PublicDesktop, public_desktop));
    }

    roots
}

fn user_desktop_dir() -> Option<PathBuf> {
    directories::UserDirs::new()
        .map(|dirs| dirs.desktop_dir().unwrap_or(dirs.home_dir()).to_path_buf())
}

fn public_desktop_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("PUBLIC").map(|public| PathBuf::from(public).join("Desktop"))
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
mod windows_shortcut_target {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, IPersistFile, STGM,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    pub fn resolve_shortcut_target(path: &Path) -> Option<PathBuf> {
        let _apartment = Apartment::init().ok()?;

        let shell_link: IShellLinkW =
            unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
        let persist_file: IPersistFile = shell_link.cast().ok()?;
        let wide_path = to_wide(path.as_os_str());

        unsafe {
            persist_file
                .Load(PCWSTR(wide_path.as_ptr()), STGM(0))
                .ok()?;
        }

        let mut buffer = [0u16; 260];
        unsafe {
            shell_link
                .GetPath(&mut buffer, std::ptr::null_mut(), 0)
                .ok()?;
        }

        from_wide(&buffer)
    }

    struct Apartment;

    impl Apartment {
        fn init() -> windows::core::Result<Self> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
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

    fn from_wide(buffer: &[u16]) -> Option<PathBuf> {
        let end = buffer.iter().position(|item| *item == 0).unwrap_or(buffer.len());
        if end == 0 {
            return None;
        }

        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..end])))
    }
}
