use crate::actions;
use crate::app::DesktopOrganizerApp;
use crate::services::preview::PreviewContent;
use egui::{Color32, RichText, ViewportBuilder, ViewportId, WindowLevel};

pub fn render_viewport(ctx: &egui::Context, app: &mut DesktopOrganizerApp) {
    let Some(record) = app.selected_entry_record() else {
        app.close_preview();
        return;
    };

    let viewport_id = ViewportId::from_hash_of("entry_preview_viewport");
    let title = format!("Preview - {}", record.display_name());
    let mut close_requested = false;

    ctx.show_viewport_immediate(
        viewport_id,
        ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([820.0, 560.0])
            .with_min_inner_size([620.0, 420.0])
            .with_resizable(true)
            .with_always_on_top()
            .with_window_level(WindowLevel::AlwaysOnTop),
        |preview_ctx, _class| {
            app.ensure_preview_cache(preview_ctx);

            if preview_ctx.input(|input| input.viewport().close_requested()) {
                close_requested = true;
            }

            if preview_ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                close_requested = true;
            }

            if preview_ctx.input(|input| input.key_pressed(egui::Key::Enter)) {
                app.activate_selected_entry();
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(Color32::from_rgb(13, 17, 24))
                        .inner_margin(egui::Margin::same(18)),
                )
                .show(preview_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.heading(record.display_name());
                            ui.label(
                                RichText::new("Space from launcher/manager toggles this popup. Enter opens the item.")
                                    .color(Color32::from_rgb(176, 184, 197)),
                            );
                        });
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.button("Close").clicked() {
                                    close_requested = true;
                                }
                                if ui.button("Open Location").clicked() {
                                    if let Err(err) = actions::open_file_location(&record.entry) {
                                        app.set_status(err);
                                    }
                                }
                                if ui.button("Open").clicked() {
                                    app.activate_selected_entry();
                                }
                            },
                        );
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    egui::Grid::new("preview_meta_grid")
                        .num_columns(2)
                        .spacing([18.0, 10.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("Kind").strong());
                            ui.label(format!("{:?}", record.entry.kind));
                            ui.end_row();

                            ui.label(RichText::new("Path").strong());
                            ui.label(record.entry.path.display().to_string());
                            ui.end_row();

                            if let Some(target_path) = &record.entry.target_path {
                                ui.label(RichText::new("Shortcut Target").strong());
                                ui.label(target_path.display().to_string());
                                ui.end_row();
                            }

                            if let Some(target_url) = &record.entry.target_url {
                                ui.label(RichText::new("URL").strong());
                                ui.label(target_url);
                                ui.end_row();
                            }

                            if let Some(size_bytes) = record.entry.size_bytes {
                                ui.label(RichText::new("Size").strong());
                                ui.label(format_size(size_bytes));
                                ui.end_row();
                            }

                            ui.label(RichText::new("Category").strong());
                            ui.label(
                                app.category_name_or_unclassified(
                                    record.metadata.assigned_category_id.as_deref(),
                                ),
                            );
                            ui.end_row();
                        });

                    if !record.metadata.tags.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                record
                                    .metadata
                                    .tags
                                    .iter()
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            )
                            .color(Color32::from_rgb(189, 200, 219)),
                        );
                    }

                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(12.0);
                    render_content_preview(ui, app);
                });
        },
    );

    if close_requested {
        app.close_preview();
    }
}

fn render_content_preview(ui: &mut egui::Ui, app: &DesktopOrganizerApp) {
    let Some(cache) = &app.preview_cache else {
        ui.label("No preview loaded.");
        return;
    };

    match &cache.content {
        PreviewContent::Text { snippet } => {
            ui.label(RichText::new("Text").strong());
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.monospace(snippet);
            });
        }
        PreviewContent::Image { size, .. } => {
            ui.label(RichText::new("Image").strong());
            ui.label(format!("{} x {}", size[0], size[1]));
            ui.add_space(8.0);
            if let Some(texture) = &cache.texture {
                let original = egui::vec2(size[0] as f32, size[1] as f32);
                let max = egui::vec2(ui.available_width(), 360.0);
                let scale = (max.x / original.x).min(max.y / original.y).min(1.0);
                ui.image((texture.id(), original * scale));
            }
        }
        PreviewContent::Folder { children, hidden_count } => {
            ui.label(RichText::new("Folder").strong());
            ui.label(format!("{} visible items", children.len()));
            if *hidden_count > 0 {
                ui.label(format!("{hidden_count} hidden items skipped"));
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for child in children {
                    ui.label(child);
                }
            });
        }
        PreviewContent::Pdf { page_count, snippet } => {
            ui.label(RichText::new("PDF").strong());
            ui.label(format!("Estimated pages: {page_count}"));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                if snippet.trim().is_empty() {
                    ui.label("No extractable text found in this PDF.");
                } else {
                    ui.label(snippet);
                }
            });
        }
        PreviewContent::Unsupported { reason } => {
            ui.label(RichText::new("Preview").strong());
            ui.add_space(6.0);
            ui.label(reason);
        }
    }
}

fn format_size(size_bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let bytes = size_bytes as f64;

    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes / KB)
    } else {
        format!("{size_bytes} B")
    }
}
