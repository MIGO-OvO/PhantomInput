import { useEffect, useState } from "react";
import { ArrowUpCircle, OctagonX, Minus, Square, Copy, X } from "lucide-react";
import { isTauriEnv } from "../services/tauri";
import { useAppStore, type NavTab } from "../stores/useAppStore";

const TABS: { id: NavTab; label: string }[] = [
  { id: "runner", label: "控制台" },
  { id: "targeter", label: "窗口" },
  { id: "studio", label: "宏" },
  { id: "importer", label: "导入" },
  { id: "settings", label: "设置" },
];

export function TitleBar() {
  const { activeTab, setTab, selectedWindow, updateInfo, emergencyStop } = useAppStore();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriEnv()) return;
    let alive = true;
    import("@tauri-apps/api/window").then(({ getCurrentWindow }) => {
      const win = getCurrentWindow();
      win.isMaximized().then((m) => alive && setMaximized(m));
    });
    return () => {
      alive = false;
    };
  }, []);

  const winAction = async (act: "min" | "max" | "close") => {
    if (!isTauriEnv()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    if (act === "min") await win.minimize();
    else if (act === "max") {
      await win.toggleMaximize();
      setMaximized(await win.isMaximized());
    } else {
      await win.close();
    }
  };

  return (
    <header
      data-tauri-drag-region
      className="h-[38px] shrink-0 bg-surface border-b border-[#262930] px-3 flex items-center justify-between select-none"
    >
      <div className="flex items-center gap-3 min-w-0">
        <div data-tauri-drag-region className="flex items-center gap-2 font-bold text-xs tracking-tight shrink-0">
          <span className="w-2.5 h-2.5 rounded-xs bg-[#F97316]" />
          <span>PHANTOM<span className="text-[#F97316]">INPUT</span></span>
        </div>

        <nav className="flex items-center gap-0.5 bg-well border-hair rounded p-0.5">
          {TABS.map((t) => {
            const active = activeTab === t.id;
            return (
              <button
                key={t.id}
                onClick={() => setTab(t.id)}
                className={`px-2.5 py-0.5 rounded-xs text-xs font-medium transition ${
                  active ? "bg-[#F97316] text-[#111214] font-semibold" : "text-muted hover:text-[#F3F4F6]"
                }`}
              >
                {t.label}
              </button>
            );
          })}
        </nav>
      </div>

      <div className="flex items-center gap-2 h-full shrink-0">
        {updateInfo?.has_update && (
          <button
            onClick={() => setTab("settings")}
            className="flex items-center gap-1 px-2 py-0.5 rounded bg-[#F97316]/15 border border-[#F97316]/40 text-[#FB923C] text-[11px] font-medium tabular"
          >
            <ArrowUpCircle className="w-3 h-3" />
            v{updateInfo.latest_version}
          </button>
        )}

        <div className="px-2 py-0.5 rounded bg-well border-hair text-[11px] tabular flex items-center gap-1.5 max-w-[200px]">
          <span
            className={`w-1.5 h-1.5 rounded-full shrink-0 ${
              selectedWindow ? "bg-[#22C55E]" : "bg-[#525866]"
            }`}
          />
          <span className="truncate text-[#F3F4F6]">
            {selectedWindow ? `${selectedWindow.exe_name}` : "未绑定游戏"}
          </span>
        </div>

        <button
          onClick={emergencyStop}
          className="flex items-center gap-1 px-2.5 py-1 rounded bg-[#EF4444]/15 hover:bg-[#EF4444] text-[#F87171] hover:text-white border border-[#EF4444]/40 text-[11px] font-bold transition"
        >
          <OctagonX className="w-3 h-3" />
          急停 F12
        </button>

        <div className="flex items-center h-full -mr-3 ml-1 border-l border-[#262930]">
          <button
            onClick={() => winAction("min")}
            aria-label="最小化"
            className="h-full px-3 flex items-center justify-center text-muted hover:text-white hover:bg-white/5 transition"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => winAction("max")}
            aria-label="最大化"
            className="h-full px-3 flex items-center justify-center text-muted hover:text-white hover:bg-white/5 transition"
          >
            {maximized ? <Copy className="w-3 h-3" /> : <Square className="w-3 h-3" />}
          </button>
          <button
            onClick={() => winAction("close")}
            aria-label="关闭"
            className="h-full px-3 flex items-center justify-center text-muted hover:text-white hover:bg-[#EF4444] transition"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </header>
  );
}
