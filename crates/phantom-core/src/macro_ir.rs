use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{CanonicalKey, EngineMode, MouseButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordSpace {
    ScreenPhysical,
    WindowClient,
    WindowNormalized,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum TriggerMode {
    Once,
    RepeatCount { count: u32 },
    WhileHolding,
    Toggle,
    Interval { period_ms: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroSectionPhase {
    OnPress,
    WhileHolding,
    OnRelease,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum MacroAction {
    KeyDown { key: CanonicalKey },
    KeyUp { key: CanonicalKey },
    MouseButtonDown { button: MouseButton },
    MouseButtonUp { button: MouseButton },
    MouseMoveRel { dx: i32, dy: i32 },
    MouseMoveAbs { x: f64, y: f64, coord_space: CoordSpace },
    MouseWheel { delta_x: i32, delta_y: i32 },
    Delay { duration_us: u64 },
    TextInput { text: String },
    Section { phase: MacroSectionPhase, actions: Vec<MacroAction> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroSource {
    pub vendor: String,
    pub format: String,
    pub original_guid: Option<String>,
    pub imported_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetHint {
    pub coord_space: CoordSpace,
    pub recommended_backend: EngineMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanizeConfig {
    pub enabled: bool,
    pub delay_sigma_ms: f64,
    pub mouse_bezier: bool,
}

impl Default for HumanizeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            delay_sigma_ms: 0.0,
            mouse_bezier: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhantomMacro {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub source: MacroSource,
    pub trigger: TriggerMode,
    pub target_hint: TargetHint,
    pub humanize_override: HumanizeConfig,
    pub actions: Vec<MacroAction>,
}

impl PhantomMacro {
    /// 检测宏内是否存在未配对释放的按键或鼠标按钮，返回可读警告列表。
    pub fn validate(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        let mut held_keys: HashSet<CanonicalKey> = HashSet::new();
        let mut held_buttons: HashSet<MouseButton> = HashSet::new();

        fn walk(
            actions: &[MacroAction],
            held_keys: &mut HashSet<CanonicalKey>,
            held_buttons: &mut HashSet<MouseButton>,
        ) {
            for act in actions {
                match act {
                    MacroAction::KeyDown { key } => {
                        held_keys.insert(*key);
                    }
                    MacroAction::KeyUp { key } => {
                        held_keys.remove(key);
                    }
                    MacroAction::MouseButtonDown { button } => {
                        held_buttons.insert(*button);
                    }
                    MacroAction::MouseButtonUp { button } => {
                        held_buttons.remove(button);
                    }
                    MacroAction::Section { actions, .. } => {
                        walk(actions, held_keys, held_buttons);
                    }
                    _ => {}
                }
            }
        }

        walk(&self.actions, &mut held_keys, &mut held_buttons);

        for k in held_keys {
            warnings.push(format!("按键 [{}] 存在按下但未配对释放（运行结束时将由安全保护自动抬起）", k.display_name()));
        }
        for b in held_buttons {
            warnings.push(format!("鼠标 [{}] 存在按下但未配对释放（运行结束时将由安全保护自动抬起）", b.display_name()));
        }
        if self.actions.is_empty() {
            warnings.push("宏动作序列为空".to_string());
        }
        warnings
    }

    pub fn sample_game_combo() -> Self {
        Self {
            schema_version: 1,
            id: "00000000-0000-4000-8000-000000000001".to_string(),
            name: "游戏基础连招测试 (W + Space)".to_string(),
            source: MacroSource {
                vendor: "builtin".to_string(),
                format: "pmacro_v1".to_string(),
                original_guid: None,
                imported_at: "2026-12-07T00:00:00Z".to_string(),
            },
            trigger: TriggerMode::Once,
            target_hint: TargetHint {
                coord_space: CoordSpace::WindowClient,
                recommended_backend: EngineMode::Win32Background,
            },
            humanize_override: HumanizeConfig::default(),
            actions: vec![
                MacroAction::KeyDown { key: CanonicalKey::KeyW },
                MacroAction::Delay { duration_us: 80_000 },
                MacroAction::KeyUp { key: CanonicalKey::KeyW },
                MacroAction::Delay { duration_us: 40_000 },
                MacroAction::KeyDown { key: CanonicalKey::Space },
                MacroAction::Delay { duration_us: 35_000 },
                MacroAction::KeyUp { key: CanonicalKey::Space },
            ],
        }
    }

    pub fn sample_background_ping() -> Self {
        Self {
            schema_version: 1,
            id: "00000000-0000-4000-8000-000000000002".to_string(),
            name: "后台窗口点击探测宏 (中心点左键)".to_string(),
            source: MacroSource {
                vendor: "builtin".to_string(),
                format: "pmacro_v1".to_string(),
                original_guid: None,
                imported_at: "2026-12-07T00:00:00Z".to_string(),
            },
            trigger: TriggerMode::Once,
            target_hint: TargetHint {
                coord_space: CoordSpace::WindowNormalized,
                recommended_backend: EngineMode::Win32Background,
            },
            humanize_override: HumanizeConfig::default(),
            actions: vec![
                MacroAction::MouseMoveAbs {
                    x: 0.5,
                    y: 0.5,
                    coord_space: CoordSpace::WindowNormalized,
                },
                MacroAction::Delay { duration_us: 20_000 },
                MacroAction::MouseButtonDown { button: MouseButton::Left },
                MacroAction::Delay { duration_us: 30_000 },
                MacroAction::MouseButtonUp { button: MouseButton::Left },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_ir_serialization_and_validation() {
        let m = PhantomMacro::sample_game_combo();
        assert!(m.validate().is_empty());

        let json = serde_json::to_string_pretty(&m).unwrap();
        let decoded: PhantomMacro = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.name, m.name);
        assert_eq!(decoded.actions.len(), 7);

        let mut broken = m;
        broken.actions.pop(); // remove final KeyUp(Space)
        let warns = broken.validate();
        assert_eq!(warns.len(), 1);
    }
}
