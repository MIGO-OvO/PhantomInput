#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedFormat {
    GHubSqlite,
    GHubJson,
    PhantomNativeJson,
    RazerSynapseXml,
    LogitechLgsXml,
    LogitechLua,
}

pub fn detect_format(file_name: &str, bytes: &[u8]) -> Option<DetectedFormat> {
    if bytes.starts_with(b"SQLite format 3\0") {
        return Some(DetectedFormat::GHubSqlite);
    }

    let lower_name = file_name.to_ascii_lowercase();
    let text = std::str::from_utf8(bytes)
        .unwrap_or_default()
        .trim_start_matches('\u{feff}')
        .trim_start();

    if lower_name.ends_with(".lua") {
        return Some(DetectedFormat::LogitechLua);
    }

    if lower_name.ends_with(".json") || text.starts_with('{') || text.starts_with('[') {
        if text.contains("\"schema_version\"") && text.contains("\"actions\"") {
            return Some(DetectedFormat::PhantomNativeJson);
        }
        return Some(DetectedFormat::GHubJson);
    }

    if lower_name.ends_with(".xml") || lower_name.ends_with(".synapse3") || text.starts_with('<') {
        if text.contains("<MacroEvents") || text.contains("<MacroEvent") {
            return Some(DetectedFormat::RazerSynapseXml);
        }
        if text.contains("<macros") || text.contains("<macro") || text.contains("<profiles") {
            return Some(DetectedFormat::LogitechLgsXml);
        }
        return Some(DetectedFormat::RazerSynapseXml);
    }

    if text.contains("PressKey(") || text.contains("PressAndReleaseKey(") {
        return Some(DetectedFormat::LogitechLua);
    }

    None
}
