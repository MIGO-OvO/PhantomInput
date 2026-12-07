pub mod detector;
pub mod logitech_ghub;
pub mod logitech_lgs;
pub mod logitech_lua;
pub mod razer_synapse;

use std::path::{Path, PathBuf};

use phantom_core::PhantomMacro;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use detector::{detect_format, DetectedFormat};

#[derive(Debug, Error)]
pub enum ImporterError {
    #[error("文件读取失败: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite 读取失败: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON 解析失败: {0}")]
    Json(#[from] serde_json::Error),

    #[error("XML 解析失败: {0}")]
    Xml(String),

    #[error("未识别的宏文件格式: {0}")]
    UnsupportedFormat(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportReport {
    pub source_format: String,
    pub imported_count: usize,
    pub warnings: Vec<String>,
    pub unsupported_count: usize,
    pub coord_mode_ambiguous: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub macros: Vec<PhantomMacro>,
    pub report: ImportReport,
}

pub fn default_ghub_db_path() -> Option<PathBuf> {
    let local_app = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local_app).join("LGHUB").join("settings.db"))
}

pub fn scan_local_ghub() -> Result<ImportResult, ImporterError> {
    let path = default_ghub_db_path()
        .ok_or_else(|| ImporterError::UnsupportedFormat("LOCALAPPDATA 未设置".into()))?;
    if !path.exists() {
        return Err(ImporterError::UnsupportedFormat(format!(
            "未找到 G HUB 数据库: {}",
            path.display()
        )));
    }
    logitech_ghub::import_ghub_sqlite(&path)
}

pub fn import_from_path(path: &Path) -> Result<ImportResult, ImporterError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("macro.bin");
    match detect_format(name, &bytes) {
        Some(DetectedFormat::GHubSqlite) => logitech_ghub::import_ghub_sqlite(path),
        Some(DetectedFormat::GHubJson) => logitech_ghub::import_ghub_json_bytes(&bytes),
        Some(DetectedFormat::PhantomNativeJson) => import_native_json(&bytes),
        Some(DetectedFormat::RazerSynapseXml) => razer_synapse::import_razer_xml_bytes(&bytes),
        Some(DetectedFormat::LogitechLgsXml) => logitech_lgs::import_lgs_xml_bytes(&bytes),
        Some(DetectedFormat::LogitechLua) => logitech_lua::import_lua_bytes(name, &bytes),
        None => Err(ImporterError::UnsupportedFormat(name.to_string())),
    }
}

pub fn import_from_bytes(name: &str, bytes: &[u8]) -> Result<ImportResult, ImporterError> {
    match detect_format(name, bytes) {
        Some(DetectedFormat::GHubSqlite) => {
            let tmp = std::env::temp_dir().join(format!("phantom_import_{}.db", uuid::Uuid::new_v4()));
            std::fs::write(&tmp, bytes)?;
            let res = logitech_ghub::import_ghub_sqlite(&tmp);
            let _ = std::fs::remove_file(&tmp);
            res
        }
        Some(DetectedFormat::GHubJson) => logitech_ghub::import_ghub_json_bytes(bytes),
        Some(DetectedFormat::PhantomNativeJson) => import_native_json(bytes),
        Some(DetectedFormat::RazerSynapseXml) => razer_synapse::import_razer_xml_bytes(bytes),
        Some(DetectedFormat::LogitechLgsXml) => logitech_lgs::import_lgs_xml_bytes(bytes),
        Some(DetectedFormat::LogitechLua) => logitech_lua::import_lua_bytes(name, bytes),
        None => Err(ImporterError::UnsupportedFormat(name.to_string())),
    }
}

fn import_native_json(bytes: &[u8]) -> Result<ImportResult, ImporterError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| ImporterError::UnsupportedFormat(e.to_string()))?
        .trim_start_matches('\u{feff}');
    let macros: Vec<PhantomMacro> = if text.trim_start().starts_with('[') {
        serde_json::from_str(text)?
    } else {
        vec![serde_json::from_str(text)?]
    };
    let count = macros.len();
    Ok(ImportResult {
        macros,
        report: ImportReport {
            source_format: "PhantomInput JSON".to_string(),
            imported_count: count,
            warnings: Vec::new(),
            unsupported_count: 0,
            coord_mode_ambiguous: false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_pmacro_roundtrip() {
        let sample = PhantomMacro::sample_game_combo();
        let json = serde_json::to_vec(&sample).unwrap();
        let res = import_from_bytes("combo.pmacro.json", &json).unwrap();
        assert_eq!(res.macros.len(), 1);
        assert_eq!(res.macros[0].name, sample.name);
        assert_eq!(res.report.source_format, "PhantomInput JSON");
    }
}
