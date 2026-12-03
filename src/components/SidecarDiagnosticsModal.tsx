import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  FileText,
  FolderOpen,
  RefreshCw,
  Terminal,
  X,
  XCircle,
} from "lucide-react";
import {
  formatBytes,
  formatEncoderLabel,
  formatTauriError,
  getLogFilePath,
  isTauriRuntime,
  openLogFolder,
} from "../lib/tauri";
import { useAccessibleModal } from "../hooks/useAccessibleModal";
import type { HardwareCapability, SidecarStatus } from "../types/video";

interface SidecarDiagnosticsModalProps {
  open: boolean;
  sidecarStatus: SidecarStatus | null;
  hardware: HardwareCapability | null;
  loading: boolean;
  onRefresh: () => void;
  onClose: () => void;
}

function getPlatformSidecarGuidance(platform?: string): {
  title: string;
  commands: string;
} {
  const detected =
    platform ??
    (typeof navigator !== "undefined" && /win/i.test(navigator.userAgent)
      ? "windows"
      : /linux/i.test(navigator.userAgent)
        ? "linux"
        : "macos");

  if (detected === "windows") {
    return {
      title: "Windows 引擎放置与校验命令（PowerShell）",
      commands: String.raw`New-Item -ItemType Directory -Force -Path src-tauri\binaries
# 将静态 ffmpeg.exe 放置为：
# src-tauri\binaries\ffmpeg-x86_64-pc-windows-msvc.exe
npm run check:sidecars:strict`,
    };
  }

  if (detected === "macos") {
    return {
      title: "macOS 引擎放置与权限校验命令",
      commands: `chmod +x src-tauri/binaries/ffmpeg-aarch64-apple-darwin src-tauri/binaries/ffmpeg-x86_64-apple-darwin
xattr -dr com.apple.quarantine src-tauri/binaries/ffmpeg-*
npm run check:sidecars:strict`,
    };
  }

  return {
    title: "Linux / Unix 引擎放置与权限校验命令",
    commands: `chmod +x src-tauri/binaries/ffmpeg-*
npm run check:sidecars:strict`,
  };
}

