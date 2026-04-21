use crate::hotkey::GlobalHotkey;
use crate::diagnostics;
use crate::build_info::BuildInfo;
use crate::model::{
    Category, DesktopEntry, EntryMetadata, EntryRecord, PaletteInteractionMode, PersistedState,
};
use crate::scanner;
use crate::services::preview::PreviewContent;
use crate::services::updater::UpdateEvent;
use crate::storage::{metadata_map, write_metadata_map, JsonStorage};
use crate::tray_integration::{AppTray, TraySignal};
use crate::ui::{launcher, manager, preview};
use crate::watcher::DesktopWatcher;
use crate::windows_util;
use eframe::egui;
use egui::viewport::WindowLevel;
use std::collections::{BTreeSet, HashMap};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const UNCLASSIFIED_GROUP_ID: &str = "__unclassified__";
const RADIAL_ITEM_LIMIT: usize = 8;
const HOLD_TO_RADIAL_DELAY_MS: u64 = 180;
const PORTAL_WINDOW_SIZE: egui::Vec2 = egui::vec2(360.0, 320.0);
const PORTAL_PALETTE_ORIGIN: egui::Pos2 = egui::pos2(180.0, 172.0);
const EXTERNAL_DRAG_CLOSE_GRACE_MS: u64 = 1200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppView {
    Manager,
    Launcher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManagerSection {
    Categories,
    Entries,
    Settings,
}

pub struct PreviewCache {
    pub entry_id: String,
    pub content: PreviewContent,
    pub texture: Option<egui::TextureHandle>,
}

pub struct EntryIconCache {
    pub texture: Option<egui::TextureHandle>,
}

#[derive(Clone)]
pub struct LauncherHoldState {
    pub group_id: String,
    pub started_at: Instant,
    pub origin: egui::Pos2,
}

#[derive(Clone)]
pub struct RadialPaletteState {
    pub group_id: String,
    pub origin: egui::Pos2,
    pub hovered_entry_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowModeState {
    Manager,
    Launcher,
    Portal,
    Background,
}

pub struct DesktopOrganizerApp {
    pub view: AppView,
    pub previous_view_before_overlay: AppView,
    pub entries: Vec<EntryRecord>,
    pub state: PersistedState,
    pub launcher_query: String,
    pub launcher_overlay_open: bool,
    pub launcher_selected_entry_id: Option<String>,
    pub selected_entry_id: Option<String>,
    pub preview_open: bool,
    pub manager_query: String,
    pub launcher_category_filter: Option<String>,
    pub new_category_name: String,
    pub status_message: String,
    pub preview_cache: Option<PreviewCache>,
    pub entry_icons: HashMap<String, EntryIconCache>,
    pub manager_section: ManagerSection,
    pub background_mode_enabled: bool,
    pub background_hidden: bool,
    pub portal_mode: bool,
    pub portal_anchor_screen_pos: Option<egui::Pos2>,
    pub portal_opened_at: Option<Instant>,
    pub pending_close: bool,
    pub force_quit: bool,
    pub tray_menu_open: bool,
    pub tray_menu_screen_pos: Option<egui::Pos2>,
    pub launcher_hold: Option<LauncherHoldState>,
    pub radial_palette: Option<RadialPaletteState>,
    pub entry_dragged_id: Option<String>,
    pub assign_drop_rect: Option<egui::Rect>,
    pub remove_drop_rect: Option<egui::Rect>,
    pub pending_show_on_desktop_entry_id: Option<String>,
    storage: JsonStorage,
    hotkey: Option<GlobalHotkey>,
    tray: Option<AppTray>,
    watcher: Option<DesktopWatcher>,
    update_rx: Option<Receiver<UpdateEvent>>,
    last_watch_refresh_at: Option<Instant>,
    last_external_drag_at: Option<Instant>,
    last_window_mode: Option<WindowModeState>,
}

#[derive(Debug, Clone, Default)]
pub struct StartupIntent {
    pub open_launcher: bool,
    pub category_id: Option<String>,
    pub portal_mode: bool,
    pub start_in_background: bool,
}

impl DesktopOrganizerApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, startup_intent: StartupIntent) -> Self {
        let storage = JsonStorage::new();
        let state = storage.load().unwrap_or_default();
        let entries = build_entry_records(scanner::scan_desktop_entries(), &state);
        let build_info = BuildInfo::current();
        let hotkey = GlobalHotkey::new(_cc.egui_ctx.clone()).ok();
        let tray = AppTray::new(_cc.egui_ctx.clone()).ok();
        let watcher = Self::build_watcher(_cc.egui_ctx.clone());
        let update_rx = crate::services::updater::spawn_update_check(build_info, _cc.egui_ctx.clone());
        let hotkey_status = if hotkey.is_some() {
            "Hotkey active"
        } else {
            "Hotkey unavailable"
        };
        let tray_status = if tray.is_some() {
            "Tray active"
        } else {
            "Tray unavailable"
        };
        let watcher_status = if watcher.is_some() {
            "Watcher active"
        } else {
            "Watcher unavailable"
        };
        let status_message = format!(
            "Store: {} | {} | {} | {}",
            storage.path().display(),
            hotkey_status,
            tray_status,
            watcher_status
        );

        let mut app = Self {
            view: AppView::Manager,
            previous_view_before_overlay: AppView::Manager,
            entries,
            state,
            launcher_query: String::new(),
            launcher_overlay_open: false,
            launcher_selected_entry_id: None,
            selected_entry_id: None,
            preview_open: false,
            manager_query: String::new(),
            launcher_category_filter: None,
            new_category_name: String::new(),
            status_message,
            preview_cache: None,
            entry_icons: HashMap::new(),
            manager_section: ManagerSection::Categories,
            background_mode_enabled: true,
            background_hidden: false,
            portal_mode: false,
            portal_anchor_screen_pos: None,
            portal_opened_at: None,
            pending_close: false,
            force_quit: false,
            tray_menu_open: false,
            tray_menu_screen_pos: None,
            launcher_hold: None,
            radial_palette: None,
            entry_dragged_id: None,
            assign_drop_rect: None,
            remove_drop_rect: None,
            pending_show_on_desktop_entry_id: None,
            storage,
            hotkey,
            tray,
            watcher,
            update_rx,
            last_watch_refresh_at: None,
            last_external_drag_at: None,
            last_window_mode: None,
        };

        diagnostics::log_info(&format!(
            "App state loaded. entries={}, categories={}, hotkey={}, tray={}, watcher={}",
            app.entries.len(),
            app.state.categories.len(),
            app.hotkey.is_some(),
            app.tray.is_some(),
            app.watcher.is_some()
        ));
        app.apply_startup_intent(startup_intent);
        app
    }

    fn apply_startup_intent(&mut self, startup_intent: StartupIntent) {
        self.portal_mode = startup_intent.portal_mode;
        self.background_mode_enabled = self.state.settings.close_to_background;
        if self.portal_mode {
            self.background_mode_enabled = false;
            self.portal_anchor_screen_pos = windows_util::current_cursor_screen_pos();
            self.portal_opened_at = Some(Instant::now());
        }

        if startup_intent.open_launcher || startup_intent.category_id.is_some() {
            self.open_launcher_overlay();
        }

        if let Some(category_id) = startup_intent.category_id {
            self.open_launcher_group(category_id);
        }

        if self.portal_mode {
            let group_id = self
                .launcher_category_filter
                .clone()
                .unwrap_or_else(|| UNCLASSIFIED_GROUP_ID.to_owned());
            self.radial_palette = Some(RadialPaletteState {
                group_id,
                origin: portal_palette_origin(),
                hovered_entry_id: None,
            });
        } else if startup_intent.start_in_background || self.state.settings.start_hidden_in_background {
            self.background_hidden = true;
        }
    }

    fn build_watcher(repaint_ctx: egui::Context) -> Option<DesktopWatcher> {
        let paths = scanner::watched_desktop_roots();
        if paths.is_empty() {
            return None;
        }

        DesktopWatcher::new(&paths, repaint_ctx).ok()
    }

    pub fn refresh_scan(&mut self) {
        let previous_entries = self.entries.clone();
        self.entries = build_entry_records(scanner::scan_desktop_entries(), &self.state);
        reconcile_entry_metadata(&previous_entries, &mut self.entries);
        self.state.last_scan_unix_secs = Some(now_unix_secs());
        self.save_state();
        self.status_message = format!("Scanned {} desktop items", self.entries.len());
        self.ensure_launcher_selection();
    }

    pub fn poll_watcher(&mut self) {
        let Some(watcher) = &self.watcher else {
            return;
        };
        if !watcher.drain_events() {
            return;
        }

        let debounce_window = Duration::from_millis(800);
        if self
            .last_watch_refresh_at
            .is_some_and(|last| last.elapsed() < debounce_window)
        {
            return;
        }

        self.last_watch_refresh_at = Some(Instant::now());
        self.refresh_scan();
        self.status_message = format!("Desktop change detected. Scanned {} items", self.entries.len());
    }

    pub fn process_launcher_file_drop(&mut self, ctx: &egui::Context) {
        let Some(category_id) = self.launcher_category_filter.clone() else {
            return;
        };

        if self.is_external_drag_active(ctx) {
            self.last_external_drag_at = Some(Instant::now());
        }

        let dropped_paths = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect::<Vec<_>>()
        });

        if dropped_paths.is_empty() {
            return;
        }

        self.last_external_drag_at = Some(Instant::now());

        let pointer_pos = ctx.input(|input| input.pointer.latest_pos());
        let remove_from_category = pointer_pos
            .zip(self.remove_drop_rect)
            .is_some_and(|(pos, rect)| rect.contains(pos));

        let mut assigned = 0usize;
        let mut missing = Vec::new();

        for path in dropped_paths {
            let normalized = normalize_path_for_match(&path);
            let Some(index) = self
                .entries
                .iter()
                .position(|record| record.entry.normalized_path == normalized)
            else {
                missing.push(path.display().to_string());
                continue;
            };

            self.assign_category(
                index,
                if remove_from_category {
                    None
                } else {
                    Some(category_id.clone())
                },
            );
            assigned += 1;
        }

        if assigned > 0 && missing.is_empty() {
            self.set_status(if remove_from_category {
                format!("Returned {} item(s) to desktop", assigned)
            } else {
                format!(
                    "Assigned {} item(s) to {}",
                    assigned,
                    self.launcher_group_title(&category_id)
                )
            });
        } else if assigned > 0 {
            self.set_status(format!(
                "{} {} item(s). Not found in desktop index: {}",
                if remove_from_category { "Returned" } else { "Assigned" },
                assigned,
                missing.join(", ")
            ));
        } else if !missing.is_empty() {
            self.set_status(format!(
                "Dropped item is not part of the scanned desktop set: {}",
                missing.join(", ")
            ));
        }
    }

    pub fn process_internal_drag_drop(&mut self, ctx: &egui::Context) {
        let Some(entry_id) = self.entry_dragged_id.clone() else {
            return;
        };

        let pointer_released =
            ctx.input(|input| input.pointer.any_released());
        if !pointer_released {
            return;
        }

        let pointer_pos = ctx.input(|input| input.pointer.latest_pos());
        let remove_from_category = self.is_pointer_over_remove_drop_zone(pointer_pos);
        self.entry_dragged_id = None;

        if !remove_from_category {
            self.set_status("Item drag cancelled".to_owned());
            return;
        }

        let Some(index) = self.entry_index(&entry_id) else {
            return;
        };

        self.assign_category(index, None);
        self.set_status("Removed item from folder and restored it on the desktop".to_owned());
    }

    pub fn process_pending_launcher_actions(&mut self) {
        let Some(entry_id) = self.pending_show_on_desktop_entry_id.take() else {
            return;
        };
        let Some(index) = self.entry_index(&entry_id) else {
            self.set_status("Selected palette item is no longer available".to_owned());
            return;
        };

        self.assign_category(index, None);
        self.select_launcher_entry(&entry_id);
        self.set_status("Removed item from folder and restored it on the desktop".to_owned());
        if self.portal_mode {
            self.pending_close = true;
        }
    }

    pub fn is_pointer_over_remove_drop_zone(&self, pointer_pos: Option<egui::Pos2>) -> bool {
        pointer_pos
            .zip(self.expanded_remove_drop_rect())
            .is_some_and(|(pos, rect)| rect.contains(pos))
    }

    pub fn expanded_remove_drop_rect(&self) -> Option<egui::Rect> {
        self.remove_drop_rect.map(|rect| rect.expand2(egui::vec2(14.0, 18.0)))
    }

    pub fn is_external_drag_active(&self, ctx: &egui::Context) -> bool {
        ctx.input(|input| !input.raw.hovered_files.is_empty())
    }

    pub fn is_external_drag_grace_active(&self) -> bool {
        self.last_external_drag_at
            .is_some_and(|last| last.elapsed() < Duration::from_millis(EXTERNAL_DRAG_CLOSE_GRACE_MS))
    }

    pub fn poll_hotkey(&mut self) {
        let Some(hotkey) = &self.hotkey else {
            return;
        };

        let toggles = hotkey.drain_toggle_events();
        if toggles == 0 {
            return;
        }

        self.restore_from_background();
        self.open_launcher_overlay();
        self.status_message = "Global hotkey pressed. Opened quick launcher.".to_owned();
    }

    pub fn poll_tray(&mut self) {
        let Some(tray) = &self.tray else {
            return;
        };

        let signals = tray.drain_signals();
        if signals.is_empty() {
            return;
        }

        for signal in signals {
            match signal {
                TraySignal::OpenManager => {
                    self.restore_from_background();
                    self.view = AppView::Manager;
                    self.close_launcher_overlay();
                    self.tray_menu_open = false;
                    self.status_message = "Tray icon activated. Opened manager.".to_owned();
                }
                TraySignal::OpenMenu(position) => {
                    self.tray_menu_screen_pos = Some(position);
                    self.tray_menu_open = true;
                    self.restore_from_background();
                }
            }
        }
    }

    pub fn poll_updates(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };

        let mut messages = Vec::new();
        while let Ok(event) = rx.try_recv() {
            messages.push(event);
        }

        for event in messages {
            match event {
                UpdateEvent::Ready {
                    release_tag,
                    asset_path,
                } => {
                    self.set_status(crate::services::updater::normalize_release_status(
                        &release_tag,
                        &asset_path,
                    ));
                }
                UpdateEvent::Error(err) => self.set_status(err),
            }
        }
    }

    pub fn save_state(&mut self) {
        let mut map = HashMap::new();
        for record in &self.entries {
            map.insert(record.entry.id.clone(), record.metadata.clone());
        }
        write_metadata_map(map, &mut self.state);

        match self.storage.save(&self.state) {
            Ok(()) => {
                self.status_message = format!("Saved {}", self.storage.path().display());
            }
            Err(err) => {
                self.status_message = format!("Failed to save state: {err}");
                diagnostics::log_error(&self.status_message);
            }
        }
    }

    pub fn set_status(&mut self, message: String) {
        if message.contains("Failed")
            || message.contains("failed")
            || message.contains("error")
            || message.contains("Error")
        {
            diagnostics::log_error(&message);
        } else {
            diagnostics::log_info(&message);
        }
        self.status_message = message;
    }

    pub fn sorted_categories(&self) -> Vec<&Category> {
        let mut categories = self.state.categories.iter().collect::<Vec<_>>();
        categories.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
        categories
    }

    pub fn open_launcher_overlay(&mut self) {
        self.previous_view_before_overlay = self.view;
        self.launcher_overlay_open = true;
        self.view = AppView::Launcher;
        self.launcher_category_filter = None;
        self.assign_drop_rect = None;
        self.remove_drop_rect = None;
        self.ensure_launcher_selection();
    }

    pub fn close_launcher_overlay(&mut self) {
        self.launcher_overlay_open = false;
        self.launcher_hold = None;
        self.radial_palette = None;
        self.entry_dragged_id = None;
        self.assign_drop_rect = None;
        self.remove_drop_rect = None;
        if self.portal_mode {
            self.pending_close = true;
        } else {
            self.view = self.previous_view_before_overlay;
        }
    }

    pub fn toggle_launcher_overlay(&mut self) {
        if self.launcher_overlay_open {
            self.close_launcher_overlay();
        } else {
            self.open_launcher_overlay();
        }
    }

    pub fn launcher_candidate_entry_ids(&self) -> Vec<String> {
        let mut records = self
            .entries
            .iter()
            .filter(|record| {
                if let Some(filter) = &self.launcher_category_filter {
                    if filter == UNCLASSIFIED_GROUP_ID {
                        return !record.metadata.hidden && record.metadata.assigned_category_id.is_none();
                    }
                    return record.metadata.assigned_category_id.as_deref() == Some(filter.as_str());
                }
                !record.metadata.hidden
            })
            .filter(|record| crate::services::search::matches_query(record, &self.launcher_query))
            .cloned()
            .collect::<Vec<_>>();

        records.sort_by(|a, b| {
            b.metadata
                .favorite
                .cmp(&a.metadata.favorite)
                .then_with(|| {
                    b.metadata
                        .last_opened_unix_secs
                        .cmp(&a.metadata.last_opened_unix_secs)
                })
                .then_with(|| a.sort_key().cmp(&b.sort_key()))
        });

        records.into_iter().map(|record| record.entry.id).collect()
    }

    pub fn ensure_launcher_selection(&mut self) {
        let entry_ids = self.launcher_candidate_entry_ids();
        if entry_ids.is_empty() {
            self.launcher_selected_entry_id = None;
            return;
        }

        let current = self.launcher_selected_entry_id.clone();
        if let Some(current) = current {
            if entry_ids.iter().any(|entry_id| entry_id == &current) {
                self.selected_entry_id = Some(current);
                return;
            }
        }

        self.launcher_selected_entry_id = entry_ids.first().cloned();
        self.selected_entry_id = self.launcher_selected_entry_id.clone();
    }

    pub fn move_launcher_selection(&mut self, delta: i32) {
        let entry_ids = self.launcher_candidate_entry_ids();
        if entry_ids.is_empty() {
            self.launcher_selected_entry_id = None;
            return;
        }

        let current_index = self
            .launcher_selected_entry_id
            .as_ref()
            .and_then(|entry_id| entry_ids.iter().position(|candidate| candidate == entry_id))
            .unwrap_or(0);

        let next_index = if delta.is_negative() {
            current_index.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            (current_index + delta as usize).min(entry_ids.len().saturating_sub(1))
        };

        self.launcher_selected_entry_id = entry_ids.get(next_index).cloned();
        self.selected_entry_id = self.launcher_selected_entry_id.clone();
    }

    pub fn select_launcher_entry(&mut self, entry_id: &str) {
        self.launcher_selected_entry_id = Some(entry_id.to_owned());
        self.selected_entry_id = Some(entry_id.to_owned());
        self.preview_cache = None;
    }

    pub fn select_entry(&mut self, entry_id: &str) {
        self.selected_entry_id = Some(entry_id.to_owned());
        self.preview_cache = None;
    }

    pub fn open_preview(&mut self) {
        if self.selected_entry_id.is_some() {
            self.preview_open = true;
        }
    }

    pub fn close_preview(&mut self) {
        self.preview_open = false;
    }

    pub fn hide_to_background(&mut self) {
        if self.portal_mode {
            self.pending_close = true;
            return;
        }
        self.background_hidden = true;
        self.close_preview();
        self.close_launcher_overlay();
        self.status_message = "App hidden to background. Press Ctrl+Shift+Space to restore.".to_owned();
    }

    pub fn restore_from_background(&mut self) {
        self.background_hidden = false;
    }

    pub fn request_quit(&mut self) {
        self.force_quit = true;
        self.pending_close = true;
        self.background_hidden = false;
        self.tray_menu_open = false;
    }

    pub fn toggle_preview(&mut self) {
        if self.preview_open {
            self.close_preview();
        } else {
            self.open_preview();
        }
    }

    pub fn selected_entry_record(&self) -> Option<EntryRecord> {
        let entry_id = self.selected_entry_id.as_deref()?;
        let index = self.entry_index(entry_id)?;
        Some(self.entries[index].clone())
    }

    pub fn activate_selected_entry(&mut self) {
        let Some(entry_id) = self.selected_entry_id.clone() else {
            return;
        };
        let Some(index) = self.entry_index(&entry_id) else {
            return;
        };

        let record = self.entries[index].clone();
        match crate::actions::open_entry(&record.entry, &record.metadata) {
            Ok(()) => {
                self.record_open(index);
                self.close_preview();
                self.close_launcher_overlay();
            }
            Err(err) => self.set_status(err),
        }
    }

    pub fn activate_selected_launcher_entry(&mut self) {
        self.activate_selected_entry();
    }

    pub fn launcher_group_entry_ids(&self, group_id: &str) -> Vec<String> {
        let mut records = self
            .entries
            .iter()
            .filter(|record| crate::services::search::matches_query(record, &self.launcher_query))
            .filter(|record| {
                if group_id == UNCLASSIFIED_GROUP_ID {
                    !record.metadata.hidden && record.metadata.assigned_category_id.is_none()
                } else {
                    record.metadata.assigned_category_id.as_deref() == Some(group_id)
                }
            })
            .cloned()
            .collect::<Vec<_>>();

        records.sort_by(|a, b| {
            b.metadata
                .favorite
                .cmp(&a.metadata.favorite)
                .then_with(|| {
                    b.metadata
                        .last_opened_unix_secs
                        .cmp(&a.metadata.last_opened_unix_secs)
                })
                .then_with(|| a.sort_key().cmp(&b.sort_key()))
        });

        records.into_iter().map(|record| record.entry.id).collect()
    }

    pub fn launcher_matching_entry_ids(&self) -> Vec<String> {
        let mut records = self
            .entries
            .iter()
            .filter(|record| !record.metadata.hidden)
            .filter(|record| crate::services::search::matches_query(record, &self.launcher_query))
            .cloned()
            .collect::<Vec<_>>();

        records.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
        records.into_iter().map(|record| record.entry.id).collect()
    }

    pub fn launcher_group_title(&self, group_id: &str) -> String {
        if group_id == UNCLASSIFIED_GROUP_ID {
            return "Unclassified".to_owned();
        }

        self.state
            .categories
            .iter()
            .find(|category| category.id == group_id)
            .map(|category| category.name.clone())
            .unwrap_or_else(|| "Category".to_owned())
    }

    pub fn open_launcher_group(&mut self, group_id: String) {
        self.launcher_category_filter = Some(group_id);
        self.ensure_launcher_selection();
    }

    pub fn close_launcher_group(&mut self) {
        self.launcher_category_filter = None;
        self.entry_dragged_id = None;
        self.assign_drop_rect = None;
        self.remove_drop_rect = None;
        self.ensure_launcher_selection();
    }

    pub fn set_launcher_drop_targets(
        &mut self,
        assign_rect: Option<egui::Rect>,
        remove_rect: Option<egui::Rect>,
    ) {
        self.assign_drop_rect = assign_rect;
        self.remove_drop_rect = remove_rect;
    }

    pub fn cancel_launcher_hold(&mut self) {
        self.launcher_hold = None;
        self.radial_palette = None;
    }

    pub fn update_launcher_gesture(&mut self, ctx: &egui::Context) {
        if !self.launcher_overlay_open {
            self.cancel_launcher_hold();
            return;
        }

        if let Some(hold) = &self.launcher_hold {
            if !ctx.input(|input| input.pointer.primary_down()) {
                self.launcher_hold = None;
            } else if hold.started_at.elapsed() >= Duration::from_millis(HOLD_TO_RADIAL_DELAY_MS) {
                let targets = self.radial_palette_targets(&hold.group_id);
                if targets.is_empty() {
                    self.launcher_hold = None;
                } else {
                    self.radial_palette = Some(RadialPaletteState {
                        group_id: hold.group_id.clone(),
                        origin: hold.origin,
                        hovered_entry_id: None,
                    });
                    self.launcher_hold = None;
                }
            }
        }

        let pointer_down = ctx.input(|input| input.pointer.primary_down());
        let pointer_released =
            ctx.input(|input| input.pointer.button_released(egui::PointerButton::Primary));
        let pointer_pos = ctx.input(|input| input.pointer.interact_pos());
        if let Some(mut palette) = self.radial_palette.take() {
            if let Some(pointer_pos) = pointer_pos {
                palette.hovered_entry_id = match self.state.settings.palette_interaction {
                    PaletteInteractionMode::DragRelease => {
                        radial_hover_target(self, &palette.group_id, palette.origin, pointer_pos)
                    }
                    PaletteInteractionMode::ClickSelect => {
                        radial_target_at_pointer(self, &palette, pointer_pos)
                    }
                };
                if let Some(entry_id) = palette.hovered_entry_id.as_deref() {
                    self.select_launcher_entry(entry_id);
                }
            }

            match self.state.settings.palette_interaction {
                PaletteInteractionMode::DragRelease => {
                    if pointer_down {
                        self.radial_palette = Some(palette);
                    } else if pointer_released {
                        if let Some(entry_id) = palette.hovered_entry_id {
                            self.select_launcher_entry(&entry_id);
                            self.activate_selected_launcher_entry();
                        } else if self.portal_mode {
                            self.pending_close = true;
                        } else {
                            self.radial_palette = Some(palette);
                        }
                    } else {
                        self.radial_palette = Some(palette);
                    }
                }
                PaletteInteractionMode::ClickSelect => {
                    if pointer_released {
                        if let Some(entry_id) = palette.hovered_entry_id {
                            self.select_launcher_entry(&entry_id);
                            self.activate_selected_launcher_entry();
                        } else if self.portal_mode {
                            self.pending_close = true;
                        } else {
                            self.radial_palette = Some(palette);
                        }
                    } else {
                        self.radial_palette = Some(palette);
                    }
                }
            }
        }
    }

    pub fn radial_palette_targets(&self, group_id: &str) -> Vec<String> {
        self.launcher_group_entry_ids(group_id)
            .into_iter()
            .take(RADIAL_ITEM_LIMIT)
            .collect()
    }

    pub fn ensure_preview_cache(&mut self, ctx: &egui::Context) {
        let Some(record) = self.selected_entry_record() else {
            self.preview_cache = None;
            return;
        };

        if self
            .preview_cache
            .as_ref()
            .is_some_and(|cache| cache.entry_id == record.entry.id)
        {
            return;
        }

        let content = crate::services::preview::load_preview_content(&record);
        let texture = match &content {
            PreviewContent::Image { image, .. } => Some(ctx.load_texture(
                format!("preview-{}", record.entry.id),
                image.clone(),
                egui::TextureOptions::LINEAR,
            )),
            _ => None,
        };

        self.preview_cache = Some(PreviewCache {
            entry_id: record.entry.id,
            content,
            texture,
        });
    }

    pub fn ensure_entry_icon(&mut self, ctx: &egui::Context, record: &EntryRecord) {
        if self.entry_icons.contains_key(&record.entry.id) {
            return;
        }

        let texture = crate::services::icons::load_icon_for_path(&record.entry.path).map(|image| {
            ctx.load_texture(
                format!("entry-icon-{}", record.entry.id),
                image,
                egui::TextureOptions::LINEAR,
            )
        });

        self.entry_icons.insert(
            record.entry.id.clone(),
            EntryIconCache {
                texture,
            },
        );
    }

    pub fn entry_icon_texture(&self, entry_id: &str) -> Option<&egui::TextureHandle> {
        self.entry_icons.get(entry_id)?.texture.as_ref()
    }

    pub fn category_name_or_unclassified(&self, category_id: Option<&str>) -> String {
        category_id
            .and_then(|id| self.state.categories.iter().find(|category| category.id == id))
            .map(|category| category.name.clone())
            .unwrap_or_else(|| "Unclassified".to_owned())
    }

    pub fn entry_index(&self, entry_id: &str) -> Option<usize> {
        self.entries.iter().position(|record| record.entry.id == entry_id)
    }

    pub fn add_category(&mut self) {
        let name = self.new_category_name.trim();
        if name.is_empty() {
            self.status_message = "Category name cannot be empty".to_owned();
            return;
        }

        let order = self
            .state
            .categories
            .iter()
            .map(|category| category.order)
            .max()
            .unwrap_or(0)
            + 1;

        self.state.categories.push(Category {
            id: format!("cat-{}", sanitize_id(name)),
            name: name.to_owned(),
            order,
            color_hex: None,
            icon_path: None,
        });
        self.new_category_name.clear();
        self.save_state();
    }

    pub fn create_category_desktop_portal(&mut self, category_id: &str) {
        let Some(category) = self
            .state
            .categories
            .iter()
            .find(|category| category.id == category_id)
            .cloned()
        else {
            self.status_message = "Category not found for desktop placement".to_owned();
            return;
        };

        match crate::actions::create_category_desktop_portal(
            &category.name,
            &category.id,
            category.icon_path.as_deref(),
        ) {
            Ok(path) => {
                self.status_message =
                    format!("Placed workspace folder on desktop: {}", path.display());
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }

    pub fn rename_category(&mut self, category_id: &str, new_name: String) {
        let mut changed = false;
        if let Some(category) = self
            .state
            .categories
            .iter_mut()
            .find(|category| category.id == category_id)
        {
            category.name = new_name;
            changed = true;
        }

        if changed {
            self.save_state();
        }
    }

    pub fn move_category(&mut self, category_id: &str, delta: i32) {
        let mut categories = self.sorted_categories().into_iter().cloned().collect::<Vec<_>>();
        let Some(index) = categories.iter().position(|category| category.id == category_id) else {
            return;
        };

        let new_index = if delta.is_negative() {
            index.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            (index + delta as usize).min(categories.len().saturating_sub(1))
        };

        if index == new_index {
            return;
        }

        let category = categories.remove(index);
        categories.insert(new_index, category);

        for (order, category) in categories.into_iter().enumerate() {
            if let Some(original) = self
                .state
                .categories
                .iter_mut()
                .find(|item| item.id == category.id)
            {
                original.order = order as u32;
            }
        }
        self.save_state();
    }

    pub fn delete_category(&mut self, category_id: &str) {
        self.state.categories.retain(|category| category.id != category_id);
        for record in &mut self.entries {
            if record.metadata.assigned_category_id.as_deref() == Some(category_id) {
                record.metadata.assigned_category_id = None;
                record.metadata.hidden = false;
                let _ = crate::actions::set_entry_hidden_on_disk(&record.entry, false);
            }
        }
        self.save_state();
    }

    pub fn assign_category(&mut self, index: usize, category_id: Option<String>) {
        let mut changed = false;
        let mut hidden_sync_result = None;
        if let Some(record) = self.entries.get_mut(index) {
            let assigned = category_id.is_some();
            record.metadata.assigned_category_id = category_id;
            record.metadata.hidden = assigned;
            hidden_sync_result =
                Some(crate::actions::set_entry_hidden_on_disk(&record.entry, assigned));
            changed = true;
        }

        if changed {
            self.save_state();
        }

        if let Some(Err(err)) = hidden_sync_result {
            self.set_status(err);
        }
    }

    pub fn set_custom_display_name(&mut self, index: usize, value: Option<String>) {
        let mut changed = false;
        if let Some(record) = self.entries.get_mut(index) {
            record.metadata.custom_display_name = value;
            changed = true;
        }

        if changed {
            self.save_state();
        }
    }

    pub fn set_hidden(&mut self, index: usize, hidden: bool) {
        let mut changed = false;
        let mut hidden_sync_result = None;
        if let Some(record) = self.entries.get_mut(index) {
            record.metadata.hidden = hidden;
            hidden_sync_result =
                Some(crate::actions::set_entry_hidden_on_disk(&record.entry, hidden));
            changed = true;
        }

        if changed {
            self.save_state();
        }

        if let Some(Err(err)) = hidden_sync_result {
            self.set_status(err);
        }
    }

    pub fn set_favorite(&mut self, index: usize, favorite: bool) {
        let mut changed = false;
        if let Some(record) = self.entries.get_mut(index) {
            record.metadata.favorite = favorite;
            changed = true;
        }

        if changed {
            self.save_state();
        }
    }

    pub fn set_tags_from_text(&mut self, index: usize, tags_text: &str) {
        let tags = tags_text
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(ToOwned::to_owned)
            .collect::<BTreeSet<_>>();

        let mut changed = false;
        if let Some(record) = self.entries.get_mut(index) {
            record.metadata.tags = tags;
            changed = true;
        }

        if changed {
            self.save_state();
        }
    }

    pub fn record_open(&mut self, index: usize) {
        let mut changed = false;
        if let Some(record) = self.entries.get_mut(index) {
            record.metadata.last_opened_unix_secs = Some(now_unix_secs());
            changed = true;
        }

        if changed {
            self.save_state();
        }

        if self.portal_mode {
            self.pending_close = true;
        }
    }

    pub fn set_category_icon_path(&mut self, category_id: &str, value: Option<String>) {
        let normalized = value.and_then(|path| {
            let trimmed = path.trim().to_owned();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

        if let Some(category) = self
            .state
            .categories
            .iter_mut()
            .find(|category| category.id == category_id)
        {
            category.icon_path = normalized;
            self.save_state();
        }
    }

    pub fn set_palette_interaction_mode(&mut self, mode: PaletteInteractionMode) {
        self.state.settings.palette_interaction = mode;
        self.save_state();
    }

    pub fn set_close_to_background(&mut self, enabled: bool) {
        self.state.settings.close_to_background = enabled;
        self.background_mode_enabled = enabled;
        self.save_state();
    }

    pub fn set_start_hidden_in_background(&mut self, enabled: bool) {
        self.state.settings.start_hidden_in_background = enabled;
        self.save_state();
    }

    pub fn set_launch_at_sign_in(&mut self, enabled: bool) {
        match crate::actions::set_launch_at_sign_in(enabled) {
            Ok(path) => {
                self.state.settings.launch_at_sign_in = enabled;
                self.save_state();
                self.status_message = if let Some(path) = path {
                    if enabled {
                        format!("Enabled launch at sign-in: {}", path.display())
                    } else {
                        format!("Disabled launch at sign-in: {}", path.display())
                    }
                } else if enabled {
                    "Launch at sign-in is not available on this platform".to_owned()
                } else {
                    "Launch at sign-in disabled".to_owned()
                };
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }
}

impl eframe::App for DesktopOrganizerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        sync_background_restore_from_os(ctx, self);
        handle_global_shortcuts(ctx, self);
        self.poll_hotkey();
        self.poll_tray();
        self.poll_watcher();
        self.poll_updates();
        self.process_launcher_file_drop(ctx);
        self.process_internal_drag_drop(ctx);
        self.process_pending_launcher_actions();
        self.update_launcher_gesture(ctx);
        intercept_close_for_background(ctx, self);
        sync_launcher_window_mode(ctx, self);
        close_popup_when_focus_lost(ctx, self);

        if self.launcher_hold.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        if !self.launcher_overlay_open {
            egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Desktop Organizer");
                    ui.separator();
                    ui.selectable_value(&mut self.view, AppView::Manager, "Manager");
                    ui.selectable_value(&mut self.view, AppView::Launcher, "Launcher");
                    if ui.button("Quick Launcher").clicked() {
                        self.restore_from_background();
                        self.open_launcher_overlay();
                    }
                    let mut background_enabled = self.background_mode_enabled;
                    if ui.checkbox(&mut background_enabled, "Background").changed() {
                        self.set_close_to_background(background_enabled);
                    }
                    if ui.button("Hide").clicked() {
                        self.hide_to_background();
                    }
                    if ui.button("Rescan").clicked() {
                        self.refresh_scan();
                    }
                    if ui.button("Save").clicked() {
                        self.save_state();
                    }
                });
            });

            egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
                ui.label(&self.status_message);
            });
        }

        egui::CentralPanel::default()
            .frame(if self.portal_mode {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(18, 22, 30))
                    .inner_margin(egui::Margin::same(16))
            } else if self.launcher_overlay_open {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(18, 22, 30))
                    .inner_margin(egui::Margin::same(18))
            } else {
                egui::Frame::new()
            })
            .show(ctx, |ui| match self.view {
                AppView::Manager => manager::render(ui, self),
                AppView::Launcher => launcher::render(ui, self),
            });

        self.process_pending_launcher_actions();

        if self.preview_open {
            preview::render_viewport(ctx, self);
        }

        if self.tray_menu_open {
            render_tray_menu_viewport(ctx, self);
        }

        if self.pending_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn sync_launcher_window_mode(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    let next_mode = if app.background_hidden {
        WindowModeState::Background
    } else if app.portal_mode {
        WindowModeState::Portal
    } else if app.launcher_overlay_open {
        WindowModeState::Launcher
    } else {
        WindowModeState::Manager
    };

    if app.last_window_mode == Some(next_mode) {
        return;
    }
    app.last_window_mode = Some(next_mode);

    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));

    if next_mode == WindowModeState::Background {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(WindowLevel::Normal));
        return;
    }

    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));

    if app.portal_mode {
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(PORTAL_WINDOW_SIZE));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(PORTAL_WINDOW_SIZE));
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(PORTAL_WINDOW_SIZE));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);

        if let Some(anchor) = app.portal_anchor_screen_pos {
            let origin = portal_palette_origin();
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                egui::pos2((anchor.x - origin.x).max(0.0), (anchor.y - origin.y).max(0.0)),
            ));
        }
    } else if app.launcher_overlay_open {
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(880.0, 640.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(760.0, 520.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(980.0, 760.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);

        if let Some(position) = centered_popup_position(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
        }
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(WindowLevel::Normal));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1280.0, 820.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(960.0, 640.0)));
    }
}

