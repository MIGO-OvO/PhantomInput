import { useState } from "react";
import { Play, Square, Layers, Zap, Cpu, Radio, ChevronLeft, ChevronRight, ShieldAlert } from "lucide-react";
import { ipc } from "../services/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { EngineMode, TriggerMode } from "../types/ipc";

const ENGINES: {
  mode: EngineMode;
  label: string;
  tags: string[];
  icon: typeof Layers;
}[] = [
  { mode: "Win32Background", label: "后台消息", tags: ["后台", "Win32"], icon: Layers },
  { mode: "QuickSwitch", label: "瞬切复原", tags: ["伪后台", "Scan"], icon: Zap },
  { mode: "SendInputFallback", label: "前台扫描", tags: ["前台", "Scan"], icon: Radio },
  { mode: "VhfHardware", label: "虚拟驱动", tags: ["HID", "内核"], icon: Cpu },
];

export function RunnerView() {
  const {
    macros,
    selectedMacroId,
    setSelectedMacroId,
    selectedWindow,
    engineMode,
    setEngineMode,
    spoofActivate,
    setSpoofActivate,
    activeTasks,
    progressMap,
    logs,
    systemStatus,
    refreshRuntime,
    setToast,
    setTab,
  } = useAppStore();

  const [triggerKind, setTriggerKind] = useState<"Once" | "Repeat" | "Interval">("Once");
  const [repeatCount, setRepeatCount] = useState(3);
  const [intervalMs, setIntervalMs] = useState(500);
  const [humanize, setHumanize] = useState(false);
  const [logPage, setLogPage] = useState(0);
  const [busy, setBusy] = useState(false);

  const selectedMacro = macros.find((m) => m.id === selectedMacroId) ?? null;
  const vhfReady =
    systemStatus?.backends.find((b) => b.mode === "VhfHardware")?.health.status === "Ready";

  const logsPerPage = 4;
  const totalLogPages = Math.max(1, Math.ceil(logs.length / logsPerPage));
  const curLogPage = Math.min(logPage, totalLogPages - 1);
  const pagedLogs = logs.slice(curLogPage * logsPerPage, curLogPage * logsPerPage + logsPerPage);

  const firstTask = activeTasks[0] ?? null;
  const firstProg = firstTask ? progressMap[firstTask.task_id] : null;

  const handleToggleRun = async () => {
    if (firstTask) {
      await ipc.stopMacroTask(firstTask.task_id);
      await refreshRuntime();
      return;
    }
    if (!selectedMacro) return;
    setBusy(true);
    try {
      const triggerOverride: TriggerMode =
        triggerKind === "Once"
          ? { mode: "Once" }
          : triggerKind === "Repeat"
            ? { mode: "RepeatCount", count: Math.max(1, repeatCount) }
            : { mode: "Interval", period_ms: Math.max(20, intervalMs) };

      const macroPayload = {
        ...selectedMacro,
        humanize_override: { ...selectedMacro.humanize_override, enabled: humanize, delay_sigma_ms: 4 },
      };

      await ipc.startMacroTask({
        macro_def: macroPayload,
        target_hwnd: selectedWindow?.hwnd ?? null,
        engine_mode: engineMode,
        spoof_activate: spoofActivate,
        coord_space: selectedMacro.target_hint.coord_space,
        trigger_override: triggerOverride,
      });
      await refreshRuntime();
    } catch (e) {
      setToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="h-full flex flex-col gap-2.5 overflow-hidden">
      <div className="flex-1 min-h-0 grid grid-cols-12 gap-2.5 overflow-hidden">
        {/* 左栏：宏槽位与触发 */}
        <section className="col-span-5 min-[1040px]:col-span-4 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-[#F3F4F6]">宏任务</span>
              <button
                onClick={() => setTab("targeter")}
                className="text-[11px] text-[#F97316] hover:underline"
              >
                {selectedWindow ? `${selectedWindow.client_width}×${selectedWindow.client_height}` : "绑定窗口"}
              </button>
            </div>

            <select
              value={selectedMacroId ?? ""}
              onChange={(e) => setSelectedMacroId(e.target.value || null)}
              className="w-full bg-well border-hair rounded px-2.5 py-2 text-xs text-[#F3F4F6] focus:border-[#F97316] focus:outline-none"
            >
              {macros.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name} · {m.actions.length}步
                </option>
              ))}
            </select>

            <div className="grid grid-cols-3 gap-1 bg-well border-hair rounded p-0.5 text-xs">
              {(
                [
                  ["Once", "单次"],
                  ["Repeat", "循环"],
                  ["Interval", "定时"],
                ] as const
              ).map(([k, label]) => (
                <button
                  key={k}
                  onClick={() => setTriggerKind(k)}
                  className={`py-1.5 rounded-xs font-medium transition ${
                    triggerKind === k ? "bg-[#F97316] text-[#111214] font-semibold" : "text-muted"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            {triggerKind !== "Once" && (
              <div className="flex items-center justify-between bg-well border-hair rounded px-2.5 py-1.5 text-xs tabular">
                <span className="text-muted">{triggerKind === "Repeat" ? "次数" : "间隔 (ms)"}</span>
                <input
                  type="number"
                  min={triggerKind === "Repeat" ? 1 : 20}
                  value={triggerKind === "Repeat" ? repeatCount : intervalMs}
                  onChange={(e) =>
                    triggerKind === "Repeat"
                      ? setRepeatCount(Number(e.target.value))
                      : setIntervalMs(Number(e.target.value))
                  }
                  className="w-20 bg-surface border-hair rounded px-2 py-0.5 text-right text-[#F3F4F6] focus:outline-none"
                />
              </div>
            )}

            <label className="flex items-center justify-between bg-well border-hair rounded px-2.5 py-2 text-xs cursor-pointer">
              <span>随机延时微抖</span>
              <input
                type="checkbox"
                checked={humanize}
                onChange={(e) => setHumanize(e.target.checked)}
                className="accent-[#F97316]"
              />
            </label>

            {selectedWindow && selectedWindow.warnings.length > 0 && (
              <button
                onClick={() => setTab("targeter")}
                className="w-full flex items-center gap-1.5 bg-[#EF4444]/10 border border-[#EF4444]/40 rounded px-2.5 py-1.5 text-[11px] text-[#FCA5A5] text-left"
              >
                <ShieldAlert className="w-3.5 h-3.5 shrink-0 text-[#EF4444]" />
                <span className="truncate">{selectedWindow.warnings[0]}</span>
              </button>
            )}
          </div>

          <button
            onClick={handleToggleRun}
            disabled={busy || (!selectedMacro && !firstTask)}
            className={`w-full py-2.5 rounded font-bold text-xs flex items-center justify-center gap-1.5 transition ${
              firstTask
                ? "bg-[#EF4444] text-white"
                : "bg-[#F97316] hover:bg-[#FB923C] text-[#111214] disabled:opacity-40"
            }`}
          >
            {firstTask ? <Square className="w-3.5 h-3.5 fill-current" /> : <Play className="w-3.5 h-3.5 fill-current" />}
            {firstTask ? "停止" : "启动"}
          </button>
        </section>

        {/* 中栏：2×2 硬件输入引擎拨盘 */}
        <section className="col-span-7 min-[1040px]:col-span-5 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold">输入引擎</span>
            <span className="text-[11px] text-[#22C55E] tabular">1ms 高精度</span>
          </div>

          <div className="grid grid-cols-2 gap-2 my-2 flex-1 min-h-0">
            {ENGINES.map((eng) => {
              const Icon = eng.icon;
              const active = engineMode === eng.mode;
              const disabled = eng.mode === "VhfHardware" && !vhfReady;
              return (
                <button
                  key={eng.mode}
                  disabled={disabled}
                  onClick={() => setEngineMode(eng.mode)}
                  className={`rounded border p-3 flex flex-col justify-between text-left transition ${
                    active
                      ? "bg-[#F97316]/12 border-[#F97316] text-[#F3F4F6]"
                      : "bg-well border-[#262930] text-muted hover:border-[#3A3F4B]"
                  } ${disabled ? "opacity-40 cursor-not-allowed" : ""}`}
                >
                  <div className="flex items-center justify-between">
                    <Icon className={`w-4 h-4 ${active ? "text-[#F97316]" : "text-muted"}`} />
                    <span
                      className={`w-2 h-2 rounded-full ${
                        active ? "bg-[#F97316]" : disabled ? "bg-[#525866]" : "bg-[#22C55E]/60"
                      }`}
                    />
                  </div>
                  <div className="space-y-1">
                    <div className="text-xs font-semibold text-[#F3F4F6]">{eng.label}</div>
                    <div className="flex gap-1">
                      {eng.tags.map((t) => (
                        <span key={t} className="text-[10px] px-1.5 py-0.5 rounded bg-surface border-hair tabular">
                          {t}
                        </span>
                      ))}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>

          <label className="flex items-center justify-between bg-well border-hair rounded px-2.5 py-2 text-xs cursor-pointer">
            <span>WM_ACTIVATE 唤醒伪装</span>
            <input
              type="checkbox"
              checked={spoofActivate}
              onChange={(e) => setSpoofActivate(e.target.checked)}
              className="accent-[#F97316]"
            />
          </label>
        </section>

        {/* 右栏：遥测与固定4行分页日志（窄窗隐藏并降级到底条） */}
        <section className="hidden min-[1040px]:flex col-span-3 bg-surface border-hair rounded-md p-3 flex-col justify-between overflow-hidden">
          <div className="grid grid-cols-2 gap-2 tabular">
            <div className="bg-well border-hair rounded p-2">
              <div className="text-[10px] text-muted">步进</div>
              <div className="text-sm font-bold mt-0.5">
                {firstProg ? `${firstProg.current_step}/${firstProg.total_steps}` : "0/0"}
              </div>
            </div>
            <div className="bg-well border-hair rounded p-2">
              <div className="text-[10px] text-muted">活跃</div>
              <div className="text-sm font-bold text-[#22C55E] mt-0.5">{activeTasks.length}</div>
            </div>
            <div className="bg-well border-hair rounded p-2">
              <div className="text-[10px] text-muted">DPI</div>
              <div className="text-sm font-bold mt-0.5">{selectedWindow?.dpi ?? 96}</div>
            </div>
            <div className="bg-well border-hair rounded p-2">
              <div className="text-[10px] text-muted">权限</div>
              <div className={`text-sm font-bold mt-0.5 ${systemStatus?.is_admin ? "text-[#22C55E]" : "text-[#F97316]"}`}>
                {systemStatus?.is_admin ? "Admin" : "User"}
              </div>
            </div>
          </div>

          <div className="flex-1 min-h-0 flex flex-col justify-between mt-2.5">
            <div className="flex items-center justify-between text-[11px] text-muted">
              <span>记录</span>
              <div className="flex items-center gap-1 tabular">
                <button
                  onClick={() => setLogPage((p) => Math.max(0, p - 1))}
                  className="p-0.5 rounded bg-well border-hair hover:text-white"
                >
                  <ChevronLeft className="w-3 h-3" />
                </button>
                <span>{curLogPage + 1}/{totalLogPages}</span>
                <button
                  onClick={() => setLogPage((p) => Math.min(totalLogPages - 1, p + 1))}
                  className="p-0.5 rounded bg-well border-hair hover:text-white"
                >
                  <ChevronRight className="w-3 h-3" />
                </button>
              </div>
            </div>

            <div className="space-y-1.5 my-1.5 flex-1">
              {pagedLogs.map((l) => (
                <div key={l.id} className="bg-well border-hair rounded px-2 py-1.5 text-[11px] flex items-center justify-between gap-2">
                  <span className="truncate text-[#F3F4F6]">{l.macro_name}</span>
                  <span className={l.status === "completed" ? "text-[#22C55E]" : "text-[#EF4444]"}>
                    {l.status}
                  </span>
                </div>
              ))}
              {pagedLogs.length === 0 && (
                <div className="h-full flex items-center justify-center text-[11px] text-muted">空</div>
              )}
            </div>
          </div>
        </section>
      </div>

      {/* 窄屏自适应底条 */}
      <div className="flex min-[1040px]:hidden shrink-0 bg-surface border-hair rounded-md px-3 py-1.5 items-center justify-between text-xs tabular">
        <span>步进 {firstProg ? `${firstProg.current_step}/${firstProg.total_steps}` : "0/0"} · 活跃 {activeTasks.length}</span>
        <span className="text-[#22C55E]">1ms 调度就绪</span>
      </div>
    </div>
  );
}
