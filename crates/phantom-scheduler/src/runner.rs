use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use phantom_core::{
    CoordSpace, EngineMode, MacroAction, PhantomMacro, RunnerProgressEvent, RunnerStatusEvent,
    TriggerMode,
};
use phantom_input::{create_backend, InputBackend, InputPrimitive, TargetContext};
use phantom_window::inspector::is_window_alive;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::failsafe::ReleaseGuard;
use crate::timer::{HighResSleeper, TimePeriodGuard};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartTaskRequest {
    pub macro_def: PhantomMacro,
    pub target_hwnd: Option<isize>,
    pub engine_mode: EngineMode,
    pub spoof_activate: bool,
    pub coord_space: CoordSpace,
    pub trigger_override: Option<TriggerMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveTaskInfo {
    pub task_id: String,
    pub macro_id: String,
    pub macro_name: String,
    pub engine_mode: EngineMode,
    pub target_hwnd: Option<isize>,
}

pub trait RunnerEventSink: Send + Sync + 'static {
    fn on_status(&self, event: RunnerStatusEvent);
    fn on_progress(&self, event: RunnerProgressEvent);
}

struct TaskSlot {
    info: ActiveTaskInfo,
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

pub struct RunnerManager {
    tasks: Arc<Mutex<HashMap<String, TaskSlot>>>,
    global_stop: Arc<AtomicBool>,
    hw_arbiter: Arc<Mutex<()>>,
}

impl RunnerManager {
    pub fn new() -> Self {
        Self {
            tasks: Arc::new(Mutex::new(HashMap::new())),
            global_stop: Arc::new(AtomicBool::new(false)),
            hw_arbiter: Arc::new(Mutex::new(())),
        }
    }

    pub fn list_active_tasks(&self) -> Vec<ActiveTaskInfo> {
        self.tasks
            .lock()
            .values()
            .map(|s| s.info.clone())
            .collect()
    }

