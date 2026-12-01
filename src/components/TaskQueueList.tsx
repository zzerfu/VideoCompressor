import {
  AlertTriangle,
  CheckCircle2,
  Columns2,
  FolderSearch,
  Loader2,
  Pause,
  Play,
  RotateCcw,
  Square,
  Trash2,
  XCircle,
} from "lucide-react";
import {
  formatBitrate,
  formatBytes,
  formatDuration,
  formatEncoderLabel,
  formatFps,
  revealInFolder,
} from "../lib/tauri";
import type { CompressionTask, TaskStatus } from "../types/video";

interface TaskQueueListProps {
  tasks: CompressionTask[];
  sidecarReady: boolean;
  onStartTask: (taskId: string) => void;
  onPauseTask: (taskId: string) => void;
  onResumeTask: (taskId: string) => void;
  onCancelTask: (taskId: string) => void;
  onRemoveTask: (taskId: string) => void;
  onCompareTask: (taskId: string) => void;
}

function getBasename(filePath: string): string {
  const parts = filePath.split(/[/\\]/);
  return parts[parts.length - 1] || filePath;
}

function renderStatusBadge(status: TaskStatus) {
  switch (status) {
    case "probing":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-zinc-800 px-2 py-0.5 text-[11px] text-zinc-300">
          <Loader2 className="h-3 w-3 animate-spin" />
          解析中
        </span>
      );
    case "queued":
      return (
        <span className="inline-flex items-center rounded-full bg-zinc-800 px-2 py-0.5 text-[11px] text-zinc-300">
          等待队列
        </span>
      );
    case "running":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-medium text-emerald-300">
          <Loader2 className="h-3 w-3 animate-spin" />
          压缩中
        </span>
      );
    case "paused":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2 py-0.5 text-[11px] font-medium text-amber-300">
          <Pause className="h-3 w-3" />
          已暂停
        </span>
      );
    case "completed":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/20 px-2 py-0.5 text-[11px] font-medium text-emerald-300">
          <CheckCircle2 className="h-3 w-3" />
          已完成
        </span>
      );
    case "cancelled":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-zinc-800 px-2 py-0.5 text-[11px] text-zinc-400">
          已取消
        </span>
      );
    case "failed":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-rose-500/15 px-2 py-0.5 text-[11px] font-medium text-rose-300">
          <XCircle className="h-3 w-3" />
          失败
        </span>
      );
  }
}

