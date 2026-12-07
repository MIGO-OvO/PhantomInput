import { useState } from "react";
import { Crosshair, RefreshCw, Send, MousePointerClick, ShieldAlert, ChevronLeft, ChevronRight } from "lucide-react";
import { ipc } from "../services/tauri";
import { useAppStore } from "../stores/useAppStore";

export function TargeterView() {
  const {
    windows,
    selectedWindow,
    setSelectedWindow,
    refreshWindows,
    engineMode,
    spoofActivate,
    setToast,
  } = useAppStore();

  const [filter, setFilter] = useState("");
  const [page, setPage] = useState(0);
  const [countdown, setCountdown] = useState<number | null>(null);
  const [probeKey, setProbeKey] = useState("Space");
  const [probeStatus, setProbeStatus] = useState("");

  const filtered = windows.filter((w) => {
    const q = filter.trim().toLowerCase();
    if (!q) return true;
    return (
      w.title.toLowerCase().includes(q) ||
      w.exe_name.toLowerCase().includes(q) ||
      w.class_name.toLowerCase().includes(q)
    );
  });

  const perPage = 6;
  const totalPages = Math.max(1, Math.ceil(filtered.length / perPage));
  const curPage = Math.min(page, totalPages - 1);
  const rows = filtered.slice(curPage * perPage, curPage * perPage + perPage);

  const handleTimedPick = () => {
    if (countdown !== null) return;
    let left = 3;
    setCountdown(left);
    const timer = window.setInterval(async () => {
      left -= 1;
      if (left > 0) {
        setCountdown(left);
        return;
      }
      window.clearInterval(timer);
      setCountdown(null);
      try {
        const picked = await ipc.pickWindowAtCursor();
        setSelectedWindow(picked.root_window);
        setToast(`${picked.root_window.exe_name} · ${picked.root_window.hwnd}`);
      } catch (e) {
        setToast(String(e));
      }
    }, 1000);
  };

  const handleProbe = async (probeKind: "key" | "click") => {
    if (!selectedWindow) return;
    setProbeStatus("...");
    try {
      const msg = await ipc.sendProbeInput({
        hwnd: selectedWindow.hwnd,
        engineMode,
        spoofActivate,
        probeKind,
        key: probeKey,
        button: "Left",
        normX: 0.5,
        normY: 0.5,
        coordSpace: "WindowNormalized",
      });
      setProbeStatus(msg);
    } catch (e) {
      setProbeStatus(String(e));
    }
  };

  return (
    <div className="h-full grid grid-cols-12 gap-2.5 overflow-hidden">
      <section className="col-span-7 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
        <div className="flex items-center gap-2">
          <input
            type="text"
            placeholder="进程 / 标题 / 类名"
            value={filter}
            onChange={(e) => {
              setFilter(e.target.value);
              setPage(0);
            }}
            className="flex-1 bg-well border-hair rounded px-2.5 py-1.5 text-xs focus:border-[#F97316] focus:outline-none"
          />
          <button
            onClick={refreshWindows}
            className="px-2.5 py-1.5 rounded bg-well border-hair hover:border-[#3A3F4B] text-xs flex items-center gap-1"
          >
            <RefreshCw className="w-3.5 h-3.5" /> 刷新
          </button>
          <button
            onClick={handleTimedPick}
            className="px-3 py-1.5 rounded bg-[#F97316] hover:bg-[#FB923C] text-[#111214] text-xs font-semibold flex items-center gap-1 tabular"
          >
            <Crosshair className="w-3.5 h-3.5" />
            {countdown !== null ? `${countdown}s` : "捕获 3s"}
          </button>
        </div>

        <div className="flex-1 min-h-0 flex flex-col justify-start gap-1.5 my-2.5 overflow-hidden">
          {rows.map((w) => {
            const active = selectedWindow?.hwnd === w.hwnd;
            return (
              <button
                key={w.hwnd}
                onClick={() => setSelectedWindow(w)}
                className={`w-full text-left rounded border px-3 py-2 flex items-center justify-between gap-2 transition ${
                  active ? "bg-[#F97316]/12 border-[#F97316]" : "bg-well border-[#262930] hover:border-[#3A3F4B]"
                }`}
              >
                <div className="min-w-0">
                  <div className="text-xs font-semibold text-[#F3F4F6] truncate">{w.title}</div>
                  <div className="text-[11px] text-muted tabular truncate">
                    {w.exe_name} · {w.class_name}
                  </div>
                </div>
                <div className="flex items-center gap-1.5 shrink-0 tabular text-[11px]">
                  <span className="px-1.5 py-0.5 rounded bg-surface border-hair">
                    {w.client_width}×{w.client_height}
                  </span>
                  <span className="px-1.5 py-0.5 rounded bg-surface border-hair text-[#F97316]">
                    {w.recommended_mode === "QuickSwitch" ? "Mode C" : "Mode B"}
                  </span>
                </div>
              </button>
            );
          })}
          {rows.length === 0 && (
            <div className="flex-1 flex items-center justify-center text-xs text-muted">无匹配窗口</div>
          )}
        </div>

        <div className="flex items-center justify-between text-xs text-muted tabular">
          <span>{filtered.length} 个窗口</span>
          <div className="flex items-center gap-1.5">
            <button
              onClick={() => setPage((p) => Math.max(0, p - 1))}
              className="p-1 rounded bg-well border-hair hover:text-white"
            >
              <ChevronLeft className="w-3.5 h-3.5" />
            </button>
            <span>{curPage + 1} / {totalPages}</span>
            <button
              onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
              className="p-1 rounded bg-well border-hair hover:text-white"
            >
              <ChevronRight className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </section>

      <section className="col-span-5 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
        {!selectedWindow ? (
          <div className="m-auto text-xs text-muted">选择或捕获游戏窗口</div>
        ) : (
          <>
            <div className="space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold truncate">{selectedWindow.exe_name}</span>
                <span className="text-[11px] px-2 py-0.5 rounded bg-[#F97316]/15 text-[#FB923C] border border-[#F97316]/30">
                  {selectedWindow.framework_hint}
                </span>
              </div>

              <div className="grid grid-cols-2 gap-2 tabular text-xs">
                <div className="bg-well border-hair rounded p-2">
                  <div className="text-[10px] text-muted">HWND</div>
                  <div className="font-mono font-semibold mt-0.5">{selectedWindow.hwnd}</div>
                </div>
                <div className="bg-well border-hair rounded p-2">
                  <div className="text-[10px] text-muted">DPI</div>
                  <div className="font-semibold mt-0.5">{selectedWindow.dpi}</div>
                </div>
                <div className="bg-well border-hair rounded p-2">
                  <div className="text-[10px] text-muted">尺寸</div>
                  <div className="font-semibold mt-0.5">
                    {selectedWindow.client_width}×{selectedWindow.client_height}
                  </div>
                </div>
                <div className="bg-well border-hair rounded p-2">
                  <div className="text-[10px] text-muted">权限</div>
                  <div className={`font-semibold mt-0.5 ${selectedWindow.is_elevated ? "text-[#F97316]" : "text-[#22C55E]"}`}>
                    {selectedWindow.is_elevated === null ? "受保护" : selectedWindow.is_elevated ? "Admin" : "User"}
                  </div>
                </div>
              </div>

              {selectedWindow.warnings.length > 0 && (
                <div className="bg-[#EF4444]/10 border border-[#EF4444]/35 rounded p-2.5 space-y-2 text-[11px] text-[#FCA5A5]">
                  <div className="flex items-start gap-1.5">
                    <ShieldAlert className="w-3.5 h-3.5 shrink-0 text-[#EF4444] mt-0.5" />
                    <span className="line-clamp-3">{selectedWindow.warnings[0]}</span>
                  </div>
                  {selectedWindow.is_elevated && (
                    <button
                      onClick={() => ipc.relaunchAsAdmin().catch((e) => setToast(String(e)))}
                      className="px-2.5 py-1 rounded bg-[#F97316] text-[#111214] font-semibold"
                    >
                      提权重启
                    </button>
                  )}
                </div>
              )}
            </div>

            <div className="bg-well border-hair rounded p-2.5 space-y-2">
              <div className="flex items-center gap-2 text-xs">
                <select
                  value={probeKey}
                  onChange={(e) => setProbeKey(e.target.value)}
                  className="bg-surface border-hair rounded px-2 py-1.5 text-xs"
                >
                  <option value="Space">Space</option>
                  <option value="KeyW">W</option>
                  <option value="KeyF">F</option>
                  <option value="KeyE">E</option>
                  <option value="Enter">Enter</option>
                  <option value="Escape">Esc</option>
                </select>
                <button
                  onClick={() => handleProbe("key")}
                  className="flex-1 py-1.5 rounded bg-[#F97316] hover:bg-[#FB923C] text-[#111214] font-semibold flex items-center justify-center gap-1"
                >
                  <Send className="w-3.5 h-3.5" /> 测试按键
                </button>
                <button
                  onClick={() => handleProbe("click")}
                  className="flex-1 py-1.5 rounded bg-surface border-hair hover:border-[#F97316] font-semibold flex items-center justify-center gap-1"
                >
                  <MousePointerClick className="w-3.5 h-3.5" /> 测试点击
                </button>
              </div>
              {probeStatus && (
                <div className="text-[11px] font-mono text-[#22C55E] truncate tabular">{probeStatus}</div>
              )}
            </div>
          </>
        )}
      </section>
    </div>
  );
}
