pub mod backend_quick_switch;
pub mod backend_sendinput;
pub mod backend_vhf;
pub mod backend_win32_bg;
pub mod lparam;

use phantom_core::{
    BackendCapabilities, BackendHealth, CanonicalKey, CoordSpace, EngineMode, MouseButton,
};
use thiserror::Error;

pub use backend_quick_switch::QuickSwitchBackend;
pub use backend_sendinput::SendInputBackend;
pub use backend_vhf::VhfBackend;
pub use backend_win32_bg::Win32BackgroundBackend;

#[derive(Debug, Error)]
pub enum InputError {
    #[error("无效的目标窗口句柄: {0}")]
    InvalidTargetWindow(isize),

    #[error("引擎未就绪: {0}")]
    NotReady(String),

    #[error("Win32 输入投递失败: {0}")]
    Win32(String),
}

#[derive(Debug, Clone)]
pub struct TargetContext {
    pub hwnd: Option<isize>,
    pub spoof_activate: bool,
    pub coord_space: CoordSpace,
}

impl Default for TargetContext {
    fn default() -> Self {
        Self {
            hwnd: None,
            spoof_activate: false,
            coord_space: CoordSpace::WindowClient,
        }
    }
}

#[derive(Debug, Clone)]
pub enum InputPrimitive {
    KeyDown(CanonicalKey),
    KeyUp(CanonicalKey),
    MouseButtonDown(MouseButton),
    MouseButtonUp(MouseButton),
    MouseMoveRel { dx: i32, dy: i32 },
    MouseMoveAbs { x: f64, y: f64, coord_space: CoordSpace },
    MouseWheel { delta_x: i32, delta_y: i32 },
    TextChar(u16),
}

/// 同步、线程安全的输入后端抽象（供高优先级调度线程微秒级零开销直接调用）。
pub trait InputBackend: Send + Sync {
    fn mode(&self) -> EngineMode;
    fn capabilities(&self) -> BackendCapabilities;
    fn health_check(&self) -> BackendHealth;
    fn prepare_target(&self, _ctx: &TargetContext) -> Result<(), InputError> {
        Ok(())
    }
    fn send_event(&self, ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError>;
    fn release_all(&self, ctx: &TargetContext) -> Result<(), InputError>;
}

pub fn create_backend(mode: EngineMode) -> Box<dyn InputBackend> {
    match mode {
        EngineMode::Win32Background => Box::new(Win32BackgroundBackend::new()),
        EngineMode::QuickSwitch => Box::new(QuickSwitchBackend::auto_best()),
        EngineMode::SendInputFallback => Box::new(SendInputBackend::new()),
        EngineMode::VhfHardware => Box::new(VhfBackend::new()),
    }
}
