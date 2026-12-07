import { useEffect } from "react";
import { subscribeAppEvents } from "./services/tauri";
import { useAppStore } from "./stores/useAppStore";
import { TitleBar } from "./components/TitleBar";
import { RunnerView } from "./components/RunnerView";
import { TargeterView } from "./components/TargeterView";
import { StudioView } from "./components/StudioView";
import { ImporterView } from "./components/ImporterView";
import { SettingsView } from "./components/SettingsView";

export default function App() {
  const {
    activeTab,
    toast,
    setToast,
    bootstrap,
    refreshRuntime,
    updateProgressMap,
    setUpdateInfo,
    setUpdateProgress,
  } = useAppStore();

  useEffect(() => {
    void bootstrap();
    let unsub: (() => void) | undefined;
    void subscribeAppEvents({
      onStatus: (ev) => {
        setToast(`${ev.macro_name} · ${ev.message}`);
        void refreshRuntime();
      },
      onProgress: (ev) => updateProgressMap(ev),
      onFailsafe: (msg) => {
        setToast(msg);
        void refreshRuntime();
      },
      onUpdateAvailable: (info) => {
        setUpdateInfo(info);
        setToast(`发现新版本 v${info.latest_version}`);
      },
      onUpdateProgress: (ev) => setUpdateProgress(ev),
    }).then((fn) => {
      unsub = fn;
    });
    return () => {
      unsub?.();
    };
  }, []);

  return (
    <div className="h-screen w-screen flex flex-col bg-base text-[#F3F4F6] overflow-hidden relative">
      <TitleBar />

      <main className="flex-1 min-h-0 p-2.5 overflow-hidden">
        {activeTab === "runner" && <RunnerView />}
        {activeTab === "targeter" && <TargeterView />}
        {activeTab === "studio" && <StudioView />}
        {activeTab === "importer" && <ImporterView />}
        {activeTab === "settings" && <SettingsView />}
      </main>

      {toast && (
        <div
          onClick={() => setToast(null)}
          className="cursor-pointer absolute bottom-3 right-3 bg-surface border border-[#F97316]/50 rounded px-3 py-1.5 text-xs text-[#F3F4F6] shadow-lg max-w-sm truncate tabular"
        >
          {toast}
        </div>
      )}
    </div>
  );
}
