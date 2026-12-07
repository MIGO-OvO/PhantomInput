use chrono::Utc;
use phantom_core::{
    CanonicalKey, CoordSpace, EngineMode, HumanizeConfig, MacroAction, MacroSource, MouseButton,
    PhantomMacro, TargetHint, TriggerMode,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use uuid::Uuid;

use crate::{ImportReport, ImportResult, ImporterError};

#[derive(Default)]
struct PendingEvent {
    ev_type: u32,
    delay_ms: u64,
    makecode: u32,
    state: u32,
    is_extended: bool,
    mouse_button: u32,
    x: i32,
    y: i32,
}

pub fn import_razer_xml_bytes(bytes: &[u8]) -> Result<ImportResult, ImporterError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| ImporterError::Xml(e.to_string()))?
        .trim_start_matches('\u{feff}');

    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut macro_name = "Razer Macro".to_string();
    let mut macro_guid: Option<String> = None;
    let mut actions = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported_count = 0usize;
    let mut coord_points: Vec<(i32, i32)> = Vec::new();

    let mut current_tag = String::new();
    let mut cur: Option<PendingEvent> = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                current_tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if current_tag == "MacroEvent" {
                    cur = Some(PendingEvent::default());
                }
            }
            Ok(Event::Text(t)) => {
                let val = t.unescape().unwrap_or_default().trim().to_string();
                if val.is_empty() {
                    continue;
                }
                if let Some(ev) = cur.as_mut() {
                    match current_tag.as_str() {
                        "Type" => ev.ev_type = val.parse().unwrap_or(0),
                        "Delay" => ev.delay_ms = val.parse().unwrap_or(0),
                        "Makecode" => ev.makecode = val.parse().unwrap_or(0),
                        "State" => ev.state = val.parse().unwrap_or(0),
                        "IsExtended" => ev.is_extended = val.eq_ignore_ascii_case("true"),
                        "MouseButton" => ev.mouse_button = val.parse().unwrap_or(1),
                        "X" => ev.x = val.parse().unwrap_or(0),
                        "Y" => ev.y = val.parse().unwrap_or(0),
                        _ => {}
                    }
                } else {
                    match current_tag.as_str() {
                        "Name" => macro_name = val,
                        "Guid" => macro_guid = Some(val),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if tag == "MacroEvent" {
                    if let Some(ev) = cur.take() {
                        if ev.delay_ms > 0 {
                            actions.push(MacroAction::Delay {
                                duration_us: ev.delay_ms * 1000,
                            });
                        }
                        match ev.ev_type {
                            1 => {
                                if let Some(key) =
                                    CanonicalKey::from_razer_makecode(ev.makecode, ev.is_extended)
                                {
                                    if ev.state == 1 {
                                        actions.push(MacroAction::KeyUp { key });
                                    } else {
                                        actions.push(MacroAction::KeyDown { key });
                                    }
                                } else {
                                    unsupported_count += 1;
                                    warnings.push(format!("未识别 Razer Makecode: {}", ev.makecode));
                                }
                            }
                            2 => {
                                let button = match ev.mouse_button {
                                    2 => MouseButton::Right,
                                    3 => MouseButton::Middle,
                                    4 => MouseButton::X1,
                                    5 => MouseButton::X2,
                                    _ => MouseButton::Left,
                                };
                                if ev.state == 1 {
                                    actions.push(MacroAction::MouseButtonUp { button });
                                } else {
                                    actions.push(MacroAction::MouseButtonDown { button });
                                }
                            }
                            3 => {
                                coord_points.push((ev.x, ev.y));
                                actions.push(MacroAction::MouseMoveRel { dx: ev.x, dy: ev.y });
                            }
                            other => {
                                unsupported_count += 1;
                                warnings.push(format!("忽略未知 MacroEvent Type={other}"));
                            }
                        }
                    }
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ImporterError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    let coord_mode_ambiguous = !coord_points.is_empty()
        && coord_points.iter().all(|(x, y)| *x > 200 && *y > 200);

    let macros = if actions.is_empty() {
        Vec::new()
    } else {
        vec![PhantomMacro {
            schema_version: 1,
            id: Uuid::new_v4().to_string(),
            name: macro_name,
            source: MacroSource {
                vendor: "razer".to_string(),
                format: "synapse3_xml".to_string(),
                original_guid: macro_guid,
                imported_at: Utc::now().to_rfc3339(),
            },
            trigger: TriggerMode::Once,
            target_hint: TargetHint {
                coord_space: CoordSpace::WindowClient,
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
            source_format: "Razer Synapse XML".to_string(),
            imported_count,
            warnings,
            unsupported_count,
            coord_mode_ambiguous,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_razer_synapse_xml_with_bom() {
        let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>
        <Macro>
          <Name>Quick Q + Click</Name>
          <Guid>a1b2c3d4</Guid>
          <MacroEvents>
            <MacroEvent><Type>1</Type><Delay>0</Delay><KeyEvent><Makecode>16</Makecode><State>0</State><IsExtended>false</IsExtended></KeyEvent></MacroEvent>
            <MacroEvent><Type>1</Type><Delay>50</Delay><KeyEvent><Makecode>16</Makecode><State>1</State><IsExtended>false</IsExtended></KeyEvent></MacroEvent>
            <MacroEvent><Type>2</Type><Delay>20</Delay><MouseEvent><MouseButton>1</MouseButton><State>0</State></MouseEvent></MacroEvent>
            <MacroEvent><Type>3</Type><Delay>10</Delay><MouseMovement><MouseMovementEvent><X>-15</X><Y>20</Y></MouseMovementEvent></MouseMovement></MacroEvent>
          </MacroEvents>
        </Macro>";

        let res = import_razer_xml_bytes(xml.as_bytes()).unwrap();
        assert_eq!(res.macros.len(), 1);
        assert_eq!(res.macros[0].name, "Quick Q + Click");
        assert!(!res.report.coord_mode_ambiguous);
        assert!(res.macros[0].actions.len() >= 6);
    }
}