export function TaskQueueList({
  tasks,
  sidecarReady,
  onStartTask,
  onPauseTask,
  onResumeTask,
  onCancelTask,
  onRemoveTask,
  onCompareTask,
}: TaskQueueListProps) {
  if (tasks.length === 0) {
    return null;
  }

  return (
    <div className="flex flex-col gap-3">
      {tasks.map((task) => {
        const displayName = task.metadata?.fileName ?? getBasename(task.inputPath);
        const result = task.result;
        const savedPercent = result
          ? (1 - result.compressionRatio) * 100
          : null;

        return (
          <div
            key={task.id}
            className="rounded-2xl border border-zinc-800 bg-zinc-900/65 p-4 transition hover:border-zinc-700/80"
          >
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <h3
                    className="truncate text-sm font-semibold text-zinc-100"
                    title={task.inputPath}
                  >
                    {displayName}
                  </h3>
                  {renderStatusBadge(task.status)}
                  {task.encoderUsed && (
                    <span className="rounded-md border border-zinc-700/80 bg-zinc-950 px-2 py-0.5 font-mono text-[11px] text-sky-300">
                      {formatEncoderLabel(task.encoderUsed)}
                    </span>
                  )}
                </div>

                {task.metadata ? (
                  <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-zinc-400">
                    <span className="font-mono text-zinc-300">
                      {task.metadata.width}×{task.metadata.height}
                    </span>
                    <span>{formatFps(task.metadata.fps)}</span>
                    <span className="uppercase">{task.metadata.videoCodec}</span>
                    <span>{formatDuration(task.metadata.durationSeconds)}</span>
                    <span>{formatBitrate(task.metadata.bitrateKbps)}</span>
                    <span className="font-medium text-zinc-300">
                      {formatBytes(task.metadata.fileSizeBytes)}
                    </span>
                  </div>
                ) : (
                  <p className="mt-1 truncate font-mono text-[11px] text-zinc-500">
                    {task.inputPath}
                  </p>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-1.5">
                {task.status === "queued" && (
                  <button
                    type="button"
                    disabled={!sidecarReady || !task.metadata}
                    onClick={() => onStartTask(task.id)}
                    className="inline-flex items-center gap-1 rounded-lg bg-emerald-500 px-2.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:bg-zinc-800 disabled:text-zinc-500"
                  >
                    <Play className="h-3 w-3 fill-current" />
                    开始
                  </button>
                )}

                {task.status === "running" && (
                  <>
                    <button
                      type="button"
                      onClick={() => onPauseTask(task.id)}
                      className="inline-flex items-center gap-1 rounded-lg border border-amber-500/40 bg-amber-500/10 px-2.5 py-1.5 text-xs font-medium text-amber-300 transition hover:bg-amber-500/20"
                    >
                      <Pause className="h-3 w-3" />
                      暂停
                    </button>
                    <button
                      type="button"
                      onClick={() => onCancelTask(task.id)}
                      className="inline-flex items-center gap-1 rounded-lg border border-rose-500/40 bg-rose-500/10 px-2.5 py-1.5 text-xs font-medium text-rose-300 transition hover:bg-rose-500/20"
                    >
                      <Square className="h-3 w-3 fill-current" />
                      取消
                    </button>
                  </>
                )}

                {task.status === "paused" && (
                  <>
                    <button
                      type="button"
                      onClick={() => onResumeTask(task.id)}
                      className="inline-flex items-center gap-1 rounded-lg bg-emerald-500 px-2.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400"
                    >
                      <Play className="h-3 w-3 fill-current" />
                      继续
                    </button>
                    <button
                      type="button"
                      onClick={() => onCancelTask(task.id)}
                      className="inline-flex items-center gap-1 rounded-lg border border-rose-500/40 bg-rose-500/10 px-2.5 py-1.5 text-xs font-medium text-rose-300 transition hover:bg-rose-500/20"
                    >
                      <Square className="h-3 w-3 fill-current" />
                      取消
                    </button>
                  </>
                )}

                {task.status === "completed" && result && (
                  <>
                    <button
                      type="button"
                      onClick={() => onCompareTask(task.id)}
                      className="inline-flex items-center gap-1 rounded-lg bg-sky-500 px-2.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-sky-400"
                    >
                      <Columns2 className="h-3.5 w-3.5" />
                      画质对比
                    </button>
                    <button
                      type="button"
                      onClick={() => void revealInFolder(result.outputPath)}
                      className="inline-flex items-center gap-1 rounded-lg border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs font-medium text-zinc-200 transition hover:border-zinc-500"
                    >
                      <FolderSearch className="h-3.5 w-3.5" />
                      定位文件
                    </button>
                  </>
                )}

                {(task.status === "completed" ||
                  task.status === "failed" ||
                  task.status === "cancelled") && (
                  <button
                    type="button"
                    disabled={!sidecarReady}
                    onClick={() => onStartTask(task.id)}
                    className="inline-flex items-center gap-1 rounded-lg border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs font-medium text-zinc-300 transition hover:border-zinc-500 disabled:opacity-50"
                  >
                    <RotateCcw className="h-3 w-3" />
                    {task.status === "completed" ? "重压" : "重试"}
                  </button>
                )}

                <button
                  type="button"
                  onClick={() => onRemoveTask(task.id)}
                  className="rounded-lg border border-zinc-800 bg-zinc-950 p-1.5 text-zinc-400 transition hover:border-rose-500/40 hover:text-rose-300"
                  title="从队列移除"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            {(task.status === "running" || task.status === "paused") && (
              <div className="mt-3.5">
                <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2 text-xs">
                  <span className="font-mono font-semibold text-emerald-300">
                    {task.progress.toFixed(1)}%
                  </span>
                  <div className="flex items-center gap-3 font-mono text-[11px] text-zinc-400">
                    {task.speed && <span>速度 {task.speed}</span>}
                    {task.fps !== null && <span>{task.fps.toFixed(1)} fps</span>}
                    {task.bitrate && <span>{task.bitrate}</span>}
                  </div>
                </div>
                <div className="h-2 w-full overflow-hidden rounded-full bg-zinc-800">
                  <div
                    className={`h-full rounded-full transition-all duration-150 ${
                      task.status === "paused"
                        ? "bg-amber-400"
                        : "bg-gradient-to-r from-emerald-500 to-sky-400"
                    }`}
                    style={{ width: `${Math.min(100, task.progress)}%` }}
                  />
                </div>
              </div>
            )}

            {(task.fallbackNotice || task.usedFallback) && (
              <div className="mt-2.5 flex items-center gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 px-3 py-1.5 text-[11px] text-amber-200">
                <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-amber-400" />
                <span>
                  {task.fallbackNotice ??
                    "硬件编码不可用，已自动无缝回退至 CPU 软件编码完成任务"}
                </span>
              </div>
            )}

            {task.status === "completed" && result && savedPercent !== null && (
              <div className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-emerald-500/25 bg-emerald-500/5 px-3.5 py-2 text-xs">
                <div className="flex flex-wrap items-center gap-2 text-zinc-200">
                  <span className="text-zinc-400">体积变化：</span>
                  <span className="font-mono">
                    {formatBytes(result.inputSizeBytes)}
                  </span>
                  <span className="text-zinc-500">→</span>
                  <span className="font-mono font-semibold text-emerald-300">
                    {formatBytes(result.outputSizeBytes)}
                  </span>
                  <span
                    className={`rounded-full px-2 py-0.5 font-mono text-[11px] font-semibold ${
                      savedPercent >= 0
                        ? "bg-emerald-500/20 text-emerald-300"
                        : "bg-amber-500/20 text-amber-300"
                    }`}
                  >
                    {savedPercent >= 0
                      ? `节省 ${savedPercent.toFixed(1)}%`
                      : `增大 ${Math.abs(savedPercent).toFixed(1)}%`}
                  </span>
                </div>

                <span className="font-mono text-[11px] text-zinc-400">
                  耗时 {(result.elapsedMs / 1000).toFixed(1)}s
                </span>
              </div>
            )}

            {task.status === "failed" && task.error && (
              <div className="mt-2.5 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
                {task.error}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
