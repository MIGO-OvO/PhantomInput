use chrono::Utc;
use phantom_core::{
    CanonicalKey, CoordSpace, EngineMode, HumanizeConfig, MacroAction, MacroSource, MouseButton,
    PhantomMacro, TargetHint, TriggerMode,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use uuid::Uuid;

use crate::{ImportReport, ImportResult, ImporterError};

pub fn import_lgs_xml_bytes(bytes: &[u8]) -> Result<ImportResult, ImporterError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| ImporterError::Xml(e.to_string()))?
        .trim_start_matches('\u{feff}');

    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut macros = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported_count = 0usize;

    let mut current_name: Option<String> = None;
    let mut current_guid: Option<String> = None;
    let mut current_actions: Vec<MacroAction> = Vec::new();
    let mut in_text_tag = false;

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if tag == "macro" {
                    current_actions.clear();
                    current_name = attr_str(&e, "name");
                    current_guid = attr_str(&e, "guid");
                } else if current_name.is_some() {
                    match tag.as_str() {
                        "key" | "keystroke" => {
                            let val = attr_str(&e, "value").unwrap_or_default();
                            let dir = attr_str(&e, "direction").unwrap_or_else(|| "down".into());
                            if let Some(k) = CanonicalKey::from_ghub_name(&val) {
                                if dir.eq_ignore_ascii_case("up") {
                                    current_actions.push(MacroAction::KeyUp { key: k });
                                } else {
                                    current_actions.push(MacroAction::KeyDown { key: k });
                                }
                            } else {
                                unsupported_count += 1;
                                warnings.push(format!("LGS 未知按键: {val}"));
                            }
                        }
                        "delay" => {
                            let ms: u64 = attr_str(&e, "milliseconds")
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(25);
                            current_actions.push(MacroAction::Delay {
                                duration_us: ms * 1000,
                            });
                        }
                        "mousefunction" => {
                            let func = attr_str(&e, "value").unwrap_or_default().to_ascii_lowercase();
                            let button = if func.contains("right") {
                                MouseButton::Right
                            } else if func.contains("middle") {
                                MouseButton::Middle
                            } else {
                                MouseButton::Left
                            };
                            current_actions.push(MacroAction::MouseButtonDown { button });
                            current_actions.push(MacroAction::Delay { duration_us: 20_000 });
                            current_actions.push(MacroAction::MouseButtonUp { button });
                        }
                        "text" => in_text_tag = true,
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if in_text_tag && current_name.is_some() {
                    let s = t.unescape().unwrap_or_default().to_string();
                    if !s.is_empty() {
                        current_actions.push(MacroAction::TextInput { text: s });
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if tag == "text" {
                    in_text_tag = false;
                } else if tag == "macro" {
                    if let Some(name) = current_name.take() {
                        if !current_actions.is_empty() {
                            macros.push(PhantomMacro {
                                schema_version: 1,
                                id: Uuid::new_v4().to_string(),
                                name,
                                source: MacroSource {
                                    vendor: "logitech".to_string(),
                                    format: "lgs_xml".to_string(),
                                    original_guid: current_guid.take(),
                                    imported_at: Utc::now().to_rfc3339(),
                                },
                                trigger: TriggerMode::Once,
                                target_hint: TargetHint {
                                    coord_space: CoordSpace::WindowClient,
                                    recommended_backend: EngineMode::Win32Background,
                                },
                                humanize_override: HumanizeConfig::default(),
                                actions: std::mem::take(&mut current_actions),
                            });
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ImporterError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    let imported_count = macros.len();
    Ok(ImportResult {
        macros,
        report: ImportReport {
            source_format: "Logitech LGS XML".to_string(),
            imported_count,
            warnings,
            unsupported_count,
            coord_mode_ambiguous: false,
        },
    })
}

fn attr_str(e: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref().eq_ignore_ascii_case(name.as_bytes()) {
            return Some(String::from_utf8_lossy(&attr.value).into_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lgs_xml() {
        let xml = br#"<macros><macro name="Heal" guid="g1"><key value="f" direction="down"/><delay milliseconds="30"/><key value="f" direction="up"/></macro></macros>"#;
        let res = import_lgs_xml_bytes(xml).unwrap();
        assert_eq!(res.macros.len(), 1);
        assert_eq!(res.macros[0].actions.len(), 3);
    }
}