    pub fn start_task<S: RunnerEventSink>(
        &self,
        req: StartTaskRequest,
        sink: Arc<S>,
    ) -> Result<ActiveTaskInfo, String> {
        if matches!(req.engine_mode, EngineMode::Win32Background | EngineMode::QuickSwitch) {
            let hwnd = req
                .target_hwnd
                .ok_or_else(|| "当前引擎模式必须先绑定目标游戏窗口 HWND".to_string())?;
            if !is_window_alive(hwnd) {
                return Err(format!("目标窗口句柄 {hwnd} 已失效或已关闭"));
            }
        }

        // 清除先前的全局急停位以允许新任务启动
        self.global_stop.store(false, Ordering::Release);

        let task_id = Uuid::new_v4().to_string();
        let info = ActiveTaskInfo {
            task_id: task_id.clone(),
            macro_id: req.macro_def.id.clone(),
            macro_name: req.macro_def.name.clone(),
            engine_mode: req.engine_mode,
            target_hwnd: req.target_hwnd,
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_cl = cancel.clone();
        let global_stop = self.global_stop.clone();
        let tasks_map = self.tasks.clone();
        let hw_arbiter = self.hw_arbiter.clone();
        let info_cl = info.clone();
        let task_id_cl = task_id.clone();

        let join = std::thread::Builder::new()
            .name(format!("phantom-runner-{}", &task_id[..8]))
            .spawn(move || {
                run_task_loop(req, info_cl, cancel_cl, global_stop, hw_arbiter, sink);
                tasks_map.lock().remove(&task_id_cl);
            })
            .map_err(|e| format!("无法启动调度线程: {e}"))?;

        self.tasks.lock().insert(
            task_id,
            TaskSlot {
                info: info.clone(),
                cancel,
                join: Some(join),
            },
        );
        Ok(info)
    }

    pub fn stop_task(&self, task_id: &str) -> bool {
        let slot = self.tasks.lock().get(task_id).map(|s| s.cancel.clone());
        if let Some(flag) = slot {
            flag.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    pub fn emergency_stop_all(&self) -> usize {
        self.global_stop.store(true, Ordering::Release);
        let mut map = self.tasks.lock();
        let count = map.len();
        for slot in map.values_mut() {
            slot.cancel.store(true, Ordering::Release);
            if let Some(j) = slot.join.take() {
                let _ = j.join();
            }
        }
        map.clear();
        count
    }
}

impl Default for RunnerManager {
    fn default() -> Self {
        Self::new()
    }
}

fn flatten_actions(actions: &[MacroAction], out: &mut Vec<MacroAction>) {
    for act in actions {
        match act {
            MacroAction::Section { actions: inner, .. } => flatten_actions(inner, out),
            other => out.push(other.clone()),
        }
    }
}

fn run_task_loop<S: RunnerEventSink>(
    req: StartTaskRequest,
    info: ActiveTaskInfo,
    cancel: Arc<AtomicBool>,
    global_stop: Arc<AtomicBool>,
    hw_arbiter: Arc<Mutex<()>>,
    sink: Arc<S>,
) {
    let _period = TimePeriodGuard::new(1);
    let sleeper = HighResSleeper::new();
    let backend = create_backend(req.engine_mode);
    let ctx = TargetContext {
        hwnd: req.target_hwnd,
        spoof_activate: req.spoof_activate,
        coord_space: req.coord_space,
    };

    sink.on_status(RunnerStatusEvent {
        task_id: info.task_id.clone(),
        macro_id: info.macro_id.clone(),
        macro_name: info.macro_name.clone(),
        engine_mode: req.engine_mode,
        state: "running".to_string(),
        message: "任务已启动".to_string(),
    });

    let mut flat = Vec::new();
    flatten_actions(&req.macro_def.actions, &mut flat);
    let total_steps = flat.len();

    let trigger = req.trigger_override.unwrap_or(req.macro_def.trigger);
    let max_iters: Option<u32> = match trigger {
        TriggerMode::Once => Some(1),
        TriggerMode::RepeatCount { count } => Some(count.max(1)),
        TriggerMode::WhileHolding | TriggerMode::Toggle | TriggerMode::Interval { .. } => None,
    };

    let needs_hw_lock = !matches!(req.engine_mode, EngineMode::Win32Background);
    let mut iteration = 0u32;
    let mut last_progress_emit = Instant::now();
    let mut end_state = "completed";
    let mut end_msg = "执行完成".to_string();

    loop {
        if cancel.load(Ordering::Acquire) || global_stop.load(Ordering::Acquire) {
            end_state = "stopped";
            end_msg = "已被用户或全局急停中止".to_string();
            break;
        }
        if let Some(limit) = max_iters {
            if iteration >= limit {
                break;
            }
        }
        iteration += 1;

        let _arb_guard = if needs_hw_lock {
            Some(hw_arbiter.lock())
        } else {
            None
        };

        if let Err(e) = backend.prepare_target(&ctx) {
            end_state = "error";
            end_msg = e.to_string();
            break;
        }

        let mut guard = ReleaseGuard::new(backend.as_ref(), &ctx);
        let loop_start = Instant::now();
        let mut rng = HumanizeRng::from_seed(
            (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(12345))
                ^ (iteration as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        );
        let humanize_sigma = if req.macro_def.humanize_override.enabled {
            req.macro_def.humanize_override.delay_sigma_ms
        } else {
            0.0
        };
        let mut cumulative_us: u64 = 0;
        let mut aborted = false;

        for (idx, act) in flat.iter().enumerate() {
            if cancel.load(Ordering::Acquire) || global_stop.load(Ordering::Acquire) {
                aborted = true;
                end_state = "stopped";
                end_msg = "急停中止并释放全部按键".to_string();
                break;
            }
            if let Some(hwnd) = ctx.hwnd {
                if !is_window_alive(hwnd) {
                    aborted = true;
                    end_state = "error";
                    end_msg = "目标游戏窗口已关闭，任务自动熔断".to_string();
                    break;
                }
            }

            if let Err(e) = execute_one_action(
                act,
                backend.as_ref(),
                &ctx,
                &mut guard,
                &sleeper,
                &cancel,
                &global_stop,
                loop_start,
                &mut cumulative_us,
                humanize_sigma,
                &mut rng,
            ) {
                aborted = true;
                end_state = "error";
                end_msg = e;
                break;
            }

            if last_progress_emit.elapsed() >= Duration::from_millis(100) || idx + 1 == total_steps {
                last_progress_emit = Instant::now();
                sink.on_progress(RunnerProgressEvent {
                    task_id: info.task_id.clone(),
                    current_step: idx + 1,
                    total_steps,
                    iteration,
                });
            }
        }

        drop(guard);
        drop(_arb_guard);

        if aborted {
            break;
        }

        if let TriggerMode::Interval { period_ms } = trigger {
            let next_wake = Instant::now() + Duration::from_millis(period_ms.max(1));
            if !sleeper.sleep_until(next_wake, &cancel, &global_stop) {
                end_state = "stopped";
                end_msg = "定时间隔等待期间被中止".to_string();
                break;
            }
        }
    }

    sink.on_status(RunnerStatusEvent {
        task_id: info.task_id,
        macro_id: info.macro_id,
        macro_name: info.macro_name,
        engine_mode: req.engine_mode,
        state: end_state.to_string(),
        message: end_msg,
    });
}

#[allow(clippy::too_many_arguments)]
fn execute_one_action(
    act: &MacroAction,
    backend: &dyn InputBackend,
    ctx: &TargetContext,
    guard: &mut ReleaseGuard<'_>,
    sleeper: &HighResSleeper,
    cancel: &AtomicBool,
    global_stop: &AtomicBool,
    loop_start: Instant,
    cumulative_us: &mut u64,
    humanize_sigma_ms: f64,
    rng: &mut HumanizeRng,
) -> Result<(), String> {
    match act {
        MacroAction::Delay { duration_us } => {
            let jittered = apply_humanize_delay(*duration_us, humanize_sigma_ms, rng);
            *cumulative_us = cumulative_us.saturating_add(jittered);
            let deadline = loop_start + Duration::from_micros(*cumulative_us);
            if !sleeper.sleep_until(deadline, cancel, global_stop) {
                return Err("定时期间收到停止信号".to_string());
            }
        }
        MacroAction::TextInput { text } => {
            for unit in text.encode_utf16() {
                backend
                    .send_event(ctx, &InputPrimitive::TextChar(unit))
                    .map_err(|e| e.to_string())?;
            }
        }
        MacroAction::KeyDown { key } => {
            let p = InputPrimitive::KeyDown(*key);
            backend.send_event(ctx, &p).map_err(|e| e.to_string())?;
            guard.tracker.record(&p);
        }
        MacroAction::KeyUp { key } => {
            let p = InputPrimitive::KeyUp(*key);
            backend.send_event(ctx, &p).map_err(|e| e.to_string())?;
            guard.tracker.record(&p);
        }
        MacroAction::MouseButtonDown { button } => {
            let p = InputPrimitive::MouseButtonDown(*button);
            backend.send_event(ctx, &p).map_err(|e| e.to_string())?;
            guard.tracker.record(&p);
        }
        MacroAction::MouseButtonUp { button } => {
            let p = InputPrimitive::MouseButtonUp(*button);
            backend.send_event(ctx, &p).map_err(|e| e.to_string())?;
            guard.tracker.record(&p);
        }
        MacroAction::MouseMoveRel { dx, dy } => {
            backend
                .send_event(ctx, &InputPrimitive::MouseMoveRel { dx: *dx, dy: *dy })
                .map_err(|e| e.to_string())?;
        }
        MacroAction::MouseMoveAbs { x, y, coord_space } => {
            backend
                .send_event(
                    ctx,
                    &InputPrimitive::MouseMoveAbs {
                        x: *x,
                        y: *y,
                        coord_space: *coord_space,
                    },
                )
                .map_err(|e| e.to_string())?;
        }
        MacroAction::MouseWheel { delta_x, delta_y } => {
            backend
                .send_event(
                    ctx,
                    &InputPrimitive::MouseWheel {
                        delta_x: *delta_x,
                        delta_y: *delta_y,
                    },
                )
                .map_err(|e| e.to_string())?;
        }
        MacroAction::Section { .. } => {}
    }
    Ok(())
}

struct HumanizeRng(u64);

impl HumanizeRng {
    fn from_seed(seed: u64) -> Self {
        Self(if seed == 0 { 0xCAFE_BABE_1234_5678 } else { seed })
    }

    fn next_unit(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 11) as f64 / ((1u64 << 53) as f64)).max(1e-9)
    }

    fn next_gaussian(&mut self) -> f64 {
        let u1 = self.next_unit();
        let u2 = self.next_unit();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

fn apply_humanize_delay(base_us: u64, sigma_ms: f64, rng: &mut HumanizeRng) -> u64 {
    if sigma_ms <= 0.0 || base_us == 0 {
        return base_us;
    }
    let z = rng.next_gaussian().clamp(-2.5, 2.5);
    let delta_us = (z * sigma_ms * 1000.0).round() as i64;
    let adjusted = (base_us as i64).saturating_add(delta_us);
    adjusted.max(1000) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanize_delay_stays_within_bounds() {
        let mut rng = HumanizeRng::from_seed(42);
        for _ in 0..200 {
            let v = apply_humanize_delay(50_000, 4.0, &mut rng);
            assert!((40_000..=60_000).contains(&v), "out of 2.5 sigma bounds: {v}");
        }
    }
}
