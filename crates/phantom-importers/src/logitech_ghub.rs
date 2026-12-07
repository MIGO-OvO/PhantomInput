use std::path::Path;

use chrono::Utc;
use phantom_core::{
    CanonicalKey, CoordSpace, EngineMode, HumanizeConfig, MacroAction, MacroSectionPhase,
    MacroSource, MouseButton, PhantomMacro, TargetHint, TriggerMode,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use uuid::Uuid;

use crate::{ImportReport, ImportResult, ImporterError};

struct TempDbGuard(std::path::PathBuf);
impl Drop for TempDbGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn import_ghub_sqlite(db_path: &Path) -> Result<ImportResult, ImporterError> {
    let tmp_path = std::env::temp_dir().join(format!("phantom_ghub_{}.db", Uuid::new_v4()));
    std::fs::copy(db_path, &tmp_path)?;
    let _guard = TempDbGuard(tmp_path.clone());

    let conn = Connection::open_with_flags(&tmp_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut table_stmt = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type='table' AND lower(name) IN ('data', 'settings')",
    )?;
    let table_name: String = table_stmt
        .query_row([], |r| r.get(0))
        .unwrap_or_else(|_| "DATA".to_string());

    let query = format!("SELECT FILE FROM \"{table_name}\" LIMIT 1");
    let json_text: String = match conn.query_row(&query, [], |r| {
        let v = r.get_ref(0)?;
        match v {
            rusqlite::types::ValueRef::Text(b) => Ok(String::from_utf8_lossy(b).into_owned()),
            rusqlite::types::ValueRef::Blob(b) => Ok(String::from_utf8_lossy(b).into_owned()),
            _ => Ok(String::new()),
        }
    }) {
        Ok(s) => s,
        Err(_) => {
            let fallback = format!("SELECT DATA FROM \"{table_name}\" LIMIT 1");
            conn.query_row(&fallback, [], |r| {
                let v = r.get_ref(0)?;
                match v {
                    rusqlite::types::ValueRef::Text(b) => Ok(String::from_utf8_lossy(b).into_owned()),
                    rusqlite::types::ValueRef::Blob(b) => Ok(String::from_utf8_lossy(b).into_owned()),
                    _ => Ok(String::new()),
                }
            })?
        }
    };

    import_ghub_json_bytes(json_text.as_bytes())
}

pub fn import_ghub_json_bytes(bytes: &[u8]) -> Result<ImportResult, ImporterError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| ImporterError::UnsupportedFormat(e.to_string()))?
        .trim_start_matches('\u{feff}');
    let root: Value = serde_json::from_str(text)?;

    let mut macros = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported_count = 0usize;

    if let Some(cards) = root.get("cards").and_then(|v| v.as_array()) {
        for card in cards {
            let attr = card.get("attribute").and_then(|v| v.as_str()).unwrap_or("");
            if attr == "MACRO_PLAYBACK" || card.get("macro").is_some() {
                if let Some(m) = parse_ghub_card(card, &mut warnings, &mut unsupported_count) {
                    macros.push(m);
                }
            }
        }
    }

    if let Some(arr) = root.get("macros").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(m) = parse_ghub_card(item, &mut warnings, &mut unsupported_count) {
                macros.push(m);
            }
        }
    }

    let imported_count = macros.len();
    Ok(ImportResult {
        macros,
        report: ImportReport {
            source_format: "Logitech G HUB".to_string(),
            imported_count,
            warnings,
            unsupported_count,
            coord_mode_ambiguous: false,
        },
    })
}

fn parse_ghub_card(
    card: &Value,
    warnings: &mut Vec<String>,
    unsupported_count: &mut usize,
) -> Option<PhantomMacro> {
    let macro_obj = card.get("macro").unwrap_or(card);
    let name = macro_obj
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| card.get("name").and_then(|v| v.as_str()))
        .unwrap_or("G HUB Macro")
        .to_string();

    let guid = card
        .get("id")
        .or_else(|| macro_obj.get("macroId"))
        .and_then(|v| v.as_str())
        .map(String::from);

    let repeat_str = macro_obj
        .get("repeat")
        .and_then(|r| r.get("type"))
        .and_then(|v| v.as_str())
        .or_else(|| macro_obj.get("repeatType").and_then(|v| v.as_str()))
        .unwrap_or("NONE");

    let trigger = match repeat_str.to_ascii_uppercase().as_str() {
        "WHILE_HOLDING" => TriggerMode::WhileHolding,
        "TOGGLE" => TriggerMode::Toggle,
        _ => TriggerMode::Once,
    };

    let use_default_delay = macro_obj
        .get("useDefaultDelay")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut actions = Vec::new();
    if let Some(seq) = macro_obj
        .get("sequence")
        .or_else(|| macro_obj.get("payload"))
        .and_then(|v| v.as_array())
    {
        parse_sequence_array(seq, use_default_delay, &mut actions, warnings, unsupported_count);
    }

    if let Some(tseq) = macro_obj.get("toggleSequence").and_then(|v| v.as_object()) {
        for (k, phase) in [
            ("onPress", MacroSectionPhase::OnPress),
            ("whileHolding", MacroSectionPhase::WhileHolding),
            ("onRelease", MacroSectionPhase::OnRelease),
        ] {
            if let Some(arr) = tseq.get(k).and_then(|v| v.as_array()) {
                let mut inner = Vec::new();
                parse_sequence_array(arr, use_default_delay, &mut inner, warnings, unsupported_count);
                if !inner.is_empty() {
                    actions.push(MacroAction::Section { phase, actions: inner });
                }
            }
        }
    }

    if actions.is_empty() {
        return None;
    }

    Some(PhantomMacro {
        schema_version: 1,
        id: Uuid::new_v4().to_string(),
        name,
        source: MacroSource {
            vendor: "logitech".to_string(),
            format: "ghub_db".to_string(),
            original_guid: guid,
            imported_at: Utc::now().to_rfc3339(),
        },
        trigger,
        target_hint: TargetHint {
            coord_space: CoordSpace::WindowClient,
            recommended_backend: EngineMode::Win32Background,
        },
        humanize_override: HumanizeConfig::default(),
        actions,
    })
}