fn sync_background_restore_from_os(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    if !app.background_hidden {
        return;
    }

    if ctx.input(|input| input.viewport().minimized) == Some(false) {
        app.background_hidden = false;
        app.view = AppView::Manager;
        app.tray_menu_open = false;
    }
}

fn centered_popup_position(ctx: &egui::Context) -> Option<egui::Pos2> {
    let viewport = ctx.input(|input| input.viewport().clone());
    let outer_rect = viewport.outer_rect?;

    if let Some(monitor_size) = viewport.monitor_size {
        let popup_size = egui::vec2(880.0, 640.0);
        let x = ((monitor_size.x - popup_size.x) * 0.5).max(0.0);
        let y = ((monitor_size.y - popup_size.y) * 0.18).max(0.0);
        return Some(egui::pos2(x, y));
    }

    Some(egui::pos2(
        outer_rect.center().x - 440.0,
        outer_rect.center().y - 320.0,
    ))
}

fn close_popup_when_focus_lost(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    if (!app.launcher_overlay_open && !app.portal_mode) || app.preview_open {
        return;
    }

    // When a category is open, keep the launcher alive so Explorer drag/drop
    // can complete without focus-loss closing the window mid-gesture.
    if app.launcher_category_filter.is_some() {
        return;
    }

    if app.is_external_drag_active(ctx) || app.is_external_drag_grace_active() {
        return;
    }

    if app.portal_mode {
        if app
            .portal_opened_at
            .is_some_and(|opened_at| opened_at.elapsed() < Duration::from_millis(350))
        {
            return;
        }

        let focused = ctx.input(|input| input.viewport().focused);
        if focused == Some(false) {
            app.pending_close = true;
        }
        return;
    }

    let focused = ctx.input(|input| input.viewport().focused);
    if focused == Some(false) {
        app.close_launcher_overlay();
    }
}

