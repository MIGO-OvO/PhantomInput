use chrono::Utc;
use phantom_core::{
    CanonicalKey, CoordSpace, EngineMode, HumanizeConfig, MacroAction, MacroSource, MouseButton,
    PhantomMacro, TargetHint, TriggerMode,
};
use regex::Regex;
use uuid::Uuid;

use crate::{ImportReport, ImportResult, ImporterError};

/// 安全静态白名单子集解析器：绝不执行任意 Lua 代码。
pub fn import_lua_bytes(file_name: &str, bytes: &[u8]) -> Result<ImportResult, ImporterError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| ImporterError::UnsupportedFormat(e.to_string()))?
        .trim_start_matches('\u{feff}');

    let re_key = Regex::new(
        r#"^(PressKey|ReleaseKey|PressAndReleaseKey)\(\s*["']([^"']+)["']\s*\)"#,
    )
    .unwrap();
    let re_mouse = Regex::new(
        r#"^(PressMouseButton|ReleaseMouseButton|PressAndReleaseMouseButton)\(\s*(\d+)\s*\)"#,
    )
    .unwrap();
    let re_move_rel =
        Regex::new(r#"^MoveMouseRelative\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)"#).unwrap();
    let re_move_abs = Regex::new(r#"^MoveMouseTo\(\s*(\d+)\s*,\s*(\d+)\s*\)"#).unwrap();
    let re_sleep = Regex::new(r#"^Sleep\(\s*(\d+)\s*\)"#).unwrap();

    let mut actions = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported_count = 0usize;

    for (line_no, raw_line) in text.lines().enumerate() {
        let line = raw_line.split("--").next().unwrap_or("").trim();
        if line.is_empty()
            || line.starts_with("function ")
            || line == "end"
            || line.starts_with("if ")
            || line.starts_with("elseif ")
            || line == "else"
            || line.starts_with("local ")
        {
            continue;
        }

        if let Some(caps) = re_key.captures(line) {
            let fn_name = &caps[1];
            let key_str = &caps[2];
            if let Some(key) = CanonicalKey::from_ghub_name(key_str) {
                match fn_name {
                    "PressKey" => actions.push(MacroAction::KeyDown { key }),
                    "ReleaseKey" => actions.push(MacroAction::KeyUp { key }),
                    _ => {
                        actions.push(MacroAction::KeyDown { key });
                        actions.push(MacroAction::Delay { duration_us: 20_000 });
                        actions.push(MacroAction::KeyUp { key });
                    }
                }
            } else {
                unsupported_count += 1;
                warnings.push(format!("第 {} 行未知键名: {}", line_no + 1, key_str));
            }
        } else if let Some(caps) = re_mouse.captures(line) {
            let fn_name = &caps[1];
            let btn = match caps[2].parse::<u8>().unwrap_or(1) {
                2 => MouseButton::Middle,
                3 => MouseButton::Right,
                4 => MouseButton::X1,
                5 => MouseButton::X2,
                _ => MouseButton::Left,
            };
            match fn_name {
                "PressMouseButton" => actions.push(MacroAction::MouseButtonDown { button: btn }),
                "ReleaseMouseButton" => actions.push(MacroAction::MouseButtonUp { button: btn }),
                _ => {
                    actions.push(MacroAction::MouseButtonDown { button: btn });
                    actions.push(MacroAction::Delay { duration_us: 20_000 });
                    actions.push(MacroAction::MouseButtonUp { button: btn });
                }
            }
        } else if let Some(caps) = re_move_rel.captures(line) {
            let dx = caps[1].parse().unwrap_or(0);
            let dy = caps[2].parse().unwrap_or(0);
            actions.push(MacroAction::MouseMoveRel { dx, dy });
        } else if let Some(caps) = re_move_abs.captures(line) {
            let x = (caps[1].parse::<f64>().unwrap_or(0.0) / 65535.0).clamp(0.0, 1.0);
            let y = (caps[2].parse::<f64>().unwrap_or(0.0) / 65535.0).clamp(0.0, 1.0);
            actions.push(MacroAction::MouseMoveAbs {
                x,
                y,
                coord_space: CoordSpace::WindowNormalized,
            });
        } else if let Some(caps) = re_sleep.captures(line) {
            let ms: u64 = caps[1].parse().unwrap_or(10);
            actions.push(MacroAction::Delay {
                duration_us: ms * 1000,
            });
        } else {
            unsupported_count += 1;
            warnings.push(format!("第 {} 行已跳过非白名单 Lua 语句", line_no + 1));
        }
    }

    let macro_name = file_name.trim_end_matches(".lua").to_string();
    let macros = if actions.is_empty() {
        Vec::new()
    } else {
        vec![PhantomMacro {
            schema_version: 1,
            id: Uuid::new_v4().to_string(),
            name: macro_name,
            source: MacroSource {
                vendor: "logitech".to_string(),
                format: "lua_subset".to_string(),
                original_guid: None,
                imported_at: Utc::now().to_rfc3339(),
            },
            trigger: TriggerMode::Once,
            target_hint: TargetHint {
                coord_space: CoordSpace::WindowNormalized,
                recommended_backend: EngineMode::Win32Background,
            },
            humanize_override: HumanizeConfig::default(),
            actions,
        }]
    };

    let imported_count = macros.len();
    Ok(ImportResult {
        macros,
        report: ImportReport {
            source_format: "Logitech Lua (静态安全子集)".to_string(),
            imported_count,
            warnings,
            unsupported_count,
            coord_mode_ambiguous: false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_whitelist_blocks_dangerous_calls() {
        let script = br#"
            PressKey("lshift")
            Sleep(50)
            os.execute("calc")
            MoveMouseRelative(10, -5)
            ReleaseKey("lshift")
        "#;
        let res = import_lua_bytes("combo.lua", script).unwrap();
        assert_eq!(res.macros.len(), 1);
        assert_eq!(res.macros[0].actions.len(), 4);
        assert_eq!(res.report.unsupported_count, 1);
    }
}
