use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
};

const CREATE_WAITABLE_TIMER_HIGH_RES_FLAG: u32 = 0x0000_0002;
const TIMER_ALL_ACCESS_MASK: u32 = 0x001F_0003;

/// RAII Guard：将系统定时器分辨率临时设为 1ms，析构时自动恢复。
pub struct TimePeriodGuard {
    period_ms: u32,
}

impl TimePeriodGuard {
    pub fn new(period_ms: u32) -> Self {
        unsafe {
            let _ = timeBeginPeriod(period_ms);
        }
        Self { period_ms }
    }
}

impl Drop for TimePeriodGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = timeEndPeriod(self.period_ms);
        }
    }
}

/// 亚毫秒混合睡眠器：先用高分辨率内核 WaitableTimer 挂起，末段 <= 1.5ms 自旋逼近绝对时间点。
pub struct HighResSleeper {
    timer: Option<HANDLE>,
}

impl HighResSleeper {
    pub fn new() -> Self {
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RES_FLAG,
                TIMER_ALL_ACCESS_MASK,
            )
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS_MASK))
            .ok()
        };
        Self { timer }
    }

    /// 精确等待直到 `deadline`。若期间 `cancel` 或 `global_stop` 被置位，立即返回 `false`。
    pub fn sleep_until(
        &self,
        deadline: Instant,
        task_cancel: &AtomicBool,
        global_stop: &AtomicBool,
    ) -> bool {
        let spin_margin = Duration::from_micros(1500);
        let chunk_max = Duration::from_millis(20);

        loop {
            if task_cancel.load(Ordering::Acquire) || global_stop.load(Ordering::Acquire) {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            let remaining = deadline - now;
            if remaining <= spin_margin {
                break;
            }
            let wait_dur = (remaining - spin_margin).min(chunk_max);
            self.wait_kernel(wait_dur);
        }

        while Instant::now() < deadline {
            if task_cancel.load(Ordering::Acquire) || global_stop.load(Ordering::Acquire) {
                return false;
            }
            std::hint::spin_loop();
        }
        true
    }

    fn wait_kernel(&self, dur: Duration) {
        let Some(handle) = self.timer else {
            std::thread::sleep(dur);
            return;
        };
        // 负值表示相对时间，单位为 100ns
        let due_100ns = -((dur.as_nanos() / 100).max(1) as i64);
        unsafe {
            if SetWaitableTimer(handle, &due_100ns, 0, None, None, false).is_ok() {
                let _ = WaitForSingleObject(handle, 100);
            } else {
                std::thread::sleep(dur);
            }
        }
    }
}

impl Default for HighResSleeper {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HighResSleeper {
    fn drop(&mut self) {
        if let Some(handle) = self.timer.take() {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeper_accuracy_and_cancel() {
        let _guard = TimePeriodGuard::new(1);
        let sleeper = HighResSleeper::new();
        let cancel = AtomicBool::new(false);
        let global = AtomicBool::new(false);

        let start = Instant::now();
        for i in 1..=10u32 {
            let target = start + Duration::from_millis(i as u64 * 10);
            assert!(sleeper.sleep_until(target, &cancel, &global));
        }
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!(
            (95.0..=140.0).contains(&elapsed_ms),
            "10x10ms 累计耗时超出预期范围: {elapsed_ms:.2}ms"
        );

        // 验证取消立即中断
        cancel.store(true, Ordering::Release);
        let t0 = Instant::now();
        assert!(!sleeper.sleep_until(t0 + Duration::from_secs(5), &cancel, &global));
        assert!(t0.elapsed() < Duration::from_millis(50));
    }
}
