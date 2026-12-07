import { create } from "zustand";
import { ipc, isTauriEnv } from "../services/tauri";
import type {
  ActiveTaskInfo,
  EngineMode,
  ExecutionLogEntry,
  PhantomMacro,
  RunnerProgressEvent,
  SystemStatus,
  UpdateInfo,
  UpdateProgressEvent,
  WindowInfo,
} from "../types/ipc";

export type NavTab = "runner" | "targeter" | "studio" | "importer" | "settings";

interface AppState {
  activeTab: NavTab;
  systemStatus: SystemStatus | null;
  windows: WindowInfo[];
  selectedWindow: WindowInfo | null;
  macros: PhantomMacro[];
  selectedMacroId: string | null;
  engineMode: EngineMode;
  spoofActivate: boolean;
  activeTasks: ActiveTaskInfo[];
  progressMap: Record<string, RunnerProgressEvent>;
  logs: ExecutionLogEntry[];
  toast: string | null;
  updateInfo: UpdateInfo | null;
  updateProgress: UpdateProgressEvent | null;
  checkingUpdate: boolean;
  updating: boolean;

  setTab: (tab: NavTab) => void;
  setSelectedWindow: (w: WindowInfo | null) => void;
  setSelectedMacroId: (id: string | null) => void;
  setEngineMode: (mode: EngineMode) => void;
  setSpoofActivate: (v: boolean) => void;
  setToast: (msg: string | null) => void;
  updateProgressMap: (ev: RunnerProgressEvent) => void;
  setUpdateInfo: (info: UpdateInfo | null) => void;
  setUpdateProgress: (ev: UpdateProgressEvent | null) => void;
  bootstrap: () => Promise<void>;
  refreshWindows: () => Promise<void>;
  refreshMacros: () => Promise<void>;
  refreshRuntime: () => Promise<void>;
  emergencyStop: () => Promise<void>;
  checkUpdate: () => Promise<void>;
  installUpdate: () => Promise<void>;
}

const DEMO_MACRO: PhantomMacro = {
  schema_version: 1,
  id: "demo-1",
  name: "W + Space 连招",
  source: {
    vendor: "builtin",
    format: "pmacro_v1",
    original_guid: null,
    imported_at: "2026-12-07T00:00:00Z",
  },
  trigger: { mode: "Once" },
  target_hint: { coord_space: "WindowClient", recommended_backend: "Win32Background" },
  humanize_override: { enabled: false, delay_sigma_ms: 4, mouse_bezier: false },
  actions: [
    { type: "KeyDown", key: "KeyW" },
    { type: "Delay", duration_us: 80000 },
    { type: "KeyUp", key: "KeyW" },
    { type: "Delay", duration_us: 40000 },
    { type: "KeyDown", key: "Space" },
    { type: "Delay", duration_us: 35000 },
    { type: "KeyUp", key: "Space" },
  ],
};

