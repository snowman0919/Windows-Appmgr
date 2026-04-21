use crate::actions;
use crate::app::{DesktopOrganizerApp, ManagerSection};
use crate::model::{EntryKind, PaletteInteractionMode};
use crate::services::search;
use egui::{Color32, RichText, Ui};

pub fn render(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    apply_manager_style(ui);

    let width = ui.available_width();
    let side_margin = 24.0_f32.min((width * 0.04).max(12.0));
    let margin = egui::Margin::symmetric(side_margin as i8, 0);

    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width((width - side_margin * 2.0).max(320.0));
        ui.set_height(ui.available_height());

        render_action_bar(ui, app);
        ui.add_space(6.0);
        render_compact_stats(ui, app);
        ui.add_space(8.0);
        render_tabs(ui, app);
        ui.add_space(8.0);

        let scroll_height = ui.available_height();
        egui::ScrollArea::vertical()
            .id_salt(("manager_scroll", app.manager_section))
            .auto_shrink([false, false])
            .max_height(scroll_height)
            .show(ui, |ui| match app.manager_section {
                ManagerSection::Categories => render_categories(ui, app),
                ManagerSection::Entries => render_entries(ui, app),
                ManagerSection::Settings => render_settings(ui, app),
            });
    });
}

fn render_action_bar(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    ui.horizontal_wrapped(|ui| {
        if ui.button("Quick Launcher").clicked() {
            app.open_launcher_overlay();
        }
        if ui.button("Rescan").clicked() {
            app.refresh_scan();
        }
    });
}

fn render_compact_stats(ui: &mut Ui, app: &DesktopOrganizerApp) {
    let folders = app.state.categories.len();
    let items = app.entries.len();
    let unclassified = app.launcher_group_entry_ids(crate::app::UNCLASSIFIED_GROUP_ID).len();
    let pinned = app.entries.iter().filter(|record| record.metadata.favorite).count();

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("Folders {folders}")).color(Color32::from_rgb(160, 174, 196)));
        ui.separator();
        ui.label(RichText::new(format!("Items {items}")).color(Color32::from_rgb(160, 174, 196)));
        ui.separator();
        ui.label(RichText::new(format!("Unclassified {unclassified}")).color(Color32::from_rgb(160, 174, 196)));
        ui.separator();
        ui.label(RichText::new(format!("Pinned {pinned}")).color(Color32::from_rgb(160, 174, 196)));
    });
}

fn render_tabs(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    ui.horizontal_wrapped(|ui| {
        section_button(ui, app, ManagerSection::Categories, "Folders");
        section_button(ui, app, ManagerSection::Entries, "Files");
        section_button(ui, app, ManagerSection::Settings, "Settings");
    });
}

fn render_categories(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("New Folder").strong());
            ui.add(
                egui::TextEdit::singleline(&mut app.new_category_name)
                    .desired_width((ui.available_width() - 56.0).clamp(180.0, 420.0))
                    .hint_text("e.g. Development, School, Games"),
            );
            if ui.button("Add").clicked() {
                app.add_category();
            }
        });
    });

    ui.add_space(10.0);

    for category in app.sorted_categories().into_iter().cloned().collect::<Vec<_>>() {
        let mut name = category.name.clone();
        let mut icon_path = category.icon_path.clone().unwrap_or_default();

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&category.name).strong());
                ui.separator();
                ui.label(format!("{} items", app.launcher_group_entry_ids(&category.id).len()));
            });

            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                ui.label("Name");
                let input_width = (ui.available_width() - 8.0).clamp(180.0, 620.0);
                if ui
                    .add(egui::TextEdit::singleline(&mut name).desired_width(input_width))
                    .changed()
                {
                    app.rename_category(&category.id, name.clone());
                }
            });

            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.label("Portal icon");
                let input_width = (ui.available_width() - 92.0).clamp(180.0, 620.0);
                let icon_changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut icon_path)
                            .desired_width(input_width)
                            .hint_text("Optional .ico/.exe/.lnk path"),
                    )
                    .changed();

                if ui.button("Browse").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Icons", &["ico", "exe", "lnk", "png"])
                        .pick_file()
                    {
                        icon_path = path.display().to_string();
                        app.set_category_icon_path(&category.id, Some(icon_path.clone()));
                    }
                }

                if icon_changed {
                    let value = if icon_path.trim().is_empty() {
                        None
                    } else {
                        Some(icon_path.clone())
                    };
                    app.set_category_icon_path(&category.id, value);
                }
            });

            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                if ui.button("Place on Desktop").clicked() {
                    app.create_category_desktop_portal(&category.id);
                }
                if ui.button("Open Folder").clicked() {
                    app.open_launcher_overlay();
                    app.open_launcher_group(category.id.clone());
                }
                if ui.button("Up").clicked() {
                    app.move_category(&category.id, -1);
                }
                if ui.button("Down").clicked() {
                    app.move_category(&category.id, 1);
                }
                if ui.button("Delete").clicked() {
                    app.delete_category(&category.id);
                }
            });
        });
        ui.add_space(10.0);
    }
}

