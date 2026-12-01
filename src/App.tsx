import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, X } from "lucide-react";
import { DropZone } from "./components/DropZone";
import { HeaderBar } from "./components/HeaderBar";
import { PresetSidebar } from "./components/PresetSidebar";
import { SidecarDiagnosticsModal } from "./components/SidecarDiagnosticsModal";
import { SplitCompareModal } from "./components/SplitCompareModal";
import { TaskQueueList } from "./components/TaskQueueList";
import { useQueueRunner } from "./hooks/useQueueRunner";
import {
  detectHardwareEncoders,
  formatTauriError,
  getSidecarStatus,
  isTauriRuntime,
  pickVideoFiles,
} from "./lib/tauri";
import { useTaskStore } from "./store/useTaskStore";

function App() {
  const tasks = useTaskStore((state) => state.tasks);
  const sidecarStatus = useTaskStore((state) => state.sidecarStatus);
  const setSidecarStatus = useTaskStore((state) => state.setSidecarStatus);
  const hardware = useTaskStore((state) => state.hardware);
  const setHardware = useTaskStore((state) => state.setHardware);
  const queueRunning = useTaskStore((state) => state.queueRunning);
  const clearCompleted = useTaskStore((state) => state.clearCompleted);
  const selectedCompareTaskId = useTaskStore(
    (state) => state.selectedCompareTaskId,
  );
  const setSelectedCompareTaskId = useTaskStore(
    (state) => state.setSelectedCompareTaskId,
  );

  const [checkingSidecar, setCheckingSidecar] = useState(false);
  const [probingHardware, setProbingHardware] = useState(false);
  const [diagnosticsOpen, setDiagnosticsOpen] = useState(false);
  const [envError, setEnvError] = useState<string | null>(null);

  const {
    isDraggingOver,
    notice,
    clearNotice,
    enqueuePaths,
    startAllQueued,
    startSingleTask,
    pauseTask,
    resumeTask,
    cancelTask,
    cancelAllActive,
    removeTaskSafe,
  } = useQueueRunner();

  const inTauri = isTauriRuntime();

  const refreshEnvironment = useCallback(
    async (forceHw = false) => {
      if (!inTauri) {
        return;
      }

      setCheckingSidecar(true);
      setEnvError(null);
      try {
        const status = await getSidecarStatus();
        setSidecarStatus(status);
        if (status.ready) {
          setProbingHardware(true);
          try {
            const cap = await detectHardwareEncoders(forceHw);
            setHardware(cap);
          } finally {
            setProbingHardware(false);
          }
        }
      } catch (err) {
        setEnvError(formatTauriError(err));
      } finally {
        setCheckingSidecar(false);
      }
    },
    [inTauri, setHardware, setSidecarStatus],
  );

  useEffect(() => {
    void refreshEnvironment(false);
  }, [refreshEnvironment]);

  const handlePickFiles = async () => {
    const picked = await pickVideoFiles();
    if (picked.length > 0) {
      await enqueuePaths(picked);
    }
  };

  const queuedCount = tasks.filter(
    (t) => t.status === "queued" && t.metadata !== null,
  ).length;
  const activeCount = tasks.filter(
    (t) => t.status === "running" || t.status === "paused",
  ).length;
  const completedCount = tasks.filter(
    (t) => t.status === "completed" || t.status === "cancelled",
  ).length;

  const compareTask =
    tasks.find(
      (t) => t.id === selectedCompareTaskId && t.status === "completed",
    ) ?? null;

  return (
    <div className="min-h-screen bg-zinc-950 text-zinc-100">
      <HeaderBar
        sidecarStatus={sidecarStatus}
        hardware={hardware}
        probingHardware={probingHardware}
        onRefreshHardware={() => void refreshEnvironment(true)}
        onOpenDiagnostics={() => setDiagnosticsOpen(true)}
      />

      <main className="mx-auto flex max-w-7xl flex-col gap-4 px-6 py-6">
        {!inTauri && (
          <div className="flex items-start gap-3 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-xs text-amber-200">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-amber-400" />
            <div>
              当前处于浏览器预览模式；请在终端运行{" "}
              <code className="rounded bg-amber-950/70 px-1.5 py-0.5 font-mono">
                npm run tauri dev
              </code>{" "}
              启动桌面容器以启用本地 FFmpeg 转码与原生文件拖拽。
            </div>
          </div>
        )}

        {inTauri && sidecarStatus && !sidecarStatus.ready && (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/35 bg-amber-500/10 px-4 py-3 text-xs text-amber-200">
            <div className="flex items-start gap-2.5">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-amber-400" />
              <span>{sidecarStatus.message}</span>
            </div>
            <button
              type="button"
              onClick={() => setDiagnosticsOpen(true)}
              className="rounded-lg border border-amber-400/40 bg-amber-950/50 px-3 py-1 font-medium text-amber-200 hover:bg-amber-900/50"
            >
              查看二进制放置指引
            </button>
          </div>
        )}

        {(envError || notice) && (
          <div className="flex items-center justify-between gap-3 rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-200">
            <span>{envError ?? notice}</span>
            <button
              type="button"
              onClick={() => {
                setEnvError(null);
                clearNotice();
              }}
              className="rounded p-1 hover:bg-rose-500/20"
              aria-label="关闭提示"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
          <div className="flex flex-col gap-4 lg:col-span-8">
            <DropZone
              hasTasks={tasks.length > 0}
              isDraggingOver={isDraggingOver}
              onPickFiles={() => void handlePickFiles()}
            />

            <TaskQueueList
              tasks={tasks}
              sidecarReady={Boolean(sidecarStatus?.ready)}
              onStartTask={(id) => void startSingleTask(id)}
              onPauseTask={(id) => void pauseTask(id)}
              onResumeTask={(id) => void resumeTask(id)}
              onCancelTask={(id) => void cancelTask(id)}
              onRemoveTask={(id) => void removeTaskSafe(id)}
              onCompareTask={(id) => setSelectedCompareTaskId(id)}
            />
          </div>

          <div className="lg:col-span-4">
            <PresetSidebar
              queuedCount={queuedCount}
              activeCount={activeCount}
              completedCount={completedCount}
              sidecarReady={Boolean(sidecarStatus?.ready)}
              queueRunning={queueRunning}
              onStartAll={() => void startAllQueued()}
              onCancelAll={() => void cancelAllActive()}
              onClearCompleted={clearCompleted}
            />
          </div>
        </div>
      </main>

      <SplitCompareModal
        task={compareTask}
        onClose={() => setSelectedCompareTaskId(null)}
      />

      <SidecarDiagnosticsModal
        open={diagnosticsOpen}
        sidecarStatus={sidecarStatus}
        hardware={hardware}
        loading={checkingSidecar || probingHardware}
        onRefresh={() => void refreshEnvironment(true)}
        onClose={() => setDiagnosticsOpen(false)}
      />
    </div>
  );
}

export default App;