export const useAppStore = create<AppState>((set, get) => ({
  activeTab: "runner",
  systemStatus: null,
  windows: [],
  selectedWindow: null,
  macros: isTauriEnv() ? [] : [DEMO_MACRO],
  selectedMacroId: isTauriEnv() ? null : DEMO_MACRO.id,
  engineMode: "Win32Background",
  spoofActivate: true,
  activeTasks: [],
  progressMap: {},
  logs: [],
  toast: null,
  updateInfo: null,
  updateProgress: null,
  checkingUpdate: false,
  updating: false,

  setTab: (activeTab) => set({ activeTab }),
  setSelectedWindow: (selectedWindow) =>
    set((s) => ({
      selectedWindow,
      engineMode: selectedWindow ? selectedWindow.recommended_mode : s.engineMode,
    })),
  setSelectedMacroId: (selectedMacroId) => set({ selectedMacroId }),
  setEngineMode: (engineMode) => set({ engineMode }),
  setSpoofActivate: (spoofActivate) => set({ spoofActivate }),
  setToast: (toast) => set({ toast }),
  updateProgressMap: (ev) =>
    set((s) => ({
      progressMap: { ...s.progressMap, [ev.task_id]: ev },
    })),
  setUpdateInfo: (updateInfo) => set({ updateInfo }),
  setUpdateProgress: (updateProgress) => set({ updateProgress }),

  bootstrap: async () => {
    if (!isTauriEnv()) {
      set({
        systemStatus: {
          is_admin: false,
          failsafe_hotkey: "Ctrl+Alt+F12",
          app_version: "0.1.0",
          github_repo: "MIGO-OvO/PhantomInput",
          backends: [
            { mode: "Win32Background", label: "后台消息", is_hardware_level: false, supports_background: true, health: { status: "Ready", detail: "Ready" } },
            { mode: "QuickSwitch", label: "瞬切复原", is_hardware_level: false, supports_background: true, health: { status: "Ready", detail: "Ready" } },
            { mode: "SendInputFallback", label: "前台扫描", is_hardware_level: false, supports_background: false, health: { status: "Ready", detail: "Ready" } },
            { mode: "VhfHardware", label: "虚拟驱动", is_hardware_level: true, supports_background: false, health: { status: "NotInstalled", detail: "NotInstalled" } },
          ],
        },
      });
      return;
    }
    try {
      const [status, macros, windows, activeTasks, logs] = await Promise.all([
        ipc.getSystemStatus(),
        ipc.listMacros(),
        ipc.listWindows(),
        ipc.listActiveTasks(),
        ipc.listRecentLogs(24),
      ]);
      set({
        systemStatus: status,
        macros,
        selectedMacroId: get().selectedMacroId ?? macros[0]?.id ?? null,
        windows,
        activeTasks,
        logs,
      });
    } catch (e) {
      set({ toast: String(e) });
    }
  },

  refreshWindows: async () => {
    try {
      const windows = await ipc.listWindows();
      const prev = get().selectedWindow;
      const updated = prev ? windows.find((w) => w.hwnd === prev.hwnd) ?? prev : null;
      set({ windows, selectedWindow: updated });
    } catch (e) {
      set({ toast: String(e) });
    }
  },

  refreshMacros: async () => {
    try {
      const macros = await ipc.listMacros();
      const prevId = get().selectedMacroId;
      const exists = macros.some((m) => m.id === prevId);
      set({ macros, selectedMacroId: exists ? prevId : macros[0]?.id ?? null });
    } catch (e) {
      set({ toast: String(e) });
    }
  },

  refreshRuntime: async () => {
    if (!isTauriEnv()) return;
    try {
      const [activeTasks, logs] = await Promise.all([
        ipc.listActiveTasks(),
        ipc.listRecentLogs(24),
      ]);
      set({ activeTasks, logs });
    } catch {
      // ignore transient error
    }
  },

  emergencyStop: async () => {
    try {
      const n = await ipc.emergencyStopAll();
      set({ toast: `急停已中止 ${n} 个任务` });
      await get().refreshRuntime();
    } catch (e) {
      set({ toast: String(e) });
    }
  },

  checkUpdate: async () => {
    set({ checkingUpdate: true });
    try {
      const info = await ipc.checkForUpdates();
      set({
        updateInfo: info,
        toast: info.has_update ? `发现新版本 v${info.latest_version}` : `当前已是最新 v${info.current_version}`,
      });
    } catch (e) {
      set({ toast: String(e) });
    } finally {
      set({ checkingUpdate: false });
    }
  },

  installUpdate: async () => {
    const info = get().updateInfo;
    if (!info?.has_update) return;
    set({ updating: true, updateProgress: { downloaded: 0, total: null, percent: 0 } });
    try {
      await ipc.downloadAndInstallUpdate(info);
    } catch (e) {
      set({ toast: String(e), updating: false });
    }
  },
}));
