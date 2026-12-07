use serde::{Deserialize, Serialize};

use crate::CoordSpace;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EngineMode {
    Win32Background,
    QuickSwitch,
    SendInputFallback,
    VhfHardware,
}

impl EngineMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Win32Background => "Mode B · Win32 后台消息",
            Self::QuickSwitch => "Mode C · 瞬切硬件/扫描码复原",
            Self::SendInputFallback => "Fallback · SendInput 扫描码",
            Self::VhfHardware => "Mode A1 · UMDF2 VHF 虚拟驱动",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendCapabilities {
    pub is_hardware_level: bool,
    pub supports_background: bool,
    pub supports_abs_mouse: bool,
    pub supports_unicode_text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status")]
pub enum BackendHealth {
    Ready { detail: String },
    NotInstalled { detail: String },
    ElevatedRequired { detail: String },
    Unavailable { detail: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowProfile {
    pub id: String,
    pub alias: String,
    pub exe_name: String,
    pub class_name: String,
    pub title_pattern: String,
    pub coord_space: CoordSpace,
    pub spoof_activate: bool,
    pub preferred_engine: EngineMode,
    pub last_hwnd: Option<isize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskBinding {
    pub id: String,
    pub macro_id: String,
    pub window_profile_id: String,
    pub engine_mode: EngineMode,
    pub hotkey: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionLogEntry {
    pub id: String,
    pub task_id: String,
    pub macro_name: String,
    pub engine_mode: EngineMode,
    pub started_at: String,
    pub ended_at: String,
    pub status: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunnerStatusEvent {
    pub task_id: String,
    pub macro_id: String,
    pub macro_name: String,
    pub engine_mode: EngineMode,
    pub state: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunnerProgressEvent {
    pub task_id: String,
    pub current_step: usize,
    pub total_steps: usize,
    pub iteration: u32,
}