fn normalize_path_for_match(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn intercept_close_for_background(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    let close_requested = ctx.input(|input| input.viewport().close_requested());
    if !close_requested || !app.background_mode_enabled || app.force_quit {
        return;
    }

    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    app.hide_to_background();
}

fn handle_global_shortcuts(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    let toggle_launcher = ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::K));
    if toggle_launcher && !app.portal_mode {
        app.toggle_launcher_overlay();
    }

    let wants_keyboard_input = ctx.wants_keyboard_input();
    let space = ctx.input(|input| input.key_pressed(egui::Key::Space));
    if space && !wants_keyboard_input {
        app.toggle_preview();
    }

    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    if escape {
        if app.preview_open {
            app.close_preview();
            app.preview_cache = None;
        } else if app.launcher_overlay_open {
            app.close_launcher_overlay();
        }
        return;
    }

    if !app.launcher_overlay_open {
        let enter = ctx.input(|input| input.key_pressed(egui::Key::Enter));
        if enter && app.preview_open {
            app.activate_selected_entry();
        }
        return;
    }

    let arrow_down = ctx.input(|input| input.key_pressed(egui::Key::ArrowDown));
    if arrow_down {
        app.move_launcher_selection(1);
    }

    let arrow_up = ctx.input(|input| input.key_pressed(egui::Key::ArrowUp));
    if arrow_up {
        app.move_launcher_selection(-1);
    }

    let enter = ctx.input(|input| input.key_pressed(egui::Key::Enter));
    if enter {
        app.activate_selected_launcher_entry();
    }
}