fn render_entries(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Search").strong());
            ui.add(
                egui::TextEdit::singleline(&mut app.manager_query)
                    .desired_width((ui.available_width() - 8.0).clamp(180.0, 420.0))
                    .hint_text("Search name, path, tags"),
            );
        });
    });

    ui.add_space(10.0);

    let entry_ids = app
        .entries
        .iter()
        .filter(|record| search::matches_query(record, &app.manager_query))
        .map(|record| record.entry.id.clone())
        .collect::<Vec<_>>();

    for entry_id in entry_ids {
        let Some(index) = app.entry_index(&entry_id) else {
            continue;
        };
        let record = app.entries[index].clone();
        app.ensure_entry_icon(ui.ctx(), &record);

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(texture) = app.entry_icon_texture(&entry_id) {
                    ui.image((texture.id(), egui::vec2(20.0, 20.0)));
                } else {
                    ui.label(kind_badge(&record.entry.kind));
                }
                ui.label(RichText::new(record.display_name()).strong());
                ui.label(kind_badge(&record.entry.kind));
            });

            ui.add_space(3.0);
            ui.label(
                RichText::new(record.entry.path.display().to_string())
                    .color(Color32::from_rgb(150, 164, 184)),
            );
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                let mut category_id = record.metadata.assigned_category_id.clone();
                ui.label("Folder");
                egui::ComboBox::from_id_salt(("entry_category", &entry_id))
                    .width((ui.available_width() - 8.0).clamp(160.0, 320.0))
                    .selected_text(app.category_name_or_unclassified(category_id.as_deref()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut category_id, None, "Unclassified");
                        for category in app.sorted_categories().into_iter().cloned() {
                            ui.selectable_value(
                                &mut category_id,
                                Some(category.id.clone()),
                                &category.name,
                            );
                        }
                    });
                if category_id != record.metadata.assigned_category_id {
                    app.assign_category(index, category_id);
                }
            });

            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                let mut custom_name = record.metadata.custom_display_name.clone().unwrap_or_default();
                ui.label("Display");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut custom_name)
                            .desired_width((ui.available_width() * 0.45).clamp(160.0, 320.0)),
                    )
                    .changed()
                {
                    let value = if custom_name.trim().is_empty() {
                        None
                    } else {
                        Some(custom_name)
                    };
                    app.set_custom_display_name(index, value);
                }

                let mut tags_text = record.metadata.tags.iter().cloned().collect::<Vec<_>>().join(", ");
                ui.label("Tags");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut tags_text)
                            .desired_width((ui.available_width() - 8.0).clamp(160.0, 360.0)),
                    )
                    .changed()
                {
                    app.set_tags_from_text(index, &tags_text);
                }
            });

            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                let mut hidden = record.metadata.hidden;
                if ui.checkbox(&mut hidden, "Hidden").changed() {
                    app.set_hidden(index, hidden);
                }
                let mut favorite = record.metadata.favorite;
                if ui.checkbox(&mut favorite, "Pinned").changed() {
                    app.set_favorite(index, favorite);
                }
                if record.metadata.assigned_category_id.is_some()
                    && ui.button("Show on Desktop").clicked()
                {
                    app.assign_category(index, None);
                }
                if ui.button("Preview").clicked() {
                    app.select_entry(&entry_id);
                    app.open_preview();
                }
                if ui.button("Open").clicked() {
                    if let Err(err) = actions::open_entry(&record.entry, &record.metadata) {
                        app.set_status(err);
                    } else {
                        app.record_open(index);
                    }
                }
                if ui.button("Location").clicked() {
                    if let Err(err) = actions::open_file_location(&record.entry) {
                        app.set_status(err);
                    }
                }
            });
        });
        ui.add_space(10.0);
    }
}

