import { useCallback, useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  cancelCompression,
  formatEncoderLabel,
  formatTauriError,
  isSupportedVideoPath,
  isTauriRuntime,
  pauseCompression,
  probeVideo,
  resumeCompression,
  startCompression,
} from "../lib/tauri";
import { useTaskStore } from "../store/useTaskStore";
import type {
  AppErrorPayload,
  CompressionFallbackEvent,
  CompressionProgressEvent,
  CompressionTask,
  TaskLifecycleEvent,
} from "../types/video";

function isCancelledError(err: unknown): boolean {
  if (err && typeof err === "object") {
    const payload = err as Partial<AppErrorPayload>;
    if (payload.code === "TASK_CANCELLED") {
      return true;
    }
  }
  return false;
}

export function useQueueRunner() {
  const [isDraggingOver, setIsDraggingOver] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const loopActiveRef = useRef(false);

  const enqueuePaths = useCallback(async (rawPaths: string[]) => {
    if (rawPaths.length === 0) {
      return;
    }

    const store = useTaskStore.getState();
    const existing = new Set(store.tasks.map((t) => t.inputPath));
    const uniqueSupported: string[] = [];
    const batchSeen = new Set<string>();

    for (const rawPath of rawPaths) {
      if (!isSupportedVideoPath(rawPath)) {
        continue;
      }
      if (existing.has(rawPath) || batchSeen.has(rawPath)) {
        continue;
      }
      batchSeen.add(rawPath);
      uniqueSupported.push(rawPath);
    }

    if (uniqueSupported.length === 0) {
      setNotice("未检测到新的支持视频文件（支持 MP4 / MOV / MKV / AVI / WEBM 等常见格式）");
      return;
    }

    setNotice(null);
    const snapshotOptions = { ...store.globalOptions };
    const newTasks: CompressionTask[] = uniqueSupported.map((inputPath) => ({
      id: crypto.randomUUID(),
      inputPath,
      outputPath: null,
      status: "probing",
      progress: 0,
      speed: null,
      fps: null,
      bitrate: null,
      encoderUsed: null,
      usedFallback: false,
      fallbackNotice: null,
      metadata: null,
      result: null,
      error: null,
      options: { ...snapshotOptions },
    }));

    store.addTasks(newTasks);

    if (!isTauriRuntime()) {
      for (const task of newTasks) {
        useTaskStore
          .getState()
          .markTaskFailed(task.id, "请在 Tauri 桌面窗口中执行本地视频解析");
      }
      return;
    }

    const probeQueue = [...newTasks];
    const probeWorker = async () => {
      while (probeQueue.length > 0) {
        const nextTask = probeQueue.shift();
        if (!nextTask) {
          break;
        }
        try {
          const metadata = await probeVideo(nextTask.inputPath);
          useTaskStore.getState().updateTaskMetadata(nextTask.id, metadata);
        } catch (err) {
          useTaskStore
            .getState()
            .markTaskFailed(nextTask.id, formatTauriError(err));
        }
      }
    };

    const workerCount = Math.min(2, probeQueue.length);
    await Promise.all(Array.from({ length: workerCount }, () => probeWorker()));
  }, []);

  const executeTask = useCallback(async (taskId: string) => {
    const store = useTaskStore.getState();
    const current = store.tasks.find((t) => t.id === taskId);
    if (!current) {
      return;
    }

    if (!isTauriRuntime()) {
      store.markTaskFailed(taskId, "请在 Tauri 桌面应用中执行视频压缩");
      return;
    }

    let metadata = current.metadata;
    if (!metadata) {
      store.updateTaskStatus(taskId, "probing");
      try {
        metadata = await probeVideo(current.inputPath);
        useTaskStore.getState().updateTaskMetadata(taskId, metadata);
      } catch (err) {
        useTaskStore.getState().markTaskFailed(taskId, formatTauriError(err));
        return;
      }
    }

    const freshTask = useTaskStore
      .getState()
      .tasks.find((t) => t.id === taskId);
    if (!freshTask) {
      return;
    }

    useTaskStore.getState().updateTaskStatus(taskId, "running");

    try {
      const result = await startCompression({
        taskId,
        inputPath: freshTask.inputPath,
        metadata,
        options: freshTask.options,
      });
      useTaskStore.getState().markTaskCompleted(result);
    } catch (err) {
      const latest = useTaskStore.getState().tasks.find((t) => t.id === taskId);
      if (isCancelledError(err) || latest?.status === "cancelled") {
        useTaskStore.getState().markTaskCancelled(taskId);
      } else {
        useTaskStore.getState().markTaskFailed(taskId, formatTauriError(err));
      }
    }
  }, []);

  const startAllQueued = useCallback(async () => {
    if (loopActiveRef.current) {
      return;
    }

    loopActiveRef.current = true;
    useTaskStore.getState().applyGlobalOptionsToQueuedTasks();
    useTaskStore.getState().setQueueRunning(true);

    const claimNextTask = (): string | null => {
      const state = useTaskStore.getState();
      const candidate = state.tasks.find(
        (t) => t.status === "queued" && t.metadata !== null,
      );
      if (!candidate) {
        return null;
      }
      state.updateTaskStatus(candidate.id, "running");
      return candidate.id;
    };

    const runWorker = async () => {
      while (true) {
        const nextId = claimNextTask();
        if (nextId) {
          await executeTask(nextId);
          continue;
        }

        const stillProbing = useTaskStore
          .getState()
          .tasks.some((t) => t.status === "probing");
        if (stillProbing) {
          await new Promise((resolve) => setTimeout(resolve, 150));
          continue;
        }
        break;
      }
    };

    try {
      const concurrency = useTaskStore.getState().concurrency;
      await Promise.all(
        Array.from({ length: concurrency }, () => runWorker()),
      );
    } finally {
      loopActiveRef.current = false;
      useTaskStore.getState().setQueueRunning(false);
    }
  }, [executeTask]);

  const startSingleTask = useCallback(
    async (taskId: string) => {
      const store = useTaskStore.getState();
      const task = store.tasks.find((t) => t.id === taskId);
      if (!task) {
        return;
      }
      if (task.status === "failed" || task.status === "cancelled") {
        store.resetTaskForRetry(taskId, store.globalOptions);
      } else {
        store.applyGlobalOptionsToQueuedTasks();
      }
      await executeTask(taskId);
    },
    [executeTask],
  );

  const pauseTask = useCallback(async (taskId: string) => {
    try {
      await pauseCompression(taskId);
      useTaskStore.getState().updateTaskStatus(taskId, "paused");
    } catch (err) {
      setNotice(formatTauriError(err));
    }
  }, []);

  const resumeTask = useCallback(async (taskId: string) => {
    try {
      await resumeCompression(taskId);
      useTaskStore.getState().updateTaskStatus(taskId, "running");
    } catch (err) {
      setNotice(formatTauriError(err));
    }
  }, []);

  const cancelTask = useCallback(async (taskId: string) => {
    const task = useTaskStore.getState().tasks.find((t) => t.id === taskId);
    if (!task) {
      return;
    }

    useTaskStore.getState().markTaskCancelled(taskId);
    if (task.status === "running" || task.status === "paused") {
      try {
        await cancelCompression(taskId);
      } catch (err) {
        setNotice(formatTauriError(err));
      }
    }
  }, []);

  const cancelAllActive = useCallback(async () => {
    const active = useTaskStore
      .getState()
      .tasks.filter((t) => t.status === "running" || t.status === "paused");
    await Promise.all(active.map((task) => cancelTask(task.id)));
  }, [cancelTask]);

  const removeTaskSafe = useCallback(
    async (taskId: string) => {
      const task = useTaskStore.getState().tasks.find((t) => t.id === taskId);
      if (task && (task.status === "running" || task.status === "paused")) {
        await cancelTask(taskId);
      }
      useTaskStore.getState().removeTask(taskId);
    },
    [cancelTask],
  );

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }

    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    const setupListeners = async () => {
      const progressUnlisten = await listen<CompressionProgressEvent>(
        "compression:progress",
        (event) => {
          useTaskStore.getState().updateTaskProgress(event.payload);
        },
      );
      if (disposed) {
        progressUnlisten();
        return;
      }
      unlisteners.push(progressUnlisten);

      const fallbackUnlisten = await listen<CompressionFallbackEvent>(
        "compression:fallback",
        (event) => {
          const { taskId, failedEncoder, fallbackEncoder } = event.payload;
          useTaskStore
            .getState()
            .setTaskFallbackNotice(
              taskId,
              `${formatEncoderLabel(failedEncoder)} 不兼容或执行异常，已无感切换至 ${formatEncoderLabel(fallbackEncoder)}`,
            );
        },
      );
      if (disposed) {
        fallbackUnlisten();
        return;
      }
      unlisteners.push(fallbackUnlisten);

      const statusUnlisten = await listen<TaskLifecycleEvent>(
        "compression:status",
        (event) => {
          const { taskId, status } = event.payload;
          if (status === "paused" || status === "running") {
            useTaskStore.getState().updateTaskStatus(taskId, status);
          } else if (status === "cancelled") {
            useTaskStore.getState().markTaskCancelled(taskId);
          }
        },
      );
      if (disposed) {
        statusUnlisten();
        return;
      }
      unlisteners.push(statusUnlisten);

      const dropUnlisten = await getCurrentWebview().onDragDropEvent(
        (event) => {
          if (
            event.payload.type === "enter" ||
            event.payload.type === "over"
          ) {
            setIsDraggingOver(true);
          } else if (event.payload.type === "leave") {
            setIsDraggingOver(false);
          } else if (event.payload.type === "drop") {
            setIsDraggingOver(false);
            void enqueuePaths(event.payload.paths);
          }
        },
      );
      if (disposed) {
        dropUnlisten();
        return;
      }
      unlisteners.push(dropUnlisten);
    };

    void setupListeners();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [enqueuePaths]);

  return {
    isDraggingOver,
    notice,
    clearNotice: () => setNotice(null),
    enqueuePaths,
    startAllQueued,
    startSingleTask,
    pauseTask,
    resumeTask,
    cancelTask,
    cancelAllActive,
    removeTaskSafe,
  };
}
