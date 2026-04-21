use crate::actions;
use crate::app::{DesktopOrganizerApp, UNCLASSIFIED_GROUP_ID};
use crate::model::EntryKind;
use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, Ui};

pub fn render(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    apply_launcher_style(ui);

    if app.portal_mode {
        render_portal_palette(ui, app);
        return;
    }

    render_standard_launcher(ui, app);
}

fn render_standard_launcher(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    ui.horizontal(|ui| {
        ui.heading("Launcher");
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.launcher_query)
                .desired_width(260.0)
                .hint_text("Search items"),
        );
        if ui.button("All").clicked() {
            app.close_launcher_group();
        }
        if let Some(group_id) = app.launcher_category_filter.clone() {
            ui.label(
                RichText::new(app.launcher_group_title(&group_id))
                    .color(Color32::from_rgb(160, 176, 201)),
            );
            if ui.button("Back").clicked() {
                app.close_launcher_group();
            }
        }
    });

    ui.add_space(10.0);

    if app.launcher_category_filter.is_none() {
        ui.horizontal_wrapped(|ui| {
            if category_chip(
                ui,
                "Unclassified",
                app.launcher_group_entry_ids(UNCLASSIFIED_GROUP_ID).len(),
            )
            .clicked()
            {
                app.open_launcher_group(UNCLASSIFIED_GROUP_ID.to_owned());
            }

            for category in app.sorted_categories().into_iter().cloned().collect::<Vec<_>>() {
                if category_chip(ui, &category.name, app.launcher_group_entry_ids(&category.id).len())
                    .clicked()
                {
                    app.open_launcher_group(category.id);
                }
            }
        });
        ui.add_space(12.0);
    }

    let entry_ids = if let Some(group_id) = app.launcher_category_filter.as_deref() {
        app.launcher_group_entry_ids(group_id)
    } else {
        app.launcher_matching_entry_ids()
    };

    if let Some(group_id) = app.launcher_category_filter.clone() {
        render_drop_target_hint(ui, app, &group_id);
        ui.add_space(10.0);
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        for entry_id in entry_ids {
            render_entry_row(ui, app, &entry_id);
            ui.add_space(8.0);
        }
    });
}

fn render_drop_target_hint(ui: &mut Ui, app: &mut DesktopOrganizerApp, group_id: &str) {
    let drag_active = ui.input(|input| !input.raw.hovered_files.is_empty());
    let pointer_pos = ui.input(|input| input.pointer.latest_pos().or(input.pointer.hover_pos()));
    let internal_drag_active = app.entry_dragged_id.is_some();

    ui.horizontal(|ui| {
        let assign_response = egui::Frame::group(ui.style())
            .fill(if drag_active || internal_drag_active {
                if pointer_pos
                    .zip(app.assign_drop_rect.map(|rect| rect.expand2(egui::vec2(14.0, 18.0))))
                    .is_some_and(|(pos, rect)| rect.contains(pos))
                {
                    Color32::from_rgb(34, 60, 92)
                } else {
                    Color32::from_rgb(22, 27, 37)
                }
            } else {
                Color32::from_rgb(22, 27, 37)
            })
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width() * 0.5 - 6.0);
                ui.label(
                    RichText::new(format!(
                        "Drop to keep items inside {}",
                        app.launcher_group_title(group_id)
                    ))
                    .strong(),
                );
            })
            .response;

        ui.add_space(8.0);

        let remove_response = egui::Frame::group(ui.style())
            .fill(if internal_drag_active || drag_active {
                if pointer_pos
                    .zip(app.expanded_remove_drop_rect())
                    .is_some_and(|(pos, rect)| rect.contains(pos))
                {
                    Color32::from_rgb(76, 56, 35)
                } else {
                    Color32::from_rgb(44, 35, 28)
                }
            } else {
                Color32::from_rgb(22, 27, 37)
            })
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Drop to remove from folder and show on desktop").strong());
            })
            .response;

        app.set_launcher_drop_targets(Some(assign_response.rect), Some(remove_response.rect));
    });
}