fn parse_sequence_array(
    seq: &[Value],
    use_default_delay: bool,
    out: &mut Vec<MacroAction>,
    warnings: &mut Vec<String>,
    unsupported_count: &mut usize,
) {
    for step in seq {
        let act = step.get("action").unwrap_or(step);
        if let Some(ks) = act.get("keystroke") {
            let key_name = ks.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let state = ks.get("state").and_then(|v| v.as_str()).unwrap_or("PRESSED");
            if let Some(k) = CanonicalKey::from_ghub_name(key_name) {
                if state.eq_ignore_ascii_case("RELEASED") {
                    out.push(MacroAction::KeyUp { key: k });
                } else {
                    out.push(MacroAction::KeyDown { key: k });
                }
            } else {
                *unsupported_count += 1;
                warnings.push(format!("未知 G HUB 键名: {key_name}"));
            }
        } else if let Some(mb) = act.get("mouseButton") {
            let btn_num = mb.get("button").and_then(|v| v.as_u64()).unwrap_or(1);
            let state = mb.get("state").and_then(|v| v.as_str()).unwrap_or("PRESSED");
            let button = match btn_num {
                2 => MouseButton::Right,
                3 => MouseButton::Middle,
                4 => MouseButton::X1,
                5 => MouseButton::X2,
                _ => MouseButton::Left,
            };
            if state.eq_ignore_ascii_case("RELEASED") {
                out.push(MacroAction::MouseButtonUp { button });
            } else {
                out.push(MacroAction::MouseButtonDown { button });
            }
        } else if let Some(d) = act.get("delay") {
            let ms = d.get("durationMs").and_then(|v| v.as_u64()).unwrap_or(25);
            out.push(MacroAction::Delay { duration_us: ms * 1000 });
        } else if let Some(t) = act.get("type").and_then(|v| v.as_str()) {
            let target = act.get("target").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(k) = CanonicalKey::from_ghub_name(target) {
                if t.eq_ignore_ascii_case("keyUp") {
                    out.push(MacroAction::KeyUp { key: k });
                } else {
                    out.push(MacroAction::KeyDown { key: k });
                }
            } else {
                *unsupported_count += 1;
                warnings.push(format!("未支持的动作节点: {t}"));
            }
        }
        if use_default_delay && !matches!(out.last(), Some(MacroAction::Delay { .. })) {
            out.push(MacroAction::Delay { duration_us: 25_000 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_ghub_sqlite_snapshot() {
        let tmp = std::env::temp_dir().join(format!("test_ghub_{}.db", Uuid::new_v4()));
        let conn = Connection::open(&tmp).unwrap();
        conn.execute("CREATE TABLE DATA (FILE BLOB)", []).unwrap();
        let json = r#"{
          "cards": [{
            "id": "card-1",
            "attribute": "MACRO_PLAYBACK",
            "macro": {
              "name": "Shift+R",
              "repeat": { "type": "NONE" },
              "sequence": [
                { "action": { "keystroke": { "key": "KEY_LEFT_SHIFT", "state": "PRESSED" } } },
                { "action": { "delay": { "durationMs": 40 } } },
                { "action": { "keystroke": { "key": "KEY_R", "state": "PRESSED" } } },
                { "action": { "keystroke": { "key": "KEY_R", "state": "RELEASED" } } },
                { "action": { "keystroke": { "key": "KEY_LEFT_SHIFT", "state": "RELEASED" } } }
              ]
            }
          }]
        }"#;
        conn.execute("INSERT INTO DATA (FILE) VALUES (?1)", [json]).unwrap();
        drop(conn);

        let res = import_ghub_sqlite(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(res.macros.len(), 1);
        assert_eq!(res.macros[0].name, "Shift+R");
        assert_eq!(res.macros[0].actions.len(), 5);
    }
}
