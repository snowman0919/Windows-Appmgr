use crate::model::EntryRecord;
use egui::ColorImage;
use image::ImageReader;
use pdf_extract::extract_text;
use std::fs;
use std::path::Path;

const MAX_TEXT_PREVIEW_BYTES: usize = 16 * 1024;
const MAX_TEXT_PREVIEW_CHARS: usize = 4_000;

#[derive(Clone)]
pub enum PreviewContent {
    Unsupported { reason: String },
    Text { snippet: String },
    Image { image: ColorImage, size: [usize; 2] },
    Folder { children: Vec<String>, hidden_count: usize },
    Pdf {
        page_count: usize,
        snippet: String,
    },
}

pub fn load_preview_content(record: &EntryRecord) -> PreviewContent {
    if !record.entry.exists {
        return PreviewContent::Unsupported {
            reason: "Item is missing on disk.".to_owned(),
        };
    }

    if record.entry.path.is_dir() {
        return load_folder_preview(&record.entry.path);
    }

    if is_image_extension(record.entry.extension.as_deref()) {
        return load_image_preview(&record.entry.path);
    }

    if is_pdf_extension(record.entry.extension.as_deref()) {
        return load_pdf_preview(&record.entry.path);
    }

    if is_text_extension(record.entry.extension.as_deref()) {
        return load_text_preview(&record.entry.path);
    }

    PreviewContent::Unsupported {
        reason: build_unsupported_reason(record),
    }
}

fn load_folder_preview(path: &Path) -> PreviewContent {
    let read_dir = match fs::read_dir(path) {
        Ok(read_dir) => read_dir,
        Err(err) => {
            return PreviewContent::Unsupported {
                reason: format!("Failed to read folder: {err}"),
            };
        }
    };

    let mut names = Vec::new();
    let mut hidden_count = 0usize;

    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            hidden_count += 1;
            continue;
        }
        names.push(name);
    }

    names.sort_by_key(|name| name.to_ascii_lowercase());
    names.truncate(24);

    PreviewContent::Folder {
        children: names,
        hidden_count,
    }
}

fn load_text_preview(path: &Path) -> PreviewContent {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            return PreviewContent::Unsupported {
                reason: format!("Failed to read file: {err}"),
            };
        }
    };

    let truncated = &bytes[..bytes.len().min(MAX_TEXT_PREVIEW_BYTES)];
    let text = String::from_utf8_lossy(truncated);
    let snippet = text.chars().take(MAX_TEXT_PREVIEW_CHARS).collect::<String>();

    PreviewContent::Text { snippet }
}

fn load_image_preview(path: &Path) -> PreviewContent {
    let reader = match ImageReader::open(path) {
        Ok(reader) => reader,
        Err(err) => {
            return PreviewContent::Unsupported {
                reason: format!("Failed to open image: {err}"),
            };
        }
    };

    let image = match reader.decode() {
        Ok(image) => image,
        Err(err) => {
            return PreviewContent::Unsupported {
                reason: format!("Failed to decode image: {err}"),
            };
        }
    };

    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = rgba.into_raw();

    PreviewContent::Image {
        image: ColorImage::from_rgba_unmultiplied(size, &pixels),
        size,
    }
}

fn load_pdf_preview(path: &Path) -> PreviewContent {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            return PreviewContent::Unsupported {
                reason: format!("Failed to read PDF: {err}"),
            };
        }
    };

    let page_count = estimate_pdf_page_count(&bytes);
    let text = match extract_text(path) {
        Ok(text) => text,
        Err(err) => {
            return PreviewContent::Unsupported {
                reason: format!("Failed to extract PDF text: {err}"),
            };
        }
    };

    let normalized = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let snippet = normalized.chars().take(MAX_TEXT_PREVIEW_CHARS).collect::<String>();

    PreviewContent::Pdf { page_count, snippet }
}

fn is_text_extension(extension: Option<&str>) -> bool {
    matches!(
        extension.unwrap_or_default(),
        "txt" | "md" | "rs" | "toml" | "json" | "yaml" | "yml" | "log" | "csv"
    )
}

fn is_image_extension(extension: Option<&str>) -> bool {
    matches!(
        extension.unwrap_or_default(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp"
    )
}

fn is_pdf_extension(extension: Option<&str>) -> bool {
    matches!(extension.unwrap_or_default(), "pdf")
}

fn build_unsupported_reason(record: &EntryRecord) -> String {
    let extension = record.entry.extension.as_deref().unwrap_or("unknown");
    match extension {
        "lnk" => "Shortcut inline preview is limited to metadata and resolved target.".to_owned(),
        "exe" => "Executable inline preview is not available. Use Open to launch it.".to_owned(),
        _ => format!("No inline preview is available for .{extension} yet."),
    }
}

fn estimate_pdf_page_count(bytes: &[u8]) -> usize {
    let marker = b"/Type /Page";
    let count = bytes
        .windows(marker.len())
        .filter(|window| *window == marker)
        .count();
    count.max(1)
}
