import { useState } from "react";
import { FolderOpen, Database, Check, AlertTriangle, ChevronLeft, ChevronRight } from "lucide-react";
import { ipc, isTauriEnv } from "../services/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { ImportResult } from "../types/ipc";

export function ImporterView() {
  const { refreshMacros, setToast, setTab } = useAppStore();
  const [result, setResult] = useState<ImportResult | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [page, setPage] = useState(0);

  const loadResult = (res: ImportResult) => {
    setResult(res);
    setSelectedIds(new Set(res.macros.map((m) => m.id)));
    setPage(0);
  };

  const handleScanGhub = async () => {
    try {
      const res = await ipc.scanLocalGhubMacros();
      loadResult(res);
    } catch (e) {
      setToast(String(e));
    }
  };

  const handlePickFile = async () => {
    if (!isTauriEnv()) return;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const file = await open({
        multiple: false,
        filters: [
          { name: "驱动宏文件", extensions: ["xml", "synapse3", "lua", "db", "json"] },
        ],
      });
      if (typeof file === "string") {
        const res = await ipc.previewImportFile(file);
        loadResult(res);
      }
    } catch (e) {
      setToast(String(e));
    }
  };

  const handleConfirm = async () => {
    if (!result) return;
    const picked = result.macros.filter((m) => selectedIds.has(m.id));
    if (picked.length === 0) return;
    try {
      const n = await ipc.confirmImportMacros(picked);
      await refreshMacros();
      setToast(`已导入 ${n} 条宏`);
      setTab("studio");
    } catch (e) {
      setToast(String(e));
    }
  };

  const macros = result?.macros ?? [];
  const perPage = 6;
  const totalPages = Math.max(1, Math.ceil(macros.length / perPage));
  const curPage = Math.min(page, totalPages - 1);
  const rows = macros.slice(curPage * perPage, curPage * perPage + perPage);

  return (
    <div className="h-full bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <button
            onClick={handleScanGhub}
            className="px-3 py-1.5 rounded bg-[#F97316] hover:bg-[#FB923C] text-[#111214] text-xs font-semibold flex items-center gap-1.5"
          >
            <Database className="w-3.5 h-3.5" /> 扫描 G HUB
          </button>
          <button
            onClick={handlePickFile}
            className="px-3 py-1.5 rounded bg-well border-hair hover:border-[#3A3F4B] text-xs font-semibold flex items-center gap-1.5"
          >
            <FolderOpen className="w-3.5 h-3.5" /> 打开文件
          </button>
          <div className="flex gap-1 text-[11px] text-muted">
            <span className="px-1.5 py-0.5 rounded bg-well border-hair">Razer XML</span>
            <span className="px-1.5 py-0.5 rounded bg-well border-hair">G HUB DB</span>
            <span className="px-1.5 py-0.5 rounded bg-well border-hair">LGS XML</span>
            <span className="px-1.5 py-0.5 rounded bg-well border-hair">Lua 子集</span>
          </div>
        </div>

        {result && (
          <div className="flex items-center gap-2 text-xs tabular">
            <span className="px-2 py-0.5 rounded bg-well border-hair text-[#22C55E]">
              {result.report.source_format}
            </span>
            {result.report.warnings.length > 0 && (
              <span className="px-2 py-0.5 rounded bg-[#F97316]/15 border border-[#F97316]/40 text-[#FB923C] flex items-center gap-1">
                <AlertTriangle className="w-3 h-3" /> {result.report.warnings.length}
              </span>
            )}
          </div>
        )}
      </div>

      <div className="flex-1 min-h-0 flex flex-col gap-1.5 my-2.5 overflow-hidden">
        {rows.map((m) => {
          const checked = selectedIds.has(m.id);
          return (
            <button
              key={m.id}
              onClick={() => {
                const next = new Set(selectedIds);
                if (checked) next.delete(m.id);
                else next.add(m.id);
                setSelectedIds(next);
              }}
              className={`w-full text-left rounded border px-3 py-2 flex items-center justify-between text-xs transition ${
                checked ? "bg-[#F97316]/10 border-[#F97316]" : "bg-well border-[#262930]"
              }`}
            >
              <div className="flex items-center gap-2.5 min-w-0">
                <span
                  className={`w-4 h-4 rounded-xs border flex items-center justify-center ${
                    checked ? "bg-[#F97316] border-[#F97316] text-[#111214]" : "border-[#3A3F4B]"
                  }`}
                >
                  {checked && <Check className="w-3 h-3" />}
                </span>
                <span className="font-semibold truncate">{m.name}</span>
              </div>
              <div className="flex items-center gap-2 text-[11px] text-muted tabular shrink-0">
                <span className="px-1.5 py-0.5 rounded bg-surface border-hair">{m.source.vendor}</span>
                <span>{m.actions.length} 步</span>
              </div>
            </button>
          );
        })}
        {!result && (
          <div className="flex-1 flex items-center justify-center text-xs text-muted">
            选择驱动文件或扫描本机 G HUB
          </div>
        )}
      </div>

      <div className="flex items-center justify-between text-xs tabular">
        <div className="flex items-center gap-1.5 text-muted">
          <button onClick={() => setPage((p) => Math.max(0, p - 1))} className="p-1 rounded bg-well border-hair">
            <ChevronLeft className="w-3.5 h-3.5" />
          </button>
          <span>{curPage + 1} / {totalPages}</span>
          <button onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))} className="p-1 rounded bg-well border-hair">
            <ChevronRight className="w-3.5 h-3.5" />
          </button>
        </div>

        <button
          onClick={handleConfirm}
          disabled={selectedIds.size === 0}
          className="px-4 py-1.5 rounded bg-[#22C55E] hover:bg-[#4ADE80] disabled:opacity-40 text-[#111214] font-bold"
        >
          导入 ({selectedIds.size})
        </button>
      </div>
    </div>
  );
}
