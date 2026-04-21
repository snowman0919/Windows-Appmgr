use crate::build_info::BuildInfo;
use crate::diagnostics;
use crate::storage::app_data_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/snowman0919/Windows-Appmgr/releases/latest";
const RELEASE_ASSET_NAME: &str = "appmgr-windows-x64.zip";

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Ready {
        release_tag: String,
        asset_path: PathBuf,
    },
    Error(String),
}

#[derive(Debug, Clone, Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingUpdate {
    release_tag: String,
    zip_path: PathBuf,
}

pub fn spawn_update_check(build: BuildInfo, repaint_ctx: egui::Context) -> Option<Receiver<UpdateEvent>> {
    if !build.supports_auto_update() {
        diagnostics::log_info("Skipping update check for non-release build");
        return None;
    }

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = check_for_update(build);
        match result {
            Ok(Some(event)) => {
                let _ = tx.send(event);
                repaint_ctx.request_repaint();
            }
            Ok(None) => {}
            Err(err) => {
                let _ = tx.send(UpdateEvent::Error(err));
                repaint_ctx.request_repaint();
            }
        }
    });

    Some(rx)
}

pub fn apply_staged_update_if_present() -> io::Result<bool> {
    let Some(pending) = load_pending_update()? else {
        return Ok(false);
    };

    if !pending.zip_path.exists() {
        clear_pending_update()?;
        return Ok(false);
    }

    let exe_path = std::env::current_exe()?;
    let update_dir = updates_dir();
    fs::create_dir_all(&update_dir)?;

    let helper_path = update_dir.join("apply-update.cmd");
    let unpack_dir = update_dir.join("next");
    if unpack_dir.exists() {
        let _ = fs::remove_dir_all(&unpack_dir);
    }
    fs::create_dir_all(&unpack_dir)?;

    let script = format!(
        "@echo off\r\n\
setlocal\r\n\
set \"ZIP={zip}\"\r\n\
set \"EXE={exe}\"\r\n\
set \"UNPACK={unpack}\"\r\n\
set \"MANIFEST={manifest}\"\r\n\
ping 127.0.0.1 -n 3 > nul\r\n\
powershell -NoProfile -ExecutionPolicy Bypass -Command \"Expand-Archive -LiteralPath '%ZIP%' -DestinationPath '%UNPACK%' -Force\"\r\n\
:copyloop\r\n\
copy /Y \"%UNPACK%\\appmgr.exe\" \"%EXE%\" > nul\r\n\
if errorlevel 1 (\r\n\
  ping 127.0.0.1 -n 2 > nul\r\n\
  goto copyloop\r\n\
)\r\n\
del /Q \"%MANIFEST%\" > nul 2>&1\r\n\
start \"\" \"%EXE%\"\r\n\
endlocal\r\n",
        zip = pending.zip_path.display(),
        exe = exe_path.display(),
        unpack = unpack_dir.display(),
        manifest = pending_manifest_path().display()
    );
    fs::write(&helper_path, script)?;

    diagnostics::log_info(&format!(
        "Applying staged update {} from {}",
        pending.release_tag,
        pending.zip_path.display()
    ));

    std::process::Command::new("cmd")
        .arg("/C")
        .arg(&helper_path)
        .spawn()?;

    Ok(true)
}

fn check_for_update(build: BuildInfo) -> Result<Option<UpdateEvent>, String> {
    let current_tag = build
        .release_tag
        .ok_or_else(|| "Missing release tag in current build".to_owned())?;

    let client = reqwest::blocking::Client::builder()
        .build()
        .map_err(|err| format!("Failed to build update client: {err}"))?;
    let response = client
        .get(RELEASES_LATEST_URL)
        .header(reqwest::header::USER_AGENT, "DesktopOrganizerUpdater/1.0")
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| format!("Failed to query latest release: {err}"))?;

    let release = response
        .json::<GithubRelease>()
        .map_err(|err| format!("Failed to parse release metadata: {err}"))?;
    if release.draft || release.prerelease || release.tag_name == current_tag {
        return Ok(None);
    }

    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == RELEASE_ASSET_NAME)
        .or_else(|| release.assets.iter().find(|asset| asset.name.ends_with(".zip")))
        .ok_or_else(|| "No compatible Windows release asset was found".to_owned())?;

    let bytes = client
        .get(&asset.browser_download_url)
        .header(reqwest::header::USER_AGENT, "DesktopOrganizerUpdater/1.0")
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| format!("Failed to download update asset: {err}"))?
        .bytes()
        .map_err(|err| format!("Failed to read update asset: {err}"))?;

    validate_zip_contains_exe(&bytes)
        .map_err(|err| format!("Downloaded asset is invalid: {err}"))?;

    let update_dir = updates_dir();
    fs::create_dir_all(&update_dir)
        .map_err(|err| format!("Failed to create update directory: {err}"))?;
    let zip_path = update_dir.join(format!("{}-{}", release.tag_name, RELEASE_ASSET_NAME));
    fs::write(&zip_path, &bytes)
        .map_err(|err| format!("Failed to stage update asset {}: {err}", zip_path.display()))?;

    let pending = PendingUpdate {
        release_tag: release.tag_name.clone(),
        zip_path: zip_path.clone(),
    };
    save_pending_update(&pending)
        .map_err(|err| format!("Failed to store pending update metadata: {err}"))?;

    Ok(Some(UpdateEvent::Ready {
        release_tag: release.tag_name,
        asset_path: zip_path,
    }))
}

fn validate_zip_contains_exe(bytes: &[u8]) -> io::Result<()> {
    let reader = Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|err| io::Error::other(err.to_string()))?;

    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|err| io::Error::other(err.to_string()))?;
        let name = file.name().replace('\\', "/").to_ascii_lowercase();
        if name.ends_with("/appmgr.exe") || name == "appmgr.exe" {
            return Ok(());
        }
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "archive does not contain appmgr.exe",
    ))
}

fn updates_dir() -> PathBuf {
    app_data_dir().join("updates")
}

fn pending_manifest_path() -> PathBuf {
    updates_dir().join("pending-update.json")
}

fn load_pending_update() -> io::Result<Option<PendingUpdate>> {
    let path = pending_manifest_path();
    if !path.exists() {
        return Ok(None);
    }

    let contents = fs::read_to_string(path)?;
    let update = serde_json::from_str::<PendingUpdate>(&contents)
        .map_err(|err| io::Error::other(err.to_string()))?;
    Ok(Some(update))
}

fn save_pending_update(update: &PendingUpdate) -> io::Result<()> {
    let path = pending_manifest_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json =
        serde_json::to_string_pretty(update).map_err(|err| io::Error::other(err.to_string()))?;
    fs::write(path, json)
}

fn clear_pending_update() -> io::Result<()> {
    let path = pending_manifest_path();
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn normalize_release_status(release_tag: &str, asset_path: &Path) -> String {
    format!(
        "Update {release_tag} staged for next launch: {}",
        asset_path.display()
    )
}
