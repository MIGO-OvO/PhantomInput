use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use phantom_core::{
    BackendHealth, CanonicalKey, CoordSpace, EngineMode, ExecutionLogEntry, MouseButton,
    PhantomMacro, RunnerProgressEvent, RunnerStatusEvent, WindowProfile,
};
use phantom_importers::{import_from_path, scan_local_ghub, ImportResult};
use phantom_input::{create_backend, InputPrimitive, TargetContext};
use phantom_scheduler::{ActiveTaskInfo, RunnerEventSink, StartTaskRequest};
use phantom_window::{
    inspect_hwnd, is_current_process_elevated, list_visible_windows,
    pick_window_at_cursor as win_pick_window_at_cursor, relaunch_as_admin as win_relaunch_as_admin,
    CursorPickResult, WindowInfo,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

use crate::state::AppState;
use crate::updater::{
    check_github_release, download_and_apply_update, UpdateInfo, CURRENT_VERSION, GITHUB_REPO,
};

#[derive(Debug, Clone, Serialize)]
pub struct BackendHealthItem {
    pub mode: EngineMode,
    pub label: String,
    pub is_hardware_level: bool,
    pub supports_background: bool,
    pub health: BackendHealth,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemStatus {
    pub is_admin: bool,
    pub failsafe_hotkey: String,
    pub app_version: String,
    pub github_repo: String,
    pub backends: Vec<BackendHealthItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendProbeRequest {
    pub hwnd: isize,
    pub engine_mode: EngineMode,
    pub spoof_activate: bool,
    pub probe_kind: String,
    pub key: Option<String>,
    pub button: Option<MouseButton>,
    pub norm_x: Option<f64>,
    pub norm_y: Option<f64>,
    pub coord_space: Option<CoordSpace>,
}

struct TauriEventSink {
    app: AppHandle,
}

impl RunnerEventSink for TauriEventSink {
    fn on_status(&self, event: RunnerStatusEvent) {
        let _ = self.app.emit("runner:status", &event);
        if matches!(event.state.as_str(), "completed" | "stopped" | "error") {
            if let Some(state) = self.app.try_state::<AppState>() {
                let now = Utc::now().to_rfc3339();
                let entry = ExecutionLogEntry {
                    id: Uuid::new_v4().to_string(),
                    task_id: event.task_id,
                    macro_name: event.macro_name,
                    engine_mode: event.engine_mode,
                    started_at: now.clone(),
                    ended_at: now,
                    status: event.state,
                    summary: event.message,
                };
                let _ = state.storage.lock().append_log(&entry);
            }
        }
    }

    fn on_progress(&self, event: RunnerProgressEvent) {
        let _ = self.app.emit("runner:progress", &event);
    }
}

#[tauri::command]
pub fn get_system_status(state: State<'_, AppState>) -> SystemStatus {
    let modes = [
        EngineMode::Win32Background,
        EngineMode::QuickSwitch,
        EngineMode::SendInputFallback,
        EngineMode::VhfHardware,
    ];
    let backends = modes
        .into_iter()
        .map(|mode| {
            let b = create_backend(mode);
            let caps = b.capabilities();
            BackendHealthItem {
                mode,
                label: mode.display_name().to_string(),
                is_hardware_level: caps.is_hardware_level,
                supports_background: caps.supports_background,
                health: b.health_check(),
            }
        })
        .collect();

    SystemStatus {
        is_admin: is_current_process_elevated(),
        failsafe_hotkey: state.failsafe_hotkey.clone(),
        app_version: CURRENT_VERSION.to_string(),
        github_repo: GITHUB_REPO.to_string(),
        backends,
    }
}

#[tauri::command]
pub fn list_windows() -> Result<Vec<WindowInfo>, String> {
    list_visible_windows().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn inspect_window(hwnd: isize) -> Result<WindowInfo, String> {
    inspect_hwnd(hwnd).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn pick_window_at_cursor() -> Result<CursorPickResult, String> {
    win_pick_window_at_cursor().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn send_probe_input(req: SendProbeRequest) -> Result<String, String> {
    let backend = create_backend(req.engine_mode);
    let ctx = TargetContext {
        hwnd: Some(req.hwnd),
        spoof_activate: req.spoof_activate,
        coord_space: req.coord_space.unwrap_or(CoordSpace::WindowNormalized),
    };
    backend.prepare_target(&ctx).map_err(|e| e.to_string())?;

    if req.probe_kind == "click" {
        let x = req.norm_x.unwrap_or(0.5);
        let y = req.norm_y.unwrap_or(0.5);
        let btn = req.button.unwrap_or(MouseButton::Left);
        backend
            .send_event(&ctx, &InputPrimitive::MouseMoveAbs { x, y, coord_space: ctx.coord_space })
            .map_err(|e| e.to_string())?;
        backend.send_event(&ctx, &InputPrimitive::MouseButtonDown(btn)).map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_millis(30));
        backend.send_event(&ctx, &InputPrimitive::MouseButtonUp(btn)).map_err(|e| e.to_string())?;
        Ok(format!("OK · 点击 ({:.2}, {:.2}) -> HWND {}", x, y, req.hwnd))
    } else {
        let key_name = req.key.unwrap_or_else(|| "Space".to_string());
        let key: CanonicalKey = serde_json::from_value(serde_json::Value::String(key_name.clone()))
            .map_err(|_| format!("未知键名: {key_name}"))?;
        backend.send_event(&ctx, &InputPrimitive::KeyDown(key)).map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_millis(35));
        backend.send_event(&ctx, &InputPrimitive::KeyUp(key)).map_err(|e| e.to_string())?;
        Ok(format!("OK · 按键 [{}] -> HWND {}", key.display_name(), req.hwnd))
    }
}

#[tauri::command]
pub fn list_macros(state: State<'_, AppState>) -> Result<Vec<PhantomMacro>, String> {
    state.storage.lock().list_macros().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_macro(state: State<'_, AppState>, macro_def: PhantomMacro) -> Result<(), String> {
    state.storage.lock().upsert_macro(&macro_def).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_macro(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state.storage.lock().delete_macro(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn scan_local_ghub_macros() -> Result<ImportResult, String> {
    scan_local_ghub().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preview_import_file(path: String) -> Result<ImportResult, String> {
    import_from_path(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn confirm_import_macros(
    state: State<'_, AppState>,
    macros: Vec<PhantomMacro>,
) -> Result<usize, String> {
    let db = state.storage.lock();
    let count = macros.len();
    for m in macros {
        db.upsert_macro(&m).map_err(|e| e.to_string())?;
    }
    Ok(count)
}

#[tauri::command]
pub fn export_macro_file(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<(), String> {
    let m = state
        .storage
        .lock()
        .get_macro(&id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "宏不存在".to_string())?;
    let json = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_window_profiles(state: State<'_, AppState>) -> Result<Vec<WindowProfile>, String> {
    state.storage.lock().list_window_profiles().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_window_profile(state: State<'_, AppState>, profile: WindowProfile) -> Result<(), String> {
    state.storage.lock().upsert_window_profile(&profile).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_window_profile(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state.storage.lock().delete_window_profile(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_macro_task(
    app: AppHandle,
    state: State<'_, AppState>,
    req: StartTaskRequest,
) -> Result<ActiveTaskInfo, String> {
    let sink = Arc::new(TauriEventSink { app });
    state.runner.start_task(req, sink)
}

#[tauri::command]
pub fn stop_macro_task(state: State<'_, AppState>, task_id: String) -> bool {
    state.runner.stop_task(&task_id)
}

#[tauri::command]
pub fn emergency_stop_all(app: AppHandle, state: State<'_, AppState>) -> usize {
    let count = state.runner.emergency_stop_all();
    let _ = app.emit("failsafe:triggered", format!("急停已中止 {count} 个任务"));
    count
}

#[tauri::command]
pub fn list_active_tasks(state: State<'_, AppState>) -> Vec<ActiveTaskInfo> {
    state.runner.list_active_tasks()
}

#[tauri::command]
pub fn list_recent_logs(state: State<'_, AppState>, limit: Option<usize>) -> Result<Vec<ExecutionLogEntry>, String> {
    state.storage.lock().list_recent_logs(limit.unwrap_or(30)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    win_relaunch_as_admin().map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    check_github_release().await
}

#[tauri::command]
pub async fn download_and_install_update(app: AppHandle, info: UpdateInfo) -> Result<(), String> {
    download_and_apply_update(app, info).await
}
