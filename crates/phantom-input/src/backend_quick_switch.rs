use std::time::Duration;

use parking_lot::Mutex;
use phantom_core::{BackendCapabilities, BackendHealth, EngineMode};
use phantom_window::inspector::{hwnd_from_raw, is_window_alive};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, IsIconic, SetCursorPos, SetForegroundWindow, ShowWindow,
    SW_RESTORE,
};

use crate::{InputBackend, InputError, InputPrimitive, SendInputBackend, TargetContext, VhfBackend};

/// Mode C：瞬切焦点复原引擎。
/// 在发送动作瞬间切换到目标游戏窗口并调用底层扫描码/硬件后端，随后立即恢复原前台窗口与鼠标位置。
pub struct QuickSwitchBackend {
    inner: Box<dyn InputBackend>,
    switch_lock: Mutex<()>,
    settle_ms: u64,
}

impl QuickSwitchBackend {
    pub fn with_sendinput() -> Self {
        Self {
            inner: Box::new(SendInputBackend::new()),
            switch_lock: Mutex::new(()),
            settle_ms: 12,
        }
    }

    pub fn auto_best() -> Self {
        if VhfBackend::is_driver_present() {
            Self::new(Box::new(VhfBackend::new()), 12)
        } else {
            Self::with_sendinput()
        }
    }

    pub fn new(inner: Box<dyn InputBackend>, settle_ms: u64) -> Self {
        Self {
            inner,
            switch_lock: Mutex::new(()),
            settle_ms,
        }
    }
}

impl InputBackend for QuickSwitchBackend {
    fn mode(&self) -> EngineMode {
        EngineMode::QuickSwitch
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            is_hardware_level: self.inner.capabilities().is_hardware_level,
            supports_background: true,
            supports_abs_mouse: true,
            supports_unicode_text: true,
        }
    }

    fn health_check(&self) -> BackendHealth {
        BackendHealth::Ready {
            detail: "Mode C 瞬切硬件/扫描码复原引擎就绪（兼容屏蔽后台消息的 Raw Input 游戏）".to_string(),
        }
    }

    fn send_event(&self, ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError> {
        let Some(raw) = ctx.hwnd else {
            return self.inner.send_event(ctx, ev);
        };
        if !is_window_alive(raw) {
            return Err(InputError::InvalidTargetWindow(raw));
        }

        let _guard = self.switch_lock.lock();
        let target = hwnd_from_raw(raw);

        unsafe {
            let prev_fg: HWND = GetForegroundWindow();
            let mut prev_cursor = POINT::default();
            let has_cursor = GetCursorPos(&mut prev_cursor).is_ok();

            let switched = prev_fg != target;
            if switched {
                if IsIconic(target).as_bool() {
                    let _ = ShowWindow(target, SW_RESTORE);
                }
                let _ = SetForegroundWindow(target);
                std::thread::sleep(Duration::from_millis(self.settle_ms));
            }

            let res = self.inner.send_event(ctx, ev);

            if switched {
                if has_cursor {
                    let _ = SetCursorPos(prev_cursor.x, prev_cursor.y);
                }
                if !prev_fg.0.is_null() && IsIconic(prev_fg).as_bool() == false {
                    let _ = SetForegroundWindow(prev_fg);
                }
            }
            res
        }
    }

    fn release_all(&self, ctx: &TargetContext) -> Result<(), InputError> {
        self.inner.release_all(ctx)
    }
}
