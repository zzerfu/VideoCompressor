import {
  CheckCircle2,
  Cpu,
  Film,
  HardDrive,
  RefreshCw,
  ShieldCheck,
  Zap,
} from "lucide-react";
import { formatEncoderLabel } from "../lib/tauri";
import type { HardwareCapability, SidecarStatus } from "../types/video";

interface HeaderBarProps {
  sidecarStatus: SidecarStatus | null;
  hardware: HardwareCapability | null;
  probingHardware: boolean;
  onRefreshHardware: () => void;
  onOpenDiagnostics: () => void;
}

export function HeaderBar({
  sidecarStatus,
  hardware,
  probingHardware,
  onRefreshHardware,
  onOpenDiagnostics,
}: HeaderBarProps) {
  const hwActive = hardware && !hardware.usingSoftwareFallback;

  return (
    <header className="sticky top-0 z-20 border-b border-zinc-800/80 bg-zinc-950/90 backdrop-blur-md">
      <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-6 py-3.5">
        <div className="flex items-center gap-3">
          <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-400 ring-1 ring-emerald-500/30">
            <Film className="h-5 w-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-semibold tracking-tight text-zinc-50">
                VideoCompressor
              </h1>
              <span className="inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2 py-0.5 text-[11px] font-medium text-emerald-300">
                <ShieldCheck className="h-3 w-3" />
                100% 纯本地离线
              </span>
            </div>
            <p className="text-xs text-zinc-400">
              无需 ffprobe · 硬件加速自动探测与无感软编回退 · 本地隐私零上传
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <button
            type="button"
            onClick={onRefreshHardware}
            disabled={probingHardware}
            title={hardware?.probeSummary ?? "点击重新探测本机硬件编码器"}
            className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition disabled:cursor-not-allowed disabled:opacity-60 ${
              hwActive
                ? "border-sky-500/35 bg-sky-500/10 text-sky-300 hover:bg-sky-500/15"
                : "border-zinc-700 bg-zinc-900 text-zinc-300 hover:border-zinc-500 hover:bg-zinc-800"
            }`}
          >
            {hwActive ? (
              <Zap className="h-3.5 w-3.5 text-sky-400" />
            ) : (
              <Cpu className="h-3.5 w-3.5 text-zinc-400" />
            )}
            <span>
              {probingHardware
                ? "探测编码器中..."
                : hardware
                  ? formatEncoderLabel(hardware.preferredH264)
                  : "未探测硬编器"}
            </span>
            <RefreshCw
              className={`h-3 w-3 opacity-75 ${probingHardware ? "animate-spin" : ""}`}
            />
          </button>

          <button
            type="button"
            onClick={onOpenDiagnostics}
            className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition ${
              sidecarStatus?.ready
                ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-300 hover:bg-emerald-500/15"
                : "border-amber-500/35 bg-amber-500/10 text-amber-300 hover:bg-amber-500/15"
            }`}
          >
            {sidecarStatus?.ready ? (
              <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
            ) : (
              <HardDrive className="h-3.5 w-3.5 text-amber-400" />
            )}
            <span>
              {sidecarStatus?.ready
                ? `FFmpeg 就绪 (${sidecarStatus.targetTriple})`
                : "FFmpeg Sidecar 状态"}
            </span>
          </button>
        </div>
      </div>
    </header>
  );
}