fn render_entry_row(ui: &mut Ui, app: &mut DesktopOrganizerApp, entry_id: &str) {
    let Some(index) = app.entry_index(entry_id) else {
        return;
    };
    let record = app.entries[index].clone();
    app.ensure_entry_icon(ui.ctx(), &record);

    egui::Frame::group(ui.style())
        .fill(if app.selected_entry_id.as_deref() == Some(entry_id) {
            Color32::from_rgb(34, 52, 84)
        } else {
            Color32::from_rgb(24, 31, 43)
        })
        .corner_radius(14.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(texture) = app.entry_icon_texture(entry_id) {
                    ui.image((texture.id(), egui::vec2(22.0, 22.0)));
                } else {
                    ui.label(kind_badge(&record.entry.kind));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(record.display_name()).strong());
                    ui.label(
                        RichText::new(record.entry.path.display().to_string())
                            .color(Color32::from_rgb(150, 164, 184)),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open").clicked() {
                        app.select_launcher_entry(entry_id);
                        if let Err(err) = actions::open_entry(&record.entry, &record.metadata) {
                            app.set_status(err);
                        } else {
                            app.record_open(index);
                            app.close_launcher_overlay();
                        }
                    }
                    if app.launcher_category_filter.is_some()
                        && record.metadata.assigned_category_id.is_some()
                        && ui.button("Show on Desktop").clicked()
                    {
                        app.assign_category(index, None);
                    }
                    ui.label(kind_badge(&record.entry.kind));
                });
            });

            let response = ui.interact(
                ui.min_rect(),
                ui.id().with(("launcher_row", entry_id)),
                Sense::click_and_drag(),
            );
            if response.clicked() {
                app.select_launcher_entry(entry_id);
            }
            if response.drag_started() || response.dragged() {
                app.entry_dragged_id = Some(entry_id.to_owned());
                app.select_launcher_entry(entry_id);
            }
            if response.double_clicked() {
                app.select_launcher_entry(entry_id);
                if let Err(err) = actions::open_entry(&record.entry, &record.metadata) {
                    app.set_status(err);
                } else {
                    app.record_open(index);
                    app.close_launcher_overlay();
                }
            }
            if response.drag_stopped() {
                if app.entry_dragged_id.as_deref() == Some(entry_id)
                    && app.is_pointer_over_remove_drop_zone(
                        ui.input(|input| input.pointer.latest_pos().or(input.pointer.hover_pos())),
                    )
                {
                    app.assign_category(index, None);
                    app.entry_dragged_id = None;
                    app.set_status(
                        "Removed item from folder and restored it on the desktop".to_owned(),
                    );
                }
            }
        });
}

