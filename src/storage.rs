use crate::model::{EntryMetadata, EntryMetadataRecord, PersistedState};
use directories::ProjectDirs;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const APP_QUALIFIER: &str = "com";
const APP_ORGANIZATION: &str = "appmgr";
const APP_NAME: &str = "desktop-organizer";
const STORE_FILE_NAME: &str = "state.json";

pub struct JsonStorage {
    path: PathBuf,
}

impl JsonStorage {
    pub fn new() -> Self {
        Self {
            path: default_state_path(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> io::Result<PersistedState> {
        if !self.path.exists() {
            return Ok(PersistedState::default());
        }

        let contents = fs::read_to_string(&self.path)?;
        let state = serde_json::from_str::<PersistedState>(&contents)
            .unwrap_or_else(|_| PersistedState::default());
        Ok(state)
    }

    pub fn save(&self, state: &PersistedState) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(state)
            .map_err(|err| io::Error::other(err.to_string()))?;
        fs::write(&self.path, json)
    }
}

pub fn metadata_map(state: &PersistedState) -> HashMap<String, EntryMetadata> {
    state
        .entry_metadata
        .iter()
        .map(|item| (item.entry_id.clone(), item.metadata.clone()))
        .collect()
}

pub fn write_metadata_map(map: HashMap<String, EntryMetadata>, state: &mut PersistedState) {
    let mut rows: Vec<EntryMetadataRecord> = map
        .into_iter()
        .map(|(entry_id, metadata)| EntryMetadataRecord { entry_id, metadata })
        .collect();
    rows.sort_by(|a, b| a.entry_id.cmp(&b.entry_id));
    state.entry_metadata = rows;
}

fn default_state_path() -> PathBuf {
    return app_data_dir().join(STORE_FILE_NAME);
}

pub fn app_data_dir() -> PathBuf {
    if let Some(project_dirs) = ProjectDirs::from(APP_QUALIFIER, APP_ORGANIZATION, APP_NAME) {
        return project_dirs.data_local_dir().to_path_buf();
    }

    PathBuf::from(".")
}
