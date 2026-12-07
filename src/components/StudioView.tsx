import { useEffect, useRef, useState } from "react";
import { Plus, Save, Download, Trash2, AlertTriangle, Circle, ChevronLeft, ChevronRight, ArrowUp, ArrowDown } from "lucide-react";
import { ipc, isTauriEnv } from "../services/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { MacroAction, MouseButton, PhantomMacro } from "../types/ipc";

const KEYS = [
  "KeyW", "KeyA", "KeyS", "KeyD", "KeyQ", "KeyE", "KeyR", "KeyF", "KeyG",
  "Space", "Enter", "Escape", "Tab", "LShift", "LControl", "LAlt",
  "Digit1", "Digit2", "Digit3", "Digit4", "F1", "F2", "F3", "F4",
  "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight",
];

function domCodeToCanonical(code: string): string | null {
  if (/^Key[A-Z]$/.test(code) || /^Digit[0-9]$/.test(code) || /^F([1-9]|1[0-2])$/.test(code)) {
    return code;
  }
  const map: Record<string, string> = {
    Space: "Space", Enter: "Enter", Escape: "Escape", Tab: "Tab", Backspace: "Backspace",
    ShiftLeft: "LShift", ShiftRight: "RShift", ControlLeft: "LControl", ControlRight: "RControl",
    AltLeft: "LAlt", AltRight: "RAlt", ArrowUp: "ArrowUp", ArrowDown: "ArrowDown",
    ArrowLeft: "ArrowLeft", ArrowRight: "ArrowRight",
  };
  return map[code] ?? null;
}

function unclosedWarnings(m: PhantomMacro): string[] {
  const keys = new Set<string>();
  const btns = new Set<string>();
  for (const a of m.actions) {
    if (a.type === "KeyDown") keys.add(a.key);
    if (a.type === "KeyUp") keys.delete(a.key);
    if (a.type === "MouseButtonDown") btns.add(a.button);
    if (a.type === "MouseButtonUp") btns.delete(a.button);
  }
  return [...[...keys].map((k) => `未闭合:${k}`), ...[...btns].map((b) => `未闭合:${b}`)];
}