fn render_portal_palette(ui: &mut Ui, app: &mut DesktopOrganizerApp) {
    let Some(palette) = app.radial_palette.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label("No items in this folder.");
        });
        return;
    };

    let targets = app.radial_palette_targets(&palette.group_id);
    if targets.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label("No items in this folder.");
        });
        return;
    }

    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.rect_filled(rect, 24.0, Color32::from_rgb(18, 22, 30));
    painter.rect_stroke(
        rect,
        24.0,
        Stroke::new(1.0, Color32::from_rgb(52, 63, 80)),
        egui::epaint::StrokeKind::Outside,
    );

    let top_center = rect.center_top() + egui::vec2(0.0, 12.0);
    painter.text(
        top_center,
        Align2::CENTER_TOP,
        app.launcher_group_title(&palette.group_id),
        FontId::proportional(18.0),
        Color32::from_rgb(235, 239, 245),
    );
    painter.text(
        top_center + egui::vec2(0.0, 22.0),
        Align2::CENTER_TOP,
        match app.state.settings.palette_interaction {
            crate::model::PaletteInteractionMode::DragRelease => {
                "Drag toward an icon and release"
            }
            crate::model::PaletteInteractionMode::ClickSelect => "Click an icon to launch",
        },
        FontId::proportional(13.0),
        Color32::from_rgb(154, 168, 187),
    );

    let radius = 98.0;
    for (index, entry_id) in targets.iter().enumerate() {
        let Some(record_index) = app.entry_index(entry_id) else {
            continue;
        };
        let record = app.entries[record_index].clone();
        app.ensure_entry_icon(ui.ctx(), &record);

        let angle = (index as f32 / targets.len() as f32) * std::f32::consts::TAU;
        let center = palette.origin + egui::vec2(angle.cos() * radius, angle.sin() * radius);
        let active = palette.hovered_entry_id.as_deref() == Some(entry_id.as_str());
        let bubble_radius = if active { 30.0 } else { 27.0 };

        painter.circle_filled(
            center,
            bubble_radius,
            if active {
                Color32::from_rgb(69, 112, 192)
            } else {
                Color32::from_rgb(36, 44, 58)
            },
        );
        painter.circle_stroke(
            center,
            bubble_radius,
            Stroke::new(1.5, Color32::from_rgb(95, 112, 138)),
        );

        if let Some(texture) = app.entry_icon_texture(entry_id) {
            let icon_rect = egui::Rect::from_center_size(center, egui::vec2(24.0, 24.0));
            painter.image(
                texture.id(),
                icon_rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                glyph(&record.entry.kind),
                FontId::proportional(17.0),
                kind_color(&record.entry.kind),
            );
        }

        painter.text(
            center + egui::vec2(0.0, 36.0),
            Align2::CENTER_CENTER,
            truncate(record.display_name(), 14),
            FontId::proportional(12.0),
            Color32::from_rgb(228, 233, 241),
        );

        let hit_rect = egui::Rect::from_center_size(center, egui::vec2(76.0, 84.0));
        let response = ui.interact(
            hit_rect,
            ui.id().with(("portal_palette_item", entry_id)),
            Sense::click(),
        );
        response.context_menu(|ui| {
            ui.label(RichText::new(record.display_name()).strong());
            if ui.button("Open").clicked() {
                app.select_launcher_entry(entry_id);
                app.activate_selected_launcher_entry();
                ui.close_menu();
            }
            if record.metadata.assigned_category_id.is_some()
                && ui.button("Show on Desktop").clicked()
            {
                app.pending_show_on_desktop_entry_id = Some(entry_id.clone());
                ui.ctx().request_repaint();
                ui.close_menu();
            }
        });
    }

    painter.circle_filled(palette.origin, 34.0, Color32::from_rgb(28, 34, 45));
    painter.circle_stroke(
        palette.origin,
        34.0,
        Stroke::new(1.5, Color32::from_rgb(86, 101, 125)),
    );
    painter.text(
        palette.origin,
        Align2::CENTER_CENTER,
        "ESC",
        FontId::proportional(14.0),
        Color32::from_rgb(220, 226, 235),
    );

    if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
        painter.line_segment(
            [palette.origin, pointer],
            Stroke::new(2.0, Color32::from_rgb(108, 138, 196)),
        );
    }
}

fn category_chip(ui: &mut Ui, label: &str, count: usize) -> egui::Response {
    ui.add(egui::Button::new(format!("{label} ({count})")))
}

fn apply_launcher_style(ui: &mut Ui) {
    let visuals = &mut ui.style_mut().visuals;
    visuals.panel_fill = Color32::from_rgb(16, 20, 28);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(20, 26, 36);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 31, 43);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(35, 45, 60);
    visuals.widgets.active.bg_fill = Color32::from_rgb(53, 77, 122);
}

fn kind_badge(kind: &EntryKind) -> RichText {
    RichText::new(match kind {
        EntryKind::Shortcut => "Shortcut",
        EntryKind::Executable => "Executable",
        EntryKind::Folder => "Folder",
        EntryKind::Document => "Document",
        EntryKind::Url => "URL",
        EntryKind::Other => "Other",
    })
    .color(kind_color(kind))
}

fn kind_color(kind: &EntryKind) -> Color32 {
    match kind {
        EntryKind::Shortcut => Color32::from_rgb(114, 197, 255),
        EntryKind::Executable => Color32::from_rgb(255, 156, 118),
        EntryKind::Folder => Color32::from_rgb(244, 206, 92),
        EntryKind::Document => Color32::from_rgb(154, 222, 149),
        EntryKind::Url => Color32::from_rgb(197, 156, 255),
        EntryKind::Other => Color32::from_rgb(168, 178, 188),
    }
}

fn glyph(kind: &EntryKind) -> &'static str {
    match kind {
        EntryKind::Shortcut => "L",
        EntryKind::Executable => "X",
        EntryKind::Folder => "D",
        EntryKind::Document => "F",
        EntryKind::Url => "U",
        EntryKind::Other => "O",
    }
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_owned()
    } else {
        format!("{}…", value.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}
