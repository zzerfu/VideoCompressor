import { FileVideo, FolderPlus, UploadCloud } from "lucide-react";

interface DropZoneProps {
  hasTasks: boolean;
  isDraggingOver: boolean;
  onPickFiles: () => void;
}

export function DropZone({
  hasTasks,
  isDraggingOver,
  onPickFiles,
}: DropZoneProps) {
  if (hasTasks) {
    return (
      <section
        aria-label="视频文件拖放区"
        className={`flex w-full items-center justify-between gap-4 rounded-2xl border-2 border-dashed px-5 py-4 text-left transition ${
          isDraggingOver
            ? "border-emerald-500 bg-emerald-500/15 shadow-lg shadow-emerald-500/10 dark:border-emerald-400"
            : "border-zinc-300 bg-white dark:border-zinc-800 dark:bg-zinc-900/60"
        }`}
      >
        <div className="flex items-center gap-3.5">
          <div
            className={`flex h-10 w-10 items-center justify-center rounded-xl transition ${
              isDraggingOver
                ? "bg-emerald-500/20 text-emerald-700 dark:bg-emerald-500/25 dark:text-emerald-300"
                : "bg-zinc-100 text-zinc-600 dark:bg-zinc-800 dark:text-zinc-300"
            }`}
          >
            <FolderPlus className="h-5 w-5" />
          </div>
          <div>
            <p className="text-sm font-medium text-zinc-900 dark:text-zinc-100">
              {isDraggingOver
                ? "松开鼠标即可添加到压缩队列"
                : "继续拖拽视频文件到此处，或点击右侧按钮添加"}
            </p>
            <p className="mt-0.5 text-xs text-zinc-500 dark:text-zinc-400">
              支持多选批量导入（MP4 / MOV / MKV / AVI /
              WEBM），兼容中文、空格与表情符号路径
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={onPickFiles}
          className="shrink-0 rounded-lg border border-zinc-300 bg-zinc-50 px-3 py-1.5 text-xs font-medium text-zinc-800 transition hover:border-zinc-400 hover:bg-zinc-100 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:border-zinc-500 dark:hover:bg-zinc-900"
        >
          选择视频
        </button>
      </section>
    );
  }

  return (
    <section
      aria-label="视频文件拖放区"
      className={`flex min-h-[340px] w-full flex-col items-center justify-center rounded-2xl border-2 border-dashed p-10 text-center transition ${
        isDraggingOver
          ? "scale-[1.005] border-emerald-500 bg-emerald-500/15 shadow-xl shadow-emerald-500/10 dark:border-emerald-400"
          : "border-zinc-300 bg-white dark:border-zinc-800 dark:bg-zinc-900/40"
      }`}
    >
      <div
        className={`flex h-16 w-16 items-center justify-center rounded-2xl border transition ${
          isDraggingOver
            ? "border-emerald-500/50 bg-emerald-500/20 text-emerald-700 dark:border-emerald-400/50 dark:text-emerald-300"
            : "border-zinc-200 bg-zinc-50 text-emerald-600 dark:border-zinc-700 dark:bg-zinc-900 dark:text-emerald-400"
        }`}
      >
        {isDraggingOver ? (
          <UploadCloud className="h-8 w-8 animate-bounce" />
        ) : (
          <FileVideo className="h-8 w-8" />
        )}
      </div>

      <h3 className="mt-5 text-base font-semibold text-zinc-900 dark:text-zinc-100">
        {isDraggingOver
          ? "松手立即解析视频元信息"
          : "拖拽一个或多个视频文件到这里"}
      </h3>
      <p className="mt-2 max-w-md text-xs leading-relaxed text-zinc-500 dark:text-zinc-400">
        将视频拖入此区域，或点击下方按钮选择本地文件。所有解析、转码与对比均在本地完成，不连接外部网络，不上传任何媒体数据。
      </p>

      <button
        type="button"
        onClick={onPickFiles}
        className="mt-5 inline-flex items-center gap-2 rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white shadow-sm transition hover:bg-emerald-500 dark:bg-emerald-500 dark:text-zinc-950 dark:hover:bg-emerald-400"
      >
        <FolderPlus className="h-4 w-4" />
        浏览并添加本地视频
      </button>

      <div className="mt-5 flex flex-wrap justify-center gap-1.5 text-[11px] text-zinc-500">
        {["MP4", "MOV", "MKV", "AVI", "WEBM", "M4V", "TS"].map((ext) => (
          <span
            key={ext}
            className="rounded border border-zinc-200 bg-zinc-50 px-2 py-0.5 font-mono dark:border-zinc-800 dark:bg-zinc-950"
          >
            {ext}
          </span>
        ))}
      </div>
    </section>
  );
}