export function SidecarDiagnosticsModal({
  open,
  sidecarStatus,
  hardware,
  loading,
  onRefresh,
  onClose,
}: SidecarDiagnosticsModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const [logPath, setLogPath] = useState<string | null>(null);
  const [logError, setLogError] = useState<string | null>(null);

  useAccessibleModal(open, dialogRef, onClose);

  useEffect(() => {
    if (!open || !isTauriRuntime()) {
      return;
    }
    void getLogFilePath()
      .then((path) => setLogPath(path))
      .catch(() => setLogPath(null));
  }, [open]);

  if (!open) {
    return null;
  }

  const guidance = getPlatformSidecarGuidance(sidecarStatus?.platform);

  const handleOpenLogFolder = async () => {
    setLogError(null);
    try {
      await openLogFolder();
    } catch (err) {
      setLogError(formatTauriError(err));
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-sm dark:bg-black/75"
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="sidecar-diagnostics-title"
        tabIndex={-1}
        className="max-h-[90vh] w-full max-w-3xl overflow-y-auto rounded-2xl border border-zinc-200 bg-white p-6 shadow-2xl outline-none dark:border-zinc-800 dark:bg-zinc-900"
      >
        <div className="flex items-start justify-between gap-4">
          <div>
            <h2
              id="sidecar-diagnostics-title"
              className="text-base font-semibold text-zinc-900 dark:text-zinc-100"
            >
              本地转码引擎、硬件加速与日志诊断
            </h2>
            <p className="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
              {sidecarStatus?.message ?? "正在检查本地内置转码引擎状态..."}
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onRefresh}
              disabled={loading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-300 bg-zinc-50 px-3 py-1.5 text-xs font-medium text-zinc-700 transition hover:border-zinc-400 disabled:opacity-60 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:border-zinc-500"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              />
              刷新检测
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-zinc-200 bg-zinc-50 p-1.5 text-zinc-500 transition hover:text-zinc-900 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100"
              aria-label="关闭诊断弹窗"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {sidecarStatus?.resolvedPath && (
          <div className="mt-4 flex items-center gap-2 rounded-lg border border-zinc-200 bg-zinc-50 px-3 py-2 text-xs dark:border-zinc-800 dark:bg-zinc-950">
            <Terminal className="h-4 w-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
            <span className="shrink-0 text-zinc-500 dark:text-zinc-400">
              当前加载路径：
            </span>
            <code className="truncate font-mono text-emerald-700 dark:text-emerald-300">
              {sidecarStatus.resolvedPath}
            </code>
          </div>
        )}

        {logPath && (
          <div className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-zinc-200 bg-zinc-50 px-3 py-2 text-xs dark:border-zinc-800 dark:bg-zinc-950">
            <div className="flex min-w-0 flex-1 items-center gap-2">
              <FileText className="h-4 w-4 shrink-0 text-sky-600 dark:text-sky-400" />
              <span className="shrink-0 text-zinc-500 dark:text-zinc-400">
                应用日志：
              </span>
              <code className="truncate font-mono text-zinc-700 dark:text-zinc-300">
                {logPath}
              </code>
            </div>
            <button
              type="button"
              onClick={() => void handleOpenLogFolder()}
              className="inline-flex shrink-0 items-center gap-1 rounded-md border border-zinc-300 bg-white px-2.5 py-1 text-[11px] font-medium text-zinc-700 transition hover:border-zinc-400 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:border-zinc-500"
            >
              <FolderOpen className="h-3 w-3" />
              打开日志位置
            </button>
          </div>
        )}

        {logError && (
          <p className="mt-2 text-xs text-rose-600 dark:text-rose-300">
            {logError}
          </p>
        )}

        {hardware && (
          <div className="mt-4 rounded-xl border border-zinc-200 bg-zinc-50 p-3.5 text-xs dark:border-zinc-800 dark:bg-zinc-950/70">
            <div className="font-medium text-zinc-800 dark:text-zinc-200">
              本机硬件编码探测结果
            </div>
            <p className="mt-1 text-zinc-500 dark:text-zinc-400">
              {hardware.probeSummary}
            </p>
            <div className="mt-2 flex flex-wrap gap-1.5">
              {hardware.availableEncoders.map((enc) => (
                <span
                  key={enc}
                  className="rounded border border-zinc-200 bg-white px-2 py-0.5 font-mono text-[11px] text-zinc-700 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300"
                  title={enc}
                >
                  {formatEncoderLabel(enc)}
                </span>
              ))}
              {hardware.disabledEncoders.map((enc) => (
                <span
                  key={`disabled-${enc}`}
                  className="rounded border border-amber-500/35 bg-amber-500/10 px-2 py-0.5 font-mono text-[11px] text-amber-700 line-through dark:text-amber-300"
                  title="本会话运行时失败并已自动降级"
                >
                  {formatEncoderLabel(enc)}
                </span>
              ))}
            </div>
          </div>
        )}

        <div className="mt-4 overflow-hidden rounded-xl border border-zinc-200 bg-zinc-50 dark:border-zinc-800 dark:bg-zinc-950">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-zinc-200 bg-zinc-100 text-zinc-600 dark:border-zinc-800 dark:bg-zinc-900/90 dark:text-zinc-400">
              <tr>
                <th className="px-4 py-2.5 font-medium">目标平台架构</th>
                <th className="px-4 py-2.5 font-medium">预期文件路径</th>
                <th className="px-4 py-2.5 font-medium">文件大小</th>
                <th className="px-4 py-2.5 font-medium">状态</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-zinc-200 dark:divide-zinc-800/70">
              {(sidecarStatus?.targets ?? []).map((entry) => (
                <tr key={entry.targetTriple}>
                  <td className="px-4 py-2.5 font-mono text-zinc-800 dark:text-zinc-200">
                    <span>{entry.targetTriple}</span>
                    {entry.isActiveTarget && (
                      <span className="ml-2 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-sans text-emerald-700 dark:text-emerald-300">
                        当前宿主机
                      </span>
                    )}
                  </td>
                  <td className="px-4 py-2.5 font-mono text-zinc-500 dark:text-zinc-400">
                    {entry.relativePath}
                  </td>
                  <td className="px-4 py-2.5 text-zinc-700 dark:text-zinc-300">
                    {formatBytes(entry.sizeBytes)}
                  </td>
                  <td className="px-4 py-2.5">
                    {entry.present && entry.executable ? (
                      <span className="inline-flex items-center gap-1 text-emerald-600 dark:text-emerald-400">
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        就绪
                      </span>
                    ) : entry.present && !entry.executable ? (
                      <span className="inline-flex items-center gap-1 text-amber-600 dark:text-amber-400">
                        <AlertTriangle className="h-3.5 w-3.5" />
                        缺少执行权限
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1 text-zinc-400 dark:text-zinc-500">
                        <XCircle className="h-3.5 w-3.5" />
                        待放置
                      </span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="mt-4 rounded-xl border border-zinc-200 bg-zinc-50 p-3.5 text-xs text-zinc-600 dark:border-zinc-800 dark:bg-zinc-950/90 dark:text-zinc-400">
          <p className="font-medium text-zinc-800 dark:text-zinc-200">
            {guidance.title}
          </p>
          <pre className="mt-2 overflow-x-auto rounded-lg border border-zinc-200 bg-white p-2.5 font-mono text-[11px] text-zinc-800 dark:border-transparent dark:bg-zinc-900 dark:text-zinc-300">
            {guidance.commands}
          </pre>
        </div>
      </div>
    </div>
  );
}
