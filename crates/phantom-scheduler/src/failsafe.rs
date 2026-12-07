use std::collections::HashSet;

use phantom_core::{CanonicalKey, MouseButton};
use phantom_input::{InputBackend, InputPrimitive, TargetContext};

/// 实时追踪当前任务按下但尚未松开的键鼠状态，防止任务中止、窗口关闭或 Panic 时卡键。
#[derive(Default)]
pub struct ActiveKeyStateTracker {
    keys: HashSet<CanonicalKey>,
    buttons: HashSet<MouseButton>,
}

impl ActiveKeyStateTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, ev: &InputPrimitive) {
        match *ev {
            InputPrimitive::KeyDown(k) => {
                self.keys.insert(k);
            }
            InputPrimitive::KeyUp(k) => {
                self.keys.remove(&k);
            }
            InputPrimitive::MouseButtonDown(b) => {
                self.buttons.insert(b);
            }
            InputPrimitive::MouseButtonUp(b) => {
                self.buttons.remove(&b);
            }
            _ => {}
        }
    }

    pub fn held_count(&self) -> usize {
        self.keys.len() + self.buttons.len()
    }

    pub fn release_all(&mut self, backend: &dyn InputBackend, ctx: &TargetContext) -> usize {
        let mut released = 0usize;
        let keys: Vec<CanonicalKey> = self.keys.drain().collect();
        for k in keys {
            let _ = backend.send_event(ctx, &InputPrimitive::KeyUp(k));
            released += 1;
        }
        let buttons: Vec<MouseButton> = self.buttons.drain().collect();
        for b in buttons {
            let _ = backend.send_event(ctx, &InputPrimitive::MouseButtonUp(b));
            released += 1;
        }
        let _ = backend.release_all(ctx);
        released
    }
}

/// RAII 守卫：在调度作用域退出时自动释放所有未抬起的按键。
pub struct ReleaseGuard<'a> {
    pub tracker: ActiveKeyStateTracker,
    pub backend: &'a dyn InputBackend,
    pub ctx: &'a TargetContext,
}

impl<'a> ReleaseGuard<'a> {
    pub fn new(backend: &'a dyn InputBackend, ctx: &'a TargetContext) -> Self {
        Self {
            tracker: ActiveKeyStateTracker::new(),
            backend,
            ctx,
        }
    }
}

impl Drop for ReleaseGuard<'_> {
    fn drop(&mut self) {
        if self.tracker.held_count() > 0 {
            let count = self.tracker.release_all(self.backend, self.ctx);
            tracing::info!("安全释放未闭合按键数量: {count}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use phantom_core::{BackendCapabilities, BackendHealth, EngineMode};
    use phantom_input::InputError;

    struct MockBackend {
        sent: Mutex<Vec<InputPrimitive>>,
    }

    impl InputBackend for MockBackend {
        fn mode(&self) -> EngineMode {
            EngineMode::Win32Background
        }
        fn capabilities(&self) -> BackendCapabilities {
            BackendCapabilities {
                is_hardware_level: false,
                supports_background: true,
                supports_abs_mouse: true,
                supports_unicode_text: false,
            }
        }
        fn health_check(&self) -> BackendHealth {
            BackendHealth::Ready { detail: "mock".into() }
        }
        fn send_event(&self, _ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError> {
            self.sent.lock().push(ev.clone());
            Ok(())
        }
        fn release_all(&self, _ctx: &TargetContext) -> Result<(), InputError> {
            Ok(())
        }
    }

    #[test]
    fn release_guard_drops_held_keys_and_buttons() {
        let backend = MockBackend { sent: Mutex::new(Vec::new()) };
        let ctx = TargetContext::default();
        {
            let mut guard = ReleaseGuard::new(&backend, &ctx);
            let kd = InputPrimitive::KeyDown(CanonicalKey::KeyW);
            let md = InputPrimitive::MouseButtonDown(MouseButton::Left);
            backend.send_event(&ctx, &kd).unwrap();
            guard.tracker.record(&kd);
            backend.send_event(&ctx, &md).unwrap();
            guard.tracker.record(&md);
        }

        let sent = backend.sent.lock();
        assert_eq!(sent.len(), 4);
        assert!(sent.iter().any(|e| matches!(e, InputPrimitive::KeyUp(CanonicalKey::KeyW))));
        assert!(sent.iter().any(|e| matches!(e, InputPrimitive::MouseButtonUp(MouseButton::Left))));
    }
}
