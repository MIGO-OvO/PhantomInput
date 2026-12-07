import type {
  ActiveTaskInfo,
  CoordSpace,
  CursorPickResult,
  EngineMode,
  ExecutionLogEntry,
  ImportResult,
  MouseButton,
  PhantomMacro,
  RunnerProgressEvent,
  RunnerStatusEvent,
  StartTaskPayload,
  SystemStatus,
  UpdateInfo,
  UpdateProgressEvent,
  WindowInfo,
} from "../types/ipc";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriEnv(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriEnv()) {
    throw new Error(`非桌面环境 [${cmd}]`);
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export const ipc = {
  getSystemStatus: () => call<SystemStatus>("get_system_status"),
  listWindows: () => call<WindowInfo[]>("list_windows"),
  inspectWindow: (hwnd: number) => call<WindowInfo>("inspect_window", { hwnd }),
  pickWindowAtCursor: () => call<CursorPickResult>("pick_window_at_cursor"),
  sendProbeInput: (params: {
    hwnd: number;
    engineMode: EngineMode;
    spoofActivate: boolean;
    probeKind: "key" | "click";
    key?: string;
    button?: MouseButton;
    normX?: number;
    normY?: number;
    coordSpace?: CoordSpace;
  }) => call<string>("send_probe_input", { req: params }),
  listMacros: () => call<PhantomMacro[]>("list_macros"),
  saveMacro: (macroDef: PhantomMacro) => call<void>("save_macro", { macroDef }),
  deleteMacro: (id: string) => call<boolean>("delete_macro", { id }),
  scanLocalGhubMacros: () => call<ImportResult>("scan_local_ghub_macros"),
  previewImportFile: (path: string) => call<ImportResult>("preview_import_file", { path }),
  confirmImportMacros: (macros: PhantomMacro[]) =>
    call<number>("confirm_import_macros", { macros }),
  exportMacroFile: (id: string, path: string) => call<void>("export_macro_file", { id, path }),
  startMacroTask: (req: StartTaskPayload) => call<ActiveTaskInfo>("start_macro_task", { req }),
  stopMacroTask: (taskId: string) => call<boolean>("stop_macro_task", { taskId }),
  emergencyStopAll: () => call<number>("emergency_stop_all"),
  listActiveTasks: () => call<ActiveTaskInfo[]>("list_active_tasks"),
  listRecentLogs: (limit = 24) => call<ExecutionLogEntry[]>("list_recent_logs", { limit }),
  relaunchAsAdmin: () => call<void>("relaunch_as_admin"),
  checkForUpdates: () => call<UpdateInfo>("check_for_updates"),
  downloadAndInstallUpdate: (info: UpdateInfo) =>
    call<void>("download_and_install_update", { info }),
};

export async function subscribeAppEvents(handlers: {
  onStatus: (ev: RunnerStatusEvent) => void;
  onProgress: (ev: RunnerProgressEvent) => void;
  onFailsafe: (msg: string) => void;
  onUpdateAvailable: (info: UpdateInfo) => void;
  onUpdateProgress: (ev: UpdateProgressEvent) => void;
}): Promise<() => void> {
  if (!isTauriEnv()) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const unsubs = await Promise.all([
    listen<RunnerStatusEvent>("runner:status", (e) => handlers.onStatus(e.payload)),
    listen<RunnerProgressEvent>("runner:progress", (e) => handlers.onProgress(e.payload)),
    listen<string>("failsafe:triggered", (e) => handlers.onFailsafe(e.payload)),
    listen<UpdateInfo>("updater:available", (e) => handlers.onUpdateAvailable(e.payload)),
    listen<UpdateProgressEvent>("updater:progress", (e) => handlers.onUpdateProgress(e.payload)),
  ]);
  return () => unsubs.forEach((fn) => fn());
}
