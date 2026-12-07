import { Cpu, ShieldCheck, RefreshCw, Download } from "lucide-react";
import { ipc } from "../services/tauri";
import { useAppStore } from "../stores/useAppStore";

export function SettingsView() {
  const {
    systemStatus,
    updateInfo,
    updateProgress,
    checkingUpdate,
    updating,
    checkUpdate,
    installUpdate,
    setToast,
  } = useAppStore();

  return (
    <div className="h-full grid grid-cols-12 gap-2.5 overflow-hidden">
      <section className="col-span-6 bg-surface border-hair rounded-md p-3 flex flex-col justify-between overflow-hidden">
        <div className="flex items-center justify-between">
          <span className="text-xs font-semibold flex items-center gap-1.5">
            <Cpu className="w-4 h-4 text-[#F97316]" /> 引擎状态
          </span>
          <span className="text-[11px] text-muted tabular">WDK 10.0.26100</span>
        </div>

        <div className="flex-1 min-h-0 flex flex-col gap-2 my-2.5">
          {(systemStatus?.backends ?? []).map((b) => {
            const ok = b.health.status === "Ready";
            return (
              <div
                key={b.mode}
                className="flex-1 bg-well border-hair rounded px-3 py-2 flex items-center justify-between gap-2"
              >
                <div className="flex items-center gap-2.5 min-w-0">
                  <span className={`w-2 h-2 rounded-full shrink-0 ${ok ? "bg-[#22C55E]" : "bg-[#F97316]"}`} />
                  <span className="text-xs font-semibold">{b.label}</span>
                </div>
                <div className="flex items-center gap-1.5 text-[11px] shrink-0">
                  {b.is_hardware_level && (
                    <span className="px-1.5 py-0.5 rounded bg-surface border-hair text-[#F97316]">HID</span>
                  )}
                  {b.supports_background && (
                    <span className="px-1.5 py-0.5 rounded bg-surface border-hair text-[#22C55E]">后台</span>
                  )}
                  <span className="px-2 py-0.5 rounded bg-surface border-hair text-muted tabular">
                    {b.health.status}
                  </span>
                </div>
              </div>
            );
          })}
        </div>

        <div className="text-[11px] font-mono text-muted truncate">
          drivers/vhf-umdf2/PhantomVhf.vcxproj
        </div>
      </section>

      <section className="col-span-6 flex flex-col gap-2.5 overflow-hidden">
        <div className="flex-1 bg-surface border-hair rounded-md p-3 flex flex-col justify-between">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold flex items-center gap-1.5">
              <RefreshCw className="w-4 h-4 text-[#F97316]" /> GitHub 热更新
            </span>
            <span className="text-[11px] font-mono text-muted">{systemStatus?.github_repo}</span>
          </div>

          <div className="grid grid-cols-2 gap-2 tabular text-xs">
            <div className="bg-well border-hair rounded p-2.5">
              <div className="text-[10px] text-muted">当前版本</div>
              <div className="text-sm font-bold mt-0.5">v{systemStatus?.app_version ?? "0.1.0"}</div>
            </div>
            <div className="bg-well border-hair rounded p-2.5">
              <div className="text-[10px] text-muted">远端最新</div>
              <div className={`text-sm font-bold mt-0.5 ${updateInfo?.has_update ? "text-[#F97316]" : "text-[#22C55E]"}`}>
                {updateInfo ? `v${updateInfo.latest_version}` : "待检测"}
              </div>
            </div>
          </div>

          {updating && updateProgress && (
            <div className="space-y-1 tabular">
              <div className="h-1.5 w-full rounded-full bg-well overflow-hidden">
                <div className="h-full bg-[#F97316]" style={{ width: `${updateProgress.percent}%` }} />
              </div>
              <div className="text-[11px] text-muted text-right">{updateProgress.percent}%</div>
            </div>
          )}

          <div className="flex items-center gap-2 text-xs">
            <button
              onClick={checkUpdate}
              disabled={checkingUpdate || updating}
              className="flex-1 py-2 rounded bg-well border-hair hover:border-[#3A3F4B] font-semibold disabled:opacity-40"
            >
              {checkingUpdate ? "检查中..." : "检查更新"}
            </button>
            <button
              onClick={installUpdate}
              disabled={!updateInfo?.has_update || updating}
              className="flex-1 py-2 rounded bg-[#F97316] hover:bg-[#FB923C] disabled:opacity-40 text-[#111214] font-bold flex items-center justify-center gap-1.5"
            >
              <Download className="w-3.5 h-3.5" /> 立即更新
            </button>
          </div>
        </div>

        <div className="bg-surface border-hair rounded-md p-3 flex items-center justify-between text-xs">
          <div className="flex items-center gap-2.5">
            <ShieldCheck className="w-4 h-4 text-[#22C55E]" />
            <span className="font-semibold">
              {systemStatus?.is_admin ? "管理员模式" : "标准用户权限"}
            </span>
            <span className="px-2 py-0.5 rounded bg-well border-hair text-[11px] tabular text-muted">
              {systemStatus?.failsafe_hotkey ?? "Ctrl+Alt+F12"}
            </span>
          </div>
          {!systemStatus?.is_admin && (
            <button
              onClick={() => ipc.relaunchAsAdmin().catch((e) => setToast(String(e)))}
              className="px-3 py-1.5 rounded bg-[#F97316] text-[#111214] font-bold"
            >
              提权重启
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