fn render_settings(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    card(ui, |ui| {
        ui.label(RichText::new("Palette Selection").strong());
        let mut mode = app.state.settings.palette_interaction;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut mode, PaletteInteractionMode::DragRelease, "Drag and release");
            ui.selectable_value(&mut mode, PaletteInteractionMode::ClickSelect, "Click target");
        });
        if mode != app.state.settings.palette_interaction {
            app.set_palette_interaction_mode(mode);
        }
    });

    ui.add_space(10.0);

    card(ui, |ui| {
        ui.label(RichText::new("Background").strong());

        let mut close_to_background = app.state.settings.close_to_background;
        if ui.checkbox(&mut close_to_background, "Keep running when the window is closed").changed()
        {
            app.set_close_to_background(close_to_background);
        }

        let mut start_hidden = app.state.settings.start_hidden_in_background;
        if ui.checkbox(&mut start_hidden, "Start hidden in background").changed() {
            app.set_start_hidden_in_background(start_hidden);
        }

        let mut launch_at_sign_in = app.state.settings.launch_at_sign_in;
        if ui.checkbox(&mut launch_at_sign_in, "Launch automatically at sign-in").changed() {
            app.set_launch_at_sign_in(launch_at_sign_in);
        }

        ui.horizontal_wrapped(|ui| {
            if ui.button("Hide Now").clicked() {
                app.hide_to_background();
            }
            if ui.button("Open Launcher").clicked() {
                app.restore_from_background();
                app.open_launcher_overlay();
            }
        });
    });
}

fn card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::group(ui.style())
        .fill(Color32::from_rgb(24, 31, 43))
        .corner_radius(16.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, add_contents);
}

fn apply_manager_style(ui: &mut Ui) {
    let visuals = &mut ui.style_mut().visuals;
    visuals.panel_fill = Color32::from_rgb(17, 21, 29);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(20, 25, 34);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(25, 31, 42);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(36, 45, 60);
    visuals.widgets.active.bg_fill = Color32::from_rgb(53, 77, 120);
    visuals.selection.bg_fill = Color32::from_rgb(55, 92, 147);
}

fn section_button(ui: &mut Ui, app: &mut DesktopOrganizerApp, section: ManagerSection, label: &str) {
    let selected = app.manager_section == section;
    if ui.add(egui::Button::new(label).selected(selected)).clicked() {
        app.manager_section = section;
    }
}

fn kind_badge(kind: &EntryKind) -> RichText {
    let (label, color) = match kind {
        EntryKind::Shortcut => ("[LNK]", Color32::from_rgb(110, 190, 255)),
        EntryKind::Executable => ("[EXE]", Color32::from_rgb(255, 150, 110)),
        EntryKind::Folder => ("[DIR]", Color32::from_rgb(245, 210, 92)),
        EntryKind::Document => ("[DOC]", Color32::from_rgb(155, 220, 140)),
        EntryKind::Url => ("[URL]", Color32::from_rgb(190, 155, 255)),
        EntryKind::Other => ("[ETC]", Color32::from_rgb(160, 170, 180)),
    };
    RichText::new(label).color(color).strong()
}