export function StudioView() {
  const { macros, selectedMacroId, setSelectedMacroId, refreshMacros, setToast } = useAppStore();
  const current = macros.find((m) => m.id === selectedMacroId) ?? null;

  const [draft, setDraft] = useState<PhantomMacro | null>(current);
  const [macroPage, setMacroPage] = useState(0);
  const [stepPage, setStepPage] = useState(0);
  const [recording, setRecording] = useState(false);
  const lastRecTs = useRef<number>(0);

  useEffect(() => {
    setDraft(current ? structuredClone(current) : null);
    setStepPage(0);
    setRecording(false);
  }, [current?.id]);

  useEffect(() => {
    if (!recording || !draft) return;
    lastRecTs.current = performance.now();

    const onKey = (ev: KeyboardEvent, down: boolean) => {
      ev.preventDefault();
      if (ev.repeat) return;
      const canonical = domCodeToCanonical(ev.code);
      if (!canonical) return;
      const now = performance.now();
      const deltaUs = Math.max(1000, Math.round((now - lastRecTs.current) * 1000));
      lastRecTs.current = now;

      setDraft((prev) => {
        if (!prev) return prev;
        const nextActions: MacroAction[] = [...prev.actions];
        if (nextActions.length > 0 && deltaUs >= 5000) {
          nextActions.push({ type: "Delay", duration_us: deltaUs });
        }
        nextActions.push({ type: down ? "KeyDown" : "KeyUp", key: canonical });
        return { ...prev, actions: nextActions };
      });
    };

    const downFn = (e: KeyboardEvent) => onKey(e, true);
    const upFn = (e: KeyboardEvent) => onKey(e, false);
    window.addEventListener("keydown", downFn);
    window.addEventListener("keyup", upFn);
    return () => {
      window.removeEventListener("keydown", downFn);
      window.removeEventListener("keyup", upFn);
    };
  }, [recording, Boolean(draft)]);

  const mPerPage = 6;
  const totalMPages = Math.max(1, Math.ceil(macros.length / mPerPage));
  const curMPage = Math.min(macroPage, totalMPages - 1);
  const pagedMacros = macros.slice(curMPage * mPerPage, curMPage * mPerPage + mPerPage);

  const sPerPage = 6;
  const totalSPages = draft ? Math.max(1, Math.ceil(draft.actions.length / sPerPage)) : 1;
  const curSPage = Math.min(stepPage, totalSPages - 1);
  const pagedSteps = draft
    ? draft.actions.slice(curSPage * sPerPage, curSPage * sPerPage + sPerPage)
    : [];

  const handleNew = async () => {
    const id = crypto.randomUUID();
    const fresh: PhantomMacro = {
      schema_version: 1,
      id,
      name: `宏 ${macros.length + 1}`,
      source: { vendor: "user", format: "pmacro_v1", original_guid: null, imported_at: new Date().toISOString() },
      trigger: { mode: "Once" },
      target_hint: { coord_space: "WindowClient", recommended_backend: "Win32Background" },
      humanize_override: { enabled: false, delay_sigma_ms: 4, mouse_bezier: false },
      actions: [
        { type: "KeyDown", key: "KeyF" },
        { type: "Delay", duration_us: 40000 },
        { type: "KeyUp", key: "KeyF" },
      ],
    };
    await ipc.saveMacro(fresh);
    await refreshMacros();
    setSelectedMacroId(id);
  };

  const handleExport = async () => {
    if (!draft || !isTauriEnv()) return;
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      defaultPath: `${draft.name}.pmacro.json`,
      filters: [{ name: "PhantomMacro", extensions: ["json"] }],
    });
    if (path) {
      await ipc.exportMacroFile(draft.id, path);
      setToast("已导出");
    }
  };

  const addAct = (act: MacroAction) => {
    if (!draft) return;
    const next = [...draft.actions, act];
    setDraft({ ...draft, actions: next });
    setStepPage(Math.floor((next.length - 1) / sPerPage));
  };

  const moveAct = (absIdx: number, dir: -1 | 1) => {
    if (!draft) return;
    const target = absIdx + dir;
    if (target < 0 || target >= draft.actions.length) return;
    const next = [...draft.actions];
    [next[absIdx], next[target]] = [next[target], next[absIdx]];
    setDraft({ ...draft, actions: next });
  };

  const warns = draft ? unclosedWarnings(draft) : [];

  return (
    <div className="h-full grid grid-cols-12 gap-2.5 overflow-hidden">
      <section className="col-span-4 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
        <div className="flex items-center justify-between">
          <span className="text-xs font-semibold">宏库</span>
          <button
            onClick={handleNew}
            className="px-2.5 py-1 rounded bg-[#F97316] hover:bg-[#FB923C] text-[#111214] text-xs font-semibold flex items-center gap-1"
          >
            <Plus className="w-3.5 h-3.5" /> 新建
          </button>
        </div>

        <div className="flex-1 min-h-0 flex flex-col gap-1.5 my-2.5 overflow-hidden">
          {pagedMacros.map((m) => (
            <div
              key={m.id}
              onClick={() => setSelectedMacroId(m.id)}
              className={`cursor-pointer rounded border px-2.5 py-2 flex items-center justify-between transition ${
                selectedMacroId === m.id
                  ? "bg-[#F97316]/12 border-[#F97316]"
                  : "bg-well border-[#262930] hover:border-[#3A3F4B]"
              }`}
            >
              <div className="min-w-0">
                <div className="text-xs font-semibold truncate">{m.name}</div>
                <div className="text-[11px] text-muted tabular">
                  {m.source.vendor} · {m.actions.length} 步
                </div>
              </div>
              <button
                onClick={(e) => {
                  e.stopPropagation();
                  ipc.deleteMacro(m.id).then(refreshMacros);
                }}
                className="text-muted hover:text-[#EF4444] p-1"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </div>
          ))}
        </div>

        <div className="flex items-center justify-between text-xs text-muted tabular">
          <span>{macros.length} 项</span>
          <div className="flex items-center gap-1.5">
            <button onClick={() => setMacroPage((p) => Math.max(0, p - 1))} className="p-1 rounded bg-well border-hair">
              <ChevronLeft className="w-3.5 h-3.5" />
            </button>
            <span>{curMPage + 1}/{totalMPages}</span>
            <button onClick={() => setMacroPage((p) => Math.min(totalMPages - 1, p + 1))} className="p-1 rounded bg-well border-hair">
              <ChevronRight className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </section>

      <section className="col-span-8 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
        {!draft ? (
          <div className="m-auto text-xs text-muted">选择宏</div>
        ) : (
          <>
            <div className="space-y-2">
              <div className="flex items-center gap-2">
                <input
                  type="text"
                  value={draft.name}
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  className="flex-1 bg-well border-hair rounded px-2.5 py-1.5 text-xs font-semibold focus:border-[#F97316] focus:outline-none"
                />
                <button
                  onClick={() => setRecording((r) => !r)}
                  className={`px-2.5 py-1.5 rounded border text-xs font-semibold flex items-center gap-1 ${
                    recording ? "bg-[#EF4444] border-[#EF4444] text-white" : "bg-well border-[#262930] text-[#F3F4F6]"
                  }`}
                >
                  <Circle className={`w-3 h-3 ${recording ? "fill-current" : "text-[#EF4444]"}`} />
                  {recording ? "停止录制" : "录制"}
                </button>
                <button
                  onClick={handleExport}
                  className="px-2.5 py-1.5 rounded bg-well border-hair hover:border-[#3A3F4B] text-xs flex items-center gap-1"
                >
                  <Download className="w-3.5 h-3.5" /> 导出
                </button>
                <button
                  onClick={() => ipc.saveMacro(draft).then(() => { refreshMacros(); setToast("已保存"); })}
                  className="px-3 py-1.5 rounded bg-[#22C55E] hover:bg-[#4ADE80] text-[#111214] text-xs font-bold flex items-center gap-1"
                >
                  <Save className="w-3.5 h-3.5" /> 保存
                </button>
              </div>

              <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                <button onClick={() => addAct({ type: "KeyDown", key: "KeyW" })} className="px-2 py-1 rounded bg-well border-hair">+按下</button>
                <button onClick={() => addAct({ type: "KeyUp", key: "KeyW" })} className="px-2 py-1 rounded bg-well border-hair">+松开</button>
                <button onClick={() => addAct({ type: "Delay", duration_us: 50000 })} className="px-2 py-1 rounded bg-well border-hair">+延时</button>
                <button onClick={() => addAct({ type: "MouseButtonDown", button: "Left" })} className="px-2 py-1 rounded bg-well border-hair">+鼠标压</button>
                <button onClick={() => addAct({ type: "MouseButtonUp", button: "Left" })} className="px-2 py-1 rounded bg-well border-hair">+鼠标抬</button>
                <button onClick={() => addAct({ type: "MouseMoveAbs", x: 0.5, y: 0.5, coord_space: "WindowNormalized" })} className="px-2 py-1 rounded bg-well border-hair">+定位</button>
                {warns.length > 0 && (
                  <span className="ml-auto px-2 py-0.5 rounded bg-[#F97316]/15 border border-[#F97316]/40 text-[#FB923C] flex items-center gap-1">
                    <AlertTriangle className="w-3 h-3" /> {warns[0]}
                  </span>
                )}
              </div>
            </div>

            <div className="flex-1 min-h-0 flex flex-col gap-1.5 my-2 overflow-hidden">
              {pagedSteps.map((act, localIdx) => {
                const absIdx = curSPage * sPerPage + localIdx;
                return (
                  <div key={absIdx} className="bg-well border-hair rounded px-2.5 py-1.5 flex items-center justify-between gap-2 text-xs tabular">
                    <span className="w-7 text-muted">#{absIdx + 1}</span>
                    <div className="flex-1 flex items-center gap-2 min-w-0">
                      {(act.type === "KeyDown" || act.type === "KeyUp") && (
                        <>
                          <span className={act.type === "KeyDown" ? "text-[#F97316] w-12" : "text-muted w-12"}>
                            {act.type === "KeyDown" ? "按下" : "松开"}
                          </span>
                          <select
                            value={act.key}
                            onChange={(e) => {
                              const next = [...draft.actions];
                              next[absIdx] = { ...act, key: e.target.value };
                              setDraft({ ...draft, actions: next });
                            }}
                            className="bg-surface border-hair rounded px-2 py-0.5 text-xs"
                          >
                            {KEYS.map((k) => <option key={k} value={k}>{k}</option>)}
                          </select>
                        </>
                      )}
                      {act.type === "Delay" && (
                        <>
                          <span className="text-[#22C55E] w-12">延时</span>
                          <input
                            type="number"
                            min={1}
                            value={Math.round(act.duration_us / 1000)}
                            onChange={(e) => {
                              const next = [...draft.actions];
                              next[absIdx] = { type: "Delay", duration_us: Math.max(1, Number(e.target.value)) * 1000 };
                              setDraft({ ...draft, actions: next });
                            }}
                            className="w-20 bg-surface border-hair rounded px-2 py-0.5 text-xs"
                          />
                          <span className="text-muted">ms</span>
                        </>
                      )}
                      {(act.type === "MouseButtonDown" || act.type === "MouseButtonUp") && (
                        <>
                          <span className="text-sky-400 w-12">{act.type === "MouseButtonDown" ? "鼠压" : "鼠抬"}</span>
                          <select
                            value={act.button}
                            onChange={(e) => {
                              const next = [...draft.actions];
                              next[absIdx] = { ...act, button: e.target.value as MouseButton };
                              setDraft({ ...draft, actions: next });
                            }}
                            className="bg-surface border-hair rounded px-2 py-0.5 text-xs"
                          >
                            <option value="Left">左键</option>
                            <option value="Right">右键</option>
                            <option value="Middle">中键</option>
                            <option value="X1">X1</option>
                            <option value="X2">X2</option>
                          </select>
                        </>
                      )}
                      {act.type === "MouseMoveAbs" && (
                        <span className="truncate">定位 ({act.x.toFixed(2)}, {act.y.toFixed(2)})</span>
                      )}
                      {act.type === "MouseMoveRel" && <span>相对 ({act.dx}, {act.dy})</span>}
                      {act.type === "MouseWheel" && <span>滚轮 ({act.delta_x}, {act.delta_y})</span>}
                      {act.type === "TextInput" && <span className="truncate">{act.text}</span>}
                    </div>
                    <div className="flex items-center gap-1">
                      <button onClick={() => moveAct(absIdx, -1)} className="p-0.5 text-muted hover:text-white"><ArrowUp className="w-3.5 h-3.5" /></button>
                      <button onClick={() => moveAct(absIdx, 1)} className="p-0.5 text-muted hover:text-white"><ArrowDown className="w-3.5 h-3.5" /></button>
                      <button
                        onClick={() => setDraft({ ...draft, actions: draft.actions.filter((_, i) => i !== absIdx) })}
                        className="p-0.5 text-muted hover:text-[#EF4444]"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>

            <div className="flex items-center justify-between text-xs text-muted tabular">
              <span>{draft.actions.length} 步</span>
              <div className="flex items-center gap-1.5">
                <button onClick={() => setStepPage((p) => Math.max(0, p - 1))} className="p-1 rounded bg-well border-hair"><ChevronLeft className="w-3.5 h-3.5" /></button>
                <span>{curSPage + 1}/{totalSPages}</span>
                <button onClick={() => setStepPage((p) => Math.min(totalSPages - 1, p + 1))} className="p-1 rounded bg-well border-hair"><ChevronRight className="w-3.5 h-3.5" /></button>
              </div>
            </div>
          </>
        )}
      </section>
    </div>
  );
}
