use crate::model::EntryRecord;

pub fn matches_query(record: &EntryRecord, query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return true;
    }

    let in_name = record.display_name().to_ascii_lowercase().contains(&query);
    let in_path = record
        .entry
        .path
        .to_string_lossy()
        .to_ascii_lowercase()
        .contains(&query);
    let in_tags = record
        .metadata
        .tags
        .iter()
        .any(|tag| tag.to_ascii_lowercase().contains(&query));

    in_name || in_path || in_tags
}
