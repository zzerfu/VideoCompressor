import {
  AlertTriangle,
  CheckCircle2,
  RefreshCw,
  Terminal,
  X,
  XCircle,
} from "lucide-react";
import { formatBytes } from "../lib/tauri";
import type { HardwareCapability, SidecarStatus } from "../types/video";

interface SidecarDiagnosticsModalProps {
  open: boolean;
  sidecarStatus: SidecarStatus | null;
  hardware: HardwareCapability | null;
  loading: boolean;
  onRefresh: () => void;
  onClose: () => void;
}

export function SidecarDiagnosticsModal({
  open,
  sidecarStatus,
  hardware,
  loading,
  onRefresh,
  onClose,
}: SidecarDiagnosticsModalProps) {
  if (!open) {
    return null;
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm">
      <div className="max-h-[90vh] w-full max-w-3xl overflow-y-auto rounded-2xl border border-zinc-800 bg-zinc-900 p-6 shadow-2xl">
        <div className="flex items-start justify-between gap-4">
          <div>
            <h2 className="text-base font-semibold text-zinc-100">
              静态 FFmpeg Sidecar 与硬件编码诊断
            </h2>
            <p className="mt-1 text-xs text-zinc-400">
              {sidecarStatus?.message ?? "正在检查本地静态 FFmpeg 分发状态..."}
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onRefresh}
              disabled={loading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs font-medium text-zinc-200 transition hover:border-zinc-500 disabled:opacity-60"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              />
              刷新检测
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-zinc-800 bg-zinc-950 p-1.5 text-zinc-400 transition hover:text-zinc-100"
              aria-label="关闭诊断弹窗"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {sidecarStatus?.resolvedPath && (
          <div className="mt-4 flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs">
            <Terminal className="h-4 w-4 shrink-0 text-emerald-400" />
            <span className="text-zinc-400">当前加载路径：</span>
            <code className="truncate font-mono text-emerald-300">
              {sidecarStatus.resolvedPath}
            </code>
          </div>
        )}

        {hardware && (
          <div className="mt-4 rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5 text-xs">
            <div className="font-medium text-zinc-200">
              本机硬件编码探测结果
            </div>
            <p className="mt-1 text-zinc-400">{hardware.probeSummary}</p>
            <div className="mt-2 flex flex-wrap gap-1.5">
              {hardware.availableEncoders.map((enc) => (
                <span
                  key={enc}
                  className="rounded border border-zinc-800 bg-zinc-900 px-2 py-0.5 font-mono text-[11px] text-zinc-300"
                >
                  {enc}
                </span>
              ))}
            </div>
          </div>
        )}

        <div className="mt-4 overflow-hidden rounded-xl border border-zinc-800 bg-zinc-950">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-zinc-800 bg-zinc-900/90 text-zinc-400">
              <tr>
                <th className="px-4 py-2.5 font-medium">目标三元组</th>
                <th className="px-4 py-2.5 font-medium">预期路径</th>
                <th className="px-4 py-2.5 font-medium">大小</th>
                <th className="px-4 py-2.5 font-medium">状态</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-zinc-800/70">
              {(sidecarStatus?.targets ?? []).map((entry) => (
                <tr key={entry.targetTriple}>
                  <td className="px-4 py-2.5 font-mono text-zinc-200">
                    <span>{entry.targetTriple}</span>
                    {entry.isActiveTarget && (
                      <span className="ml-2 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-sans text-emerald-300">
                        当前宿主机
                      </span>
                    )}
                  </td>
                  <td className="px-4 py-2.5 font-mono text-zinc-400">
                    {entry.relativePath}
                  </td>
                  <td className="px-4 py-2.5 text-zinc-300">
                    {formatBytes(entry.sizeBytes)}
                  </td>
                  <td className="px-4 py-2.5">
                    {entry.present && entry.executable ? (
                      <span className="inline-flex items-center gap-1 text-emerald-400">
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        就绪
                      </span>
                    ) : entry.present && !entry.executable ? (
                      <span className="inline-flex items-center gap-1 text-amber-400">
                        <AlertTriangle className="h-3.5 w-3.5" />
                        缺少 +x
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1 text-zinc-500">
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

        <div className="mt-4 rounded-xl border border-zinc-800 bg-zinc-950/90 p-3.5 text-xs text-zinc-400">
          <p className="font-medium text-zinc-200">macOS 放置与权限校验命令</p>
          <pre className="mt-2 overflow-x-auto rounded-lg bg-zinc-900 p-2.5 font-mono text-[11px] text-zinc-300">
{`chmod +x src-tauri/binaries/ffmpeg-aarch64-apple-darwin src-tauri/binaries/ffmpeg-x86_64-apple-darwin
xattr -dr com.apple.quarantine src-tauri/binaries/ffmpeg-*
npm run check:sidecars`}
          </pre>
        </div>
      </div>
    </div>
  );
}