fn portal_palette_origin() -> egui::Pos2 {
    PORTAL_PALETTE_ORIGIN
}

fn render_tray_menu_viewport(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    let Some(position) = app.tray_menu_screen_pos else {
        app.tray_menu_open = false;
        return;
    };

    let viewport_id = egui::ViewportId::from_hash_of("tray_menu_viewport");
    let mut close_requested = false;

    ctx.show_viewport_immediate(
        viewport_id,
        egui::ViewportBuilder::default()
            .with_title("Tray Menu")
            .with_decorations(false)
            .with_inner_size([220.0, 212.0])
            .with_resizable(false)
            .with_always_on_top()
            .with_position(position),
        |menu_ctx, _class| {
            if menu_ctx.input(|input| input.viewport().close_requested()) {
                close_requested = true;
            }

            let focused = menu_ctx.input(|input| input.viewport().focused);
            if focused == Some(false) {
                close_requested = true;
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(19, 24, 33))
                        .inner_margin(egui::Margin::same(12)),
                )
                .show(menu_ctx, |ui| {
                    ui.heading("Desktop Organizer");
                    ui.add_space(8.0);

                    if ui.button("Open Manager").clicked() {
                        app.restore_from_background();
                        app.view = AppView::Manager;
                        app.launcher_overlay_open = false;
                        close_requested = true;
                    }
                    if ui.button("Open Launcher").clicked() {
                        app.restore_from_background();
                        app.open_launcher_overlay();
                        close_requested = true;
                    }
                    if ui.button("Settings").clicked() {
                        app.restore_from_background();
                        app.view = AppView::Manager;
                        app.manager_section = ManagerSection::Settings;
                        app.launcher_overlay_open = false;
                        close_requested = true;
                    }
                    if ui.button("Hide to Background").clicked() {
                        app.hide_to_background();
                        close_requested = true;
                    }
                    if ui.button("Quit").clicked() {
                        app.request_quit();
                        close_requested = true;
                    }
                });
        },
    );

    if close_requested {
        app.tray_menu_open = false;
    }
}

