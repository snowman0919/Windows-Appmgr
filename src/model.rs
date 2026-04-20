use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    Shortcut,
    Executable,
    Folder,
    Document,
    Url,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesktopRoot {
    UserDesktop,
    PublicDesktop,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopEntry {
    pub id: String,
    pub root: DesktopRoot,
    pub name: String,
    pub path: PathBuf,
    pub normalized_path: String,
    pub kind: EntryKind,
    pub target_path: Option<PathBuf>,
    pub target_url: Option<String>,
    pub extension: Option<String>,
    pub exists: bool,
    pub size_bytes: Option<u64>,
    pub modified_unix_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub order: u32,
    pub color_hex: Option<String>,
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PaletteInteractionMode {
    #[default]
    DragRelease,
    ClickSelect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub palette_interaction: PaletteInteractionMode,
    pub close_to_background: bool,
    pub start_hidden_in_background: bool,
    pub launch_at_sign_in: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct EntryMetadata {
    pub assigned_category_id: Option<String>,
    pub tags: BTreeSet<String>,
    pub hidden: bool,
    pub custom_display_name: Option<String>,
    pub favorite: bool,
    pub last_opened_unix_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryRecord {
    pub entry: DesktopEntry,
    pub metadata: EntryMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedState {
    pub categories: Vec<Category>,
    pub entry_metadata: Vec<EntryMetadataRecord>,
    pub settings: AppSettings,
    pub last_scan_unix_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryMetadataRecord {
    pub entry_id: String,
    pub metadata: EntryMetadata,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            categories: vec![
                Category {
                    id: "cat-development".to_owned(),
                    name: "Development".to_owned(),
                    order: 0,
                    color_hex: Some("#4B7BEC".to_owned()),
                    icon_path: None,
                },
                Category {
                    id: "cat-documents".to_owned(),
                    name: "Documents".to_owned(),
                    order: 1,
                    color_hex: Some("#20BF6B".to_owned()),
                    icon_path: None,
                },
                Category {
                    id: "cat-temporary".to_owned(),
                    name: "Temporary".to_owned(),
                    order: 2,
                    color_hex: Some("#F7B731".to_owned()),
                    icon_path: None,
                },
            ],
            entry_metadata: Vec::new(),
            settings: AppSettings::default(),
            last_scan_unix_secs: None,
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            palette_interaction: PaletteInteractionMode::DragRelease,
            close_to_background: true,
            start_hidden_in_background: false,
            launch_at_sign_in: false,
        }
    }
}

impl EntryRecord {
    pub fn display_name(&self) -> &str {
        self.metadata
            .custom_display_name
            .as_deref()
            .unwrap_or(&self.entry.name)
    }

    pub fn sort_key(&self) -> String {
        self.display_name().to_ascii_lowercase()
    }
}
