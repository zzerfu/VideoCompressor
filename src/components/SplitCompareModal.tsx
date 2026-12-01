import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Columns2,
  FolderSearch,
  Pause,
  Play,
  SlidersHorizontal,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import {
  allowAssetFile,
  formatBytes,
  formatDuration,
  formatEncoderLabel,
  formatTauriError,
  isTauriRuntime,
  revealInFolder,
  toSafeAssetUrl,
} from "../lib/tauri";
import type { CompressionTask } from "../types/video";

interface SplitCompareModalProps {
  task: CompressionTask | null;
  onClose: () => void;
}

type CompareViewMode = "split" | "side";
const PLAYBACK_RATES = [0.5, 1, 1.5, 2] as const;

export function SplitCompareModal({ task, onClose }: SplitCompareModalProps) {
  const origVideoRef = useRef<HTMLVideoElement | null>(null);
  const compVideoRef = useRef<HTMLVideoElement | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);

  const [viewMode, setViewMode] = useState<CompareViewMode>("split");
  const [splitPercent, setSplitPercent] = useState(50);
  const [origSrc, setOrigSrc] = useState<string | null>(null);
  const [compSrc, setCompSrc] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [isPlaying, setIsPlaying] = useState(false);
  const [isMuted, setIsMuted] = useState(true);
  const [playbackRate, setPlaybackRate] = useState<number>(1);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);

  useEffect(() => {
    if (!task || !task.outputPath) {
      setOrigSrc(null);
      setCompSrc(null);
      return;
    }

    let cancelled = false;
    setLoadError(null);
    setIsPlaying(false);
    setCurrentTime(0);

    const prepareUrls = async () => {
      try {
        if (isTauriRuntime()) {
          const [safeOrig, safeComp] = await Promise.all([
            allowAssetFile(task.inputPath),
            allowAssetFile(task.outputPath!),
          ]);
          if (!cancelled) {
            setOrigSrc(toSafeAssetUrl(safeOrig));
            setCompSrc(toSafeAssetUrl(safeComp));
          }
        } else {
          if (!cancelled) {
            setOrigSrc(toSafeAssetUrl(task.inputPath));
            setCompSrc(toSafeAssetUrl(task.outputPath!));
          }
        }
      } catch (err) {
        if (!cancelled) {
          setLoadError(formatTauriError(err));
        }
      }
    };

    void prepareUrls();
    return () => {
      cancelled = true;
    };
  }, [task]);

  useEffect(() => {
    const rate = playbackRate;
    if (origVideoRef.current) {
      origVideoRef.current.playbackRate = rate;
    }
    if (compVideoRef.current) {
      compVideoRef.current.playbackRate = rate;
    }
  }, [playbackRate, viewMode]);

  useEffect(() => {
    if (origVideoRef.current) {
      origVideoRef.current.muted = isMuted;
    }
    if (compVideoRef.current) {
      compVideoRef.current.muted = isMuted;
    }
  }, [isMuted, viewMode]);

  const pauseBoth = useCallback(() => {
    origVideoRef.current?.pause();
    compVideoRef.current?.pause();
    setIsPlaying(false);
  }, []);

  const togglePlay = useCallback(async () => {
    const orig = origVideoRef.current;
    const comp = compVideoRef.current;
    if (!orig || !comp) {
      return;
    }

    if (isPlaying) {
      pauseBoth();
      return;
    }

    comp.currentTime = orig.currentTime;
    try {
      await Promise.all([orig.play(), comp.play()]);
      setIsPlaying(true);
    } catch {
      pauseBoth();
    }
  }, [isPlaying, pauseBoth]);

  const seekBoth = useCallback(
    (nextTime: number) => {
      const clamped = Math.max(0, Math.min(duration || 0, nextTime));
      if (origVideoRef.current) {
        origVideoRef.current.currentTime = clamped;
      }
      if (compVideoRef.current) {
        compVideoRef.current.currentTime = clamped;
      }
      setCurrentTime(clamped);
    },
    [duration],
  );

  const nudgeStep = useCallback(
    (deltaSeconds: number) => {
      pauseBoth();
      seekBoth(currentTime + deltaSeconds);
    },
    [currentTime, pauseBoth, seekBoth],
  );

  const updateSplitFromClientX = (clientX: number) => {
    const rect = stageRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) {
      return;
    }
    const pct = ((clientX - rect.left) / rect.width) * 100;
    setSplitPercent(Math.max(0, Math.min(100, pct)));
  };

  if (!task || !task.result) {
    return null;
  }

  const result = task.result;
  const savedBytes = Math.max(0, result.inputSizeBytes - result.outputSizeBytes);
  const savedPercent = (1 - result.compressionRatio) * 100;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 p-4 backdrop-blur-sm">
      <div className="flex max-h-[94vh] w-full max-w-6xl flex-col overflow-hidden rounded-2xl border border-zinc-800 bg-zinc-950 shadow-2xl">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-zinc-800 bg-zinc-900/90 px-5 py-3.5">
          <div className="min-w-0">
            <h2 className="truncate text-sm font-semibold text-zinc-100">
              画质与体积实时对比 · {task.metadata?.fileName ?? result.inputPath}
            </h2>
            <p className="mt-0.5 text-xs text-zinc-400">
              通过 Tauri Asset Protocol (`convertFileSrc`) 本地安全流式加载原片与压缩成品
            </p>
          </div>

          <div className="flex items-center gap-2">
            <div className="flex rounded-lg border border-zinc-700 bg-zinc-950 p-0.5 text-xs">
              <button
                type="button"
                onClick={() => {
                  pauseBoth();
                  setViewMode("split");
                }}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium transition ${
                  viewMode === "split"
                    ? "bg-emerald-500 text-zinc-950"
                    : "text-zinc-300 hover:text-zinc-100"
                }`}
              >
                <SlidersHorizontal className="h-3.5 w-3.5" />
                卷帘分屏
              </button>
              <button
                type="button"
                onClick={() => {
                  pauseBoth();
                  setViewMode("side");
                }}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium transition ${
                  viewMode === "side"
                    ? "bg-emerald-500 text-zinc-950"
                    : "text-zinc-300 hover:text-zinc-100"
                }`}
              >
                <Columns2 className="h-3.5 w-3.5" />
                并排双屏
              </button>
            </div>

            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-zinc-700 bg-zinc-900 p-1.5 text-zinc-400 transition hover:text-zinc-100"
              aria-label="关闭对比窗口"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto bg-black/90 p-4">
          {loadError ? (
            <div className="flex h-80 items-center justify-center rounded-xl border border-rose-500/30 bg-rose-500/10 p-6 text-sm text-rose-200">
              加载本地视频失败：{loadError}
            </div>
          ) : !origSrc || !compSrc ? (
            <div className="flex h-80 items-center justify-center text-xs text-zinc-400">
              正在授权并加载本地视频对比流...
            </div>
          ) : viewMode === "split" ? (
            <div
              ref={stageRef}
              onPointerDown={(e) => {
                draggingRef.current = true;
                e.currentTarget.setPointerCapture(e.pointerId);
                updateSplitFromClientX(e.clientX);
              }}
              onPointerMove={(e) => {
                if (draggingRef.current) {
                  updateSplitFromClientX(e.clientX);
                }
              }}
              onPointerUp={() => {
                draggingRef.current = false;
              }}
              className="relative mx-auto aspect-video max-h-[60vh] w-full cursor-ew-resize select-none overflow-hidden rounded-xl border border-zinc-800 bg-black"
            >
              <video
                ref={compVideoRef}
                src={compSrc}
                muted={isMuted}
                playsInline
                preload="metadata"
                onEnded={() => setIsPlaying(false)}
                className="pointer-events-none absolute inset-0 h-full w-full object-contain"
              />

              <video
                ref={origVideoRef}
                src={origSrc}
                muted={isMuted}
                playsInline
                preload="metadata"
                onLoadedMetadata={(e) => {
                  const vidDuration = e.currentTarget.duration;
                  if (Number.isFinite(vidDuration) && vidDuration > 0) {
                    setDuration(vidDuration);
                  }
                }}
                onTimeUpdate={(e) => {
                  const t = e.currentTarget.currentTime;
                  setCurrentTime(t);
                  if (
                    compVideoRef.current &&
                    Math.abs(compVideoRef.current.currentTime - t) > 0.08
                  ) {
                    compVideoRef.current.currentTime = t;
                  }
                }}
                onEnded={() => setIsPlaying(false)}
                style={{
                  clipPath: `inset(0 ${100 - splitPercent}% 0 0)`,
                }}
                className="pointer-events-none absolute inset-0 h-full w-full object-contain"
              />

              <div className="pointer-events-none absolute top-3 left-3 rounded-md bg-black/75 px-2.5 py-1 text-[11px] font-medium text-zinc-100 ring-1 ring-white/15">
                压缩前（原片 · {formatBytes(result.inputSizeBytes)}）
              </div>
              <div className="pointer-events-none absolute top-3 right-3 rounded-md bg-emerald-950/85 px-2.5 py-1 text-[11px] font-medium text-emerald-200 ring-1 ring-emerald-400/30">
                压缩后（{formatBytes(result.outputSizeBytes)}）
              </div>

              <div
                style={{ left: `${splitPercent}%` }}
                className="pointer-events-none absolute inset-y-0 -translate-x-1/2"
              >
                <div className="h-full w-0.5 bg-white shadow-[0_0_8px_rgba(0,0,0,0.8)]" />
                <div className="absolute top-1/2 left-1/2 flex h-9 w-9 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-white/80 bg-zinc-900/90 text-white shadow-lg">
                  <ChevronLeft className="h-3.5 w-3.5 -mr-0.5" />
                  <ChevronRight className="h-3.5 w-3.5 -ml-0.5" />
                </div>
              </div>
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              <div className="overflow-hidden rounded-xl border border-zinc-800 bg-black">
                <div className="border-b border-zinc-800 bg-zinc-900/80 px-3 py-1.5 text-xs font-medium text-zinc-200">
                  压缩前 · {formatBytes(result.inputSizeBytes)}
                </div>
                <video
                  ref={origVideoRef}
                  src={origSrc}
                  muted={isMuted}
                  playsInline
                  preload="metadata"
                  onLoadedMetadata={(e) => {
                    const vidDuration = e.currentTarget.duration;
                    if (Number.isFinite(vidDuration) && vidDuration > 0) {
                      setDuration(vidDuration);
                    }
                  }}
                  onTimeUpdate={(e) => {
                    const t = e.currentTarget.currentTime;
                    setCurrentTime(t);
                    if (
                      compVideoRef.current &&
                      Math.abs(compVideoRef.current.currentTime - t) > 0.08
                    ) {
                      compVideoRef.current.currentTime = t;
                    }
                  }}
                  onEnded={() => setIsPlaying(false)}
                  className="aspect-video w-full object-contain"
                />
              </div>

              <div className="overflow-hidden rounded-xl border border-emerald-500/30 bg-black">
                <div className="border-b border-zinc-800 bg-emerald-950/30 px-3 py-1.5 text-xs font-medium text-emerald-200">
                  压缩后 · {formatBytes(result.outputSizeBytes)}
                </div>
                <video
                  ref={compVideoRef}
                  src={compSrc}
                  muted={isMuted}
                  playsInline
                  preload="metadata"
                  onEnded={() => setIsPlaying(false)}
                  className="aspect-video w-full object-contain"
                />
              </div>
            </div>
          )}
        </div>

        <div className="border-t border-zinc-800 bg-zinc-900/90 px-5 py-3.5">
          <div className="flex flex-wrap items-center gap-3">
            <button
              type="button"
              onClick={() => void togglePlay()}
              disabled={!origSrc || !compSrc}
              className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:opacity-50"
            >
              {isPlaying ? (
                <>
                  <Pause className="h-3.5 w-3.5 fill-current" />
                  暂停
                </>
              ) : (
                <>
                  <Play className="h-3.5 w-3.5 fill-current" />
                  同步播放
                </>
              )}
            </button>

            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => nudgeStep(-0.1)}
                className="rounded-lg border border-zinc-700 bg-zinc-950 px-2 py-1 font-mono text-[11px] text-zinc-300 hover:border-zinc-500"
              >
                -0.1s
              </button>
              <button
                type="button"
                onClick={() => nudgeStep(0.1)}
                className="rounded-lg border border-zinc-700 bg-zinc-950 px-2 py-1 font-mono text-[11px] text-zinc-300 hover:border-zinc-500"
              >
                +0.1s
              </button>
            </div>

            <div className="flex min-w-[200px] flex-1 items-center gap-2.5 text-xs">
              <span className="font-mono text-[11px] text-zinc-400">
                {formatDuration(currentTime)}
              </span>
              <input
                type="range"
                min={0}
                max={duration || 1}
                step={0.05}
                value={currentTime}
                onChange={(e) => seekBoth(Number(e.target.value))}
                className="h-1.5 flex-1 cursor-pointer accent-emerald-500"
              />
              <span className="font-mono text-[11px] text-zinc-400">
                {formatDuration(duration)}
              </span>
            </div>

            <button
              type="button"
              onClick={() => setIsMuted((m) => !m)}
              className="rounded-lg border border-zinc-700 bg-zinc-950 p-1.5 text-zinc-300 hover:border-zinc-500"
              title={isMuted ? "开启声音" : "静音"}
            >
              {isMuted ? (
                <VolumeX className="h-4 w-4" />
              ) : (
                <Volume2 className="h-4 w-4" />
              )}
            </button>

            <div className="flex items-center gap-1 rounded-lg border border-zinc-800 bg-zinc-950 p-0.5">
              {PLAYBACK_RATES.map((rate) => (
                <button
                  key={rate}
                  type="button"
                  onClick={() => setPlaybackRate(rate)}
                  className={`rounded px-2 py-0.5 font-mono text-[11px] transition ${
                    playbackRate === rate
                      ? "bg-zinc-200 font-semibold text-zinc-950"
                      : "text-zinc-400 hover:text-zinc-200"
                  }`}
                >
                  {rate}x
                </button>
              ))}
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center justify-between gap-3 border-t border-zinc-800/80 pt-3 text-xs">
            <div className="flex flex-wrap items-center gap-4 text-zinc-300">
              <span>
                原片：<strong className="font-mono">{formatBytes(result.inputSizeBytes)}</strong>
              </span>
              <span>
                成品：
                <strong className="font-mono text-emerald-300">
                  {formatBytes(result.outputSizeBytes)}
                </strong>
              </span>
              <span>
                净节省：
                <strong className="font-mono text-emerald-300">
                  {formatBytes(savedBytes)} ({savedPercent.toFixed(1)}%)
                </strong>
              </span>
              <span className="rounded border border-zinc-700 bg-zinc-950 px-2 py-0.5 font-mono text-[11px] text-sky-300">
                {formatEncoderLabel(result.encoderUsed)}
                {result.usedFallback ? "（软件回退）" : ""}
              </span>
            </div>

            <button
              type="button"
              onClick={() => void revealInFolder(result.outputPath)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs font-medium text-zinc-200 transition hover:border-zinc-500"
            >
              <FolderSearch className="h-3.5 w-3.5" />
              在文件夹中显示成品
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