fn build_entry_records(entries: Vec<DesktopEntry>, state: &PersistedState) -> Vec<EntryRecord> {
    let metadata = metadata_map(state);

    entries
        .into_iter()
        .map(|entry| {
            let entry_metadata = metadata.get(&entry.id).cloned().unwrap_or_default();
            EntryRecord {
                entry,
                metadata: entry_metadata,
            }
        })
        .collect()
}

fn sanitize_id(name: &str) -> String {
    let lowered = name.trim().to_ascii_lowercase();
    let cleaned = lowered
        .chars()
        .map(|char| if char.is_ascii_alphanumeric() { char } else { '-' })
        .collect::<String>();
    cleaned.trim_matches('-').to_owned()
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn reconcile_entry_metadata(previous: &[EntryRecord], current: &mut [EntryRecord]) {
    let mut available_previous = previous.to_vec();

    for current_record in current.iter_mut() {
        if available_previous
            .iter()
            .any(|previous_record| previous_record.entry.id == current_record.entry.id)
        {
            continue;
        }

        let Some((index, previous_record)) = available_previous
            .iter()
            .enumerate()
            .find(|(_, previous_record)| likely_same_entry(previous_record, current_record))
        else {
            continue;
        };

        if current_record.metadata == EntryMetadata::default() {
            current_record.metadata = previous_record.metadata.clone();
        }
        available_previous.remove(index);
    }
}

fn likely_same_entry(previous: &EntryRecord, current: &EntryRecord) -> bool {
    if previous.entry.id == current.entry.id {
        return true;
    }

    if previous.entry.root != current.entry.root || previous.entry.kind != current.entry.kind {
        return false;
    }

    if previous.entry.extension != current.entry.extension {
        return false;
    }

    let same_parent = previous.entry.path.parent() == current.entry.path.parent();
    let same_size = previous.entry.size_bytes == current.entry.size_bytes;
    let same_modified = previous.entry.modified_unix_secs == current.entry.modified_unix_secs;
    let same_target = previous.entry.target_path == current.entry.target_path
        && previous.entry.target_url == current.entry.target_url;

    (same_parent && same_size && same_modified) || (same_size && same_modified && same_target)
}

fn radial_hover_target(
    app: &DesktopOrganizerApp,
    group_id: &str,
    origin: egui::Pos2,
    pointer_pos: egui::Pos2,
) -> Option<String> {
    let targets = app.radial_palette_targets(group_id);
    if targets.is_empty() {
        return None;
    }

    let delta = pointer_pos - origin;
    let distance = delta.length();
    if distance < 46.0 {
        return None;
    }

    let mut angle = delta.angle();
    if angle < 0.0 {
        angle += std::f32::consts::TAU;
    }

    let slice = std::f32::consts::TAU / targets.len() as f32;
    let index = ((angle + slice * 0.5) / slice).floor() as usize % targets.len();
    targets.get(index).cloned()
}

pub fn radial_target_at_pointer(
    app: &DesktopOrganizerApp,
    palette: &RadialPaletteState,
    pointer_pos: egui::Pos2,
) -> Option<String> {
    let targets = app.radial_palette_targets(&palette.group_id);
    if targets.is_empty() {
        return None;
    }

    let radius = 118.0;
    for (index, entry_id) in targets.iter().enumerate() {
        let angle = (index as f32 / targets.len() as f32) * std::f32::consts::TAU;
        let center = palette.origin + egui::vec2(angle.cos() * radius, angle.sin() * radius);
        if center.distance(pointer_pos) <= 36.0 {
            return Some(entry_id.clone());
        }
    }

    None
}
