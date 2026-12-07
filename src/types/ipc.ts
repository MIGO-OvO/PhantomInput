export type MouseButton = "Left" | "Right" | "Middle" | "X1" | "X2";
export type CoordSpace = "ScreenPhysical" | "WindowClient" | "WindowNormalized";
export type EngineMode = "Win32Background" | "QuickSwitch" | "SendInputFallback" | "VhfHardware";
export type GameFrameworkHint =
  | "Unity"
  | "UnrealEngine"
  | "SdlOrGlfw"
  | "ChromiumOrElectron"
  | "ValveSource"
  | "CryEngine"
  | "Win32OrDirectX";

export type TriggerMode =
  | { mode: "Once" }
  | { mode: "RepeatCount"; count: number }
  | { mode: "WhileHolding" }
  | { mode: "Toggle" }
  | { mode: "Interval"; period_ms: number };

export type MacroAction =
  | { type: "KeyDown"; key: string }
  | { type: "KeyUp"; key: string }
  | { type: "MouseButtonDown"; button: MouseButton }
  | { type: "MouseButtonUp"; button: MouseButton }
  | { type: "MouseMoveRel"; dx: number; dy: number }
  | { type: "MouseMoveAbs"; x: number; y: number; coord_space: CoordSpace }
  | { type: "MouseWheel"; delta_x: number; delta_y: number }
  | { type: "Delay"; duration_us: number }
  | { type: "TextInput"; text: string }
  | { type: "Section"; phase: "OnPress" | "WhileHolding" | "OnRelease"; actions: MacroAction[] };

export interface PhantomMacro {
  schema_version: number;
  id: string;
  name: string;
  source: {
    vendor: string;
    format: string;
    original_guid: string | null;
    imported_at: string;
  };
  trigger: TriggerMode;
  target_hint: {
    coord_space: CoordSpace;
    recommended_backend: EngineMode;
  };
  humanize_override: {
    enabled: boolean;
    delay_sigma_ms: number;
    mouse_bezier: boolean;
  };
  actions: MacroAction[];
}

export interface WindowInfo {
  hwnd: number;
  title: string;
  class_name: string;
  pid: number;
  exe_name: string;
  exe_path: string;
  dpi: number;
  client_width: number;
  client_height: number;
  is_minimized: boolean;
  is_elevated: boolean | null;
  framework_hint: GameFrameworkHint;
  recommended_mode: EngineMode;
  warnings: string[];
}

export interface CursorPickResult {
  root_window: WindowInfo;
  child_hwnd: number;
  screen_x: number;
  screen_y: number;
  client_x: number;
  client_y: number;
  norm_x: number;
  norm_y: number;
}

export interface BackendHealthItem {
  mode: EngineMode;
  label: string;
  is_hardware_level: boolean;
  supports_background: boolean;
  health: {
    status: "Ready" | "NotInstalled" | "ElevatedRequired" | "Unavailable";
    detail: string;
  };
}

export interface SystemStatus {
  is_admin: boolean;
  failsafe_hotkey: string;
  app_version: string;
  github_repo: string;
  backends: BackendHealthItem[];
}

export interface ActiveTaskInfo {
  task_id: string;
  macro_id: string;
  macro_name: string;
  engine_mode: EngineMode;
  target_hwnd: number | null;
}

export interface ExecutionLogEntry {
  id: string;
  task_id: string;
  macro_name: string;
  engine_mode: EngineMode;
  started_at: string;
  ended_at: string;
  status: string;
  summary: string;
}

export interface RunnerStatusEvent {
  task_id: string;
  macro_id: string;
  macro_name: string;
  engine_mode: EngineMode;
  state: string;
  message: string;
}

export interface RunnerProgressEvent {
  task_id: string;
  current_step: number;
  total_steps: number;
  iteration: number;
}

export interface StartTaskPayload {
  macro_def: PhantomMacro;
  target_hwnd: number | null;
  engine_mode: EngineMode;
  spoof_activate: boolean;
  coord_space: CoordSpace;
  trigger_override: TriggerMode | null;
}

export interface ImportReport {
  source_format: string;
  imported_count: number;
  warnings: string[];
  unsupported_count: number;
  coord_mode_ambiguous: boolean;
}

export interface ImportResult {
  macros: PhantomMacro[];
  report: ImportReport;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  release_url: string;
  asset_name: string | null;
  download_url: string | null;
  sha256_url: string | null;
  published_at: string | null;
  notes: string;
}

export interface UpdateProgressEvent {
  downloaded: number;
  total: number | null;
  percent: number;
}
