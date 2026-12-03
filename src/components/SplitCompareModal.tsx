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
import { useAccessibleModal } from "../hooks/useAccessibleModal";
import type { CompressionTask } from "../types/video";

interface SplitCompareModalProps {
  task: CompressionTask | null;
  onClose: () => void;
}

type CompareViewMode = "split" | "side";
type AudioSource = "orig" | "comp";
const PLAYBACK_RATES = [0.5, 1, 1.5, 2] as const;

export function SplitCompareModal({ task, onClose }: SplitCompareModalProps) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const origVideoRef = useRef<HTMLVideoElement | null>(null);
  const compVideoRef = useRef<HTMLVideoElement | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);

  const [viewMode, setViewMode] = useState<CompareViewMode>("split");
  const [splitPercent, setSplitPercent] = useState(50);
  const [mediaState, setMediaState] = useState<{
    key: string;
    origSrc: string;
    compSrc: string;
  } | null>(null);
  const [errorState, setErrorState] = useState<{
    key: string;
    message: string;
  } | null>(null);

  const [playbackState, setPlaybackState] = useState<{
    key: string | null;
    isPlaying: boolean;
    currentTime: number;
    duration: number;
  }>({
    key: null,
    isPlaying: false,
    currentTime: 0,
    duration: 0,
  });

  const [isMuted, setIsMuted] = useState(true);
  const [audioSource, setAudioSource] = useState<AudioSource>("comp");
  const [volume, setVolume] = useState(0.8);
  const [playbackRate, setPlaybackRate] = useState<number>(1);

  const isOpen = Boolean(task && task.result);
  useAccessibleModal(isOpen, dialogRef, onClose);

  const inputPath = task?.inputPath ?? null;
  const outputPath = task?.outputPath ?? null;
  const mediaKey =
    inputPath && outputPath ? `${inputPath}\0${outputPath}` : null;

  const origSrc = mediaState?.key === mediaKey ? mediaState.origSrc : null;
  const compSrc = mediaState?.key === mediaKey ? mediaState.compSrc : null;
  const loadError = errorState?.key === mediaKey ? errorState.message : null;
  const isPlaying =
    playbackState.key === mediaKey ? playbackState.isPlaying : false;
  const currentTime =
    playbackState.key === mediaKey ? playbackState.currentTime : 0;
  const duration = playbackState.key === mediaKey ? playbackState.duration : 0;

  const setIsPlaying = useCallback(
    (playing: boolean) => {
      setPlaybackState((prev) => ({
        key: mediaKey,
        isPlaying: playing,
        currentTime: prev.key === mediaKey ? prev.currentTime : 0,
        duration: prev.key === mediaKey ? prev.duration : 0,
      }));
    },
    [mediaKey],
  );

  const setCurrentTime = useCallback(
    (time: number) => {
      setPlaybackState((prev) => ({
        key: mediaKey,
        isPlaying: prev.key === mediaKey ? prev.isPlaying : false,
        currentTime: time,
        duration: prev.key === mediaKey ? prev.duration : 0,
      }));
    },
    [mediaKey],
  );

  const setDuration = useCallback(
    (nextDuration: number) => {
      setPlaybackState((prev) => ({
        key: mediaKey,
        isPlaying: prev.key === mediaKey ? prev.isPlaying : false,
        currentTime: prev.key === mediaKey ? prev.currentTime : 0,
        duration: nextDuration,
      }));
    },
    [mediaKey],
  );

  const origMuted = isMuted || audioSource !== "orig";
  const compMuted = isMuted || audioSource !== "comp";

  useEffect(() => {
    if (!mediaKey || !inputPath || !outputPath) {
      return;
    }

    let cancelled = false;

    const prepareUrls = async () => {
      try {
        if (isTauriRuntime()) {
          const [safeOrig, safeComp] = await Promise.all([
            allowAssetFile(inputPath),
            allowAssetFile(outputPath),
          ]);
          if (!cancelled) {
            setErrorState(null);
            setMediaState({
              key: mediaKey,
              origSrc: toSafeAssetUrl(safeOrig),
              compSrc: toSafeAssetUrl(safeComp),
            });
          }
        } else {
          if (!cancelled) {
            setErrorState(null);
            setMediaState({
              key: mediaKey,
              origSrc: toSafeAssetUrl(inputPath),
              compSrc: toSafeAssetUrl(outputPath),
            });
          }
        }
      } catch (err) {
        if (!cancelled) {
          setErrorState({ key: mediaKey, message: formatTauriError(err) });
        }
      }
    };

    void prepareUrls();
    return () => {
      cancelled = true;
    };
  }, [mediaKey, inputPath, outputPath]);

  useEffect(() => {
    const rate = playbackRate;
    if (origVideoRef.current) {
      origVideoRef.current.playbackRate = rate;
    }
    if (compVideoRef.current) {
      compVideoRef.current.playbackRate = rate;
    }
  }, [playbackRate, viewMode, origSrc, compSrc]);

  useEffect(() => {
    if (origVideoRef.current) {
      origVideoRef.current.muted = origMuted;
      origVideoRef.current.volume = volume;
    }
    if (compVideoRef.current) {
      compVideoRef.current.muted = compMuted;
      compVideoRef.current.volume = volume;
    }
  }, [origMuted, compMuted, volume, viewMode, origSrc, compSrc]);

  const pauseBoth = useCallback(() => {
    origVideoRef.current?.pause();
    compVideoRef.current?.pause();
    setIsPlaying(false);
  }, [setIsPlaying]);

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
  }, [isPlaying, pauseBoth, setIsPlaying]);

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
    [duration, setCurrentTime],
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
  const deltaBytes = result.inputSizeBytes - result.outputSizeBytes;
  const isSaved = deltaBytes >= 0;
  const absBytes = Math.abs(deltaBytes);
  const absPercent = Math.abs((1 - result.compressionRatio) * 100);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm dark:bg-black/85"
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
        aria-labelledby="split-compare-modal-title"
        tabIndex={-1}
        className="flex max-h-[94vh] w-full max-w-6xl flex-col overflow-hidden rounded-2xl border border-zinc-200 bg-white shadow-2xl outline-none dark:border-zinc-800 dark:bg-zinc-950"
      >
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-zinc-200 bg-zinc-50 px-5 py-3.5 dark:border-zinc-800 dark:bg-zinc-900/90">
          <div className="min-w-0">
            <h2
              id="split-compare-modal-title"
              className="truncate text-sm font-semibold text-zinc-900 dark:text-zinc-100"
            >
              画质与体积实时对比 · {task.metadata?.fileName ?? result.inputPath}
            </h2>
            <p className="mt-0.5 text-xs text-zinc-500 dark:text-zinc-400">
              通过本地安全协议流式加载原片与压缩成品，零上传无缓冲
            </p>
          </div>

          <div className="flex items-center gap-2">
            <div className="flex rounded-lg border border-zinc-200 bg-white p-0.5 text-xs dark:border-zinc-700 dark:bg-zinc-950">
              <button
                type="button"
                onClick={() => {
                  pauseBoth();
                  setViewMode("split");
                }}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium transition ${
                  viewMode === "split"
                    ? "bg-emerald-600 text-white dark:bg-emerald-500 dark:text-zinc-950"
                    : "text-zinc-600 hover:text-zinc-900 dark:text-zinc-300 dark:hover:text-zinc-100"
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
                    ? "bg-emerald-600 text-white dark:bg-emerald-500 dark:text-zinc-950"
                    : "text-zinc-600 hover:text-zinc-900 dark:text-zinc-300 dark:hover:text-zinc-100"
                }`}
              >
                <Columns2 className="h-3.5 w-3.5" />
                并排双屏
              </button>
            </div>

            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-zinc-200 bg-white p-1.5 text-zinc-500 transition hover:text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100"
              aria-label="关闭对比窗口"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto bg-zinc-950 p-4 dark:bg-black/90">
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
                muted={compMuted}
                playsInline
                preload="metadata"
                onEnded={() => setIsPlaying(false)}
                className="pointer-events-none absolute inset-0 h-full w-full object-contain"
              />

              <video
                ref={origVideoRef}
                src={origSrc}
                muted={origMuted}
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
                  muted={origMuted}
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
                  muted={compMuted}
                  playsInline
                  preload="metadata"
                  onEnded={() => setIsPlaying(false)}
                  className="aspect-video w-full object-contain"
                />
              </div>
            </div>
          )}
        </div>

        <div className="border-t border-zinc-200 bg-zinc-50 px-5 py-3.5 dark:border-zinc-800 dark:bg-zinc-900/90">
          <div className="flex flex-wrap items-center gap-3">
            <button
              type="button"
              onClick={() => void togglePlay()}
              disabled={!origSrc || !compSrc}
              className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-emerald-500 disabled:opacity-50 dark:bg-emerald-500 dark:text-zinc-950 dark:hover:bg-emerald-400"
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
                className="rounded-lg border border-zinc-300 bg-white px-2 py-1 font-mono text-[11px] text-zinc-700 hover:border-zinc-400 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300 dark:hover:border-zinc-500"
              >
                -0.1 秒
              </button>
              <button
                type="button"
                onClick={() => nudgeStep(0.1)}
                className="rounded-lg border border-zinc-300 bg-white px-2 py-1 font-mono text-[11px] text-zinc-700 hover:border-zinc-400 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300 dark:hover:border-zinc-500"
              >
                +0.1 秒
              </button>
            </div>

            <div className="flex min-w-[200px] flex-1 items-center gap-2.5 text-xs">
              <span className="font-mono text-[11px] text-zinc-500 dark:text-zinc-400">
                {formatDuration(currentTime)}
              </span>
              <input
                type="range"
                min={0}
                max={duration || 1}
                step={0.05}
                value={currentTime}
                aria-label="播放进度"
                onChange={(e) => seekBoth(Number(e.target.value))}
                className="h-1.5 flex-1 cursor-pointer accent-emerald-600 dark:accent-emerald-500"
              />
              <span className="font-mono text-[11px] text-zinc-500 dark:text-zinc-400">
                {formatDuration(duration)}
              </span>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  if (isMuted && volume === 0) {
                    setVolume(0.8);
                  }
                  setIsMuted((m) => !m);
                }}
                className="rounded-lg border border-zinc-300 bg-white p-1.5 text-zinc-700 hover:border-zinc-400 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300 dark:hover:border-zinc-500"
                title={isMuted ? "开启声音" : "静音"}
                aria-label={isMuted ? "开启声音" : "静音"}
              >
                {isMuted ? (
                  <VolumeX className="h-4 w-4" />
                ) : (
                  <Volume2 className="h-4 w-4" />
                )}
              </button>

              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={isMuted ? 0 : volume}
                aria-label="音量"
                onChange={(e) => {
                  const next = Number(e.target.value);
                  setVolume(next);
                  setIsMuted(next === 0);
                }}
                className="h-1.5 w-16 cursor-pointer accent-emerald-600 dark:accent-emerald-500"
              />

              <div
                className="flex items-center rounded-lg border border-zinc-200 bg-white p-0.5 text-[11px] dark:border-zinc-800 dark:bg-zinc-950"
                role="group"
                aria-label="声源选择"
              >
                <button
                  type="button"
                  onClick={() => {
                    setAudioSource("orig");
                    if (isMuted) {
                      if (volume === 0) setVolume(0.8);
                      setIsMuted(false);
                    }
                  }}
                  className={`rounded px-2 py-0.5 transition ${
                    audioSource === "orig" && !isMuted
                      ? "bg-sky-500/20 font-semibold text-sky-700 dark:text-sky-300"
                      : "text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-200"
                  }`}
                >
                  原片音
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setAudioSource("comp");
                    if (isMuted) {
                      if (volume === 0) setVolume(0.8);
                      setIsMuted(false);
                    }
                  }}
                  className={`rounded px-2 py-0.5 transition ${
                    audioSource === "comp" && !isMuted
                      ? "bg-emerald-500/20 font-semibold text-emerald-700 dark:text-emerald-300"
                      : "text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-200"
                  }`}
                >
                  成品音
                </button>
              </div>
            </div>

            <div className="flex items-center gap-1 rounded-lg border border-zinc-200 bg-white p-0.5 dark:border-zinc-800 dark:bg-zinc-950">
              {PLAYBACK_RATES.map((rate) => (
                <button
                  key={rate}
                  type="button"
                  onClick={() => setPlaybackRate(rate)}
                  className={`rounded px-2 py-0.5 font-mono text-[11px] transition ${
                    playbackRate === rate
                      ? "bg-zinc-900 font-semibold text-white dark:bg-zinc-200 dark:text-zinc-950"
                      : "text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-200"
                  }`}
                >
                  {rate} 倍
                </button>
              ))}
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center justify-between gap-3 border-t border-zinc-200 pt-3 text-xs dark:border-zinc-800/80">
            <div className="flex flex-wrap items-center gap-4 text-zinc-700 dark:text-zinc-300">
              <span>
                原片：
                <strong className="font-mono">
                  {formatBytes(result.inputSizeBytes)}
                </strong>
              </span>
              <span>
                成品：
                <strong
                  className={`font-mono ${isSaved ? "text-emerald-700 dark:text-emerald-300" : "text-amber-700 dark:text-amber-300"}`}
                >
                  {formatBytes(result.outputSizeBytes)}
                </strong>
              </span>
              <span>
                {isSaved ? "净节省：" : "体积增大："}
                <strong
                  className={`font-mono ${isSaved ? "text-emerald-700 dark:text-emerald-300" : "text-amber-700 dark:text-amber-300"}`}
                >
                  {isSaved
                    ? `${formatBytes(absBytes)} (${absPercent.toFixed(1)}%)`
                    : `+${formatBytes(absBytes)} (+${absPercent.toFixed(1)}%)`}
                </strong>
              </span>
              <span className="rounded border border-zinc-200 bg-white px-2 py-0.5 font-mono text-[11px] text-sky-700 dark:border-zinc-700 dark:bg-zinc-950 dark:text-sky-300">
                {formatEncoderLabel(result.encoderUsed)}
                {result.usedFallback ? "（软件回退）" : ""}
              </span>
            </div>

            <button
              type="button"
              onClick={() => void revealInFolder(result.outputPath)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-300 bg-white px-3 py-1.5 text-xs font-medium text-zinc-700 transition hover:border-zinc-400 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:border-zinc-500"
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
