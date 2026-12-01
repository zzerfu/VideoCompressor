import { create } from "zustand";
import type {
  CompressionOptions,
  CompressionProgressEvent,
  CompressionResult,
  CompressionTask,
  HardwareCapability,
  SidecarStatus,
  TaskStatus,
  VideoMetadata,
} from "../types/video";

interface TaskStoreState {
  tasks: CompressionTask[];
  globalOptions: CompressionOptions;
  hardware: HardwareCapability | null;
  sidecarStatus: SidecarStatus | null;
  selectedCompareTaskId: string | null;
  queueRunning: boolean;
  concurrency: number;
}

interface TaskStoreActions {
  addTasks: (items: CompressionTask[]) => void;
  removeTask: (taskId: string) => void;
  clearCompleted: () => void;
  updateTaskStatus: (taskId: string, status: TaskStatus) => void;
  updateTaskMetadata: (taskId: string, metadata: VideoMetadata) => void;
  updateTaskProgress: (event: CompressionProgressEvent) => void;
  setTaskFallbackNotice: (taskId: string, notice: string) => void;
  markTaskCompleted: (result: CompressionResult) => void;
  markTaskCancelled: (taskId: string) => void;
  markTaskFailed: (taskId: string, error: string) => void;
  resetTaskForRetry: (taskId: string, options: CompressionOptions) => void;
  setGlobalOptions: (patch: Partial<CompressionOptions>) => void;
  applyGlobalOptionsToQueuedTasks: () => void;
  setHardware: (hardware: HardwareCapability | null) => void;
  setSidecarStatus: (status: SidecarStatus | null) => void;
  setSelectedCompareTaskId: (taskId: string | null) => void;
  setQueueRunning: (running: boolean) => void;
  setConcurrency: (concurrency: number) => void;
}

export type TaskStore = TaskStoreState & TaskStoreActions;

const DEFAULT_OPTIONS: CompressionOptions = {
  preset: "balanced",
  codec: "h264",
  targetSizeMb: 25,
  maxWidth: null,
  preferHardware: true,
  outputDir: null,
  stripAudio: false,
};

function updateSingleTask(
  tasks: CompressionTask[],
  taskId: string,
  updater: (task: CompressionTask) => CompressionTask,
): CompressionTask[] {
  return tasks.map((task) => (task.id === taskId ? updater(task) : task));
}

export const useTaskStore = create<TaskStore>()((set) => ({
  tasks: [],
  globalOptions: DEFAULT_OPTIONS,
  hardware: null,
  sidecarStatus: null,
  selectedCompareTaskId: null,
  queueRunning: false,
  concurrency: 1,

  addTasks: (items) =>
    set((state) => {
      const existingPaths = new Set(state.tasks.map((task) => task.inputPath));
      const uniqueItems = items.filter(
        (item) => !existingPaths.has(item.inputPath),
      );
      return {
        tasks: [...state.tasks, ...uniqueItems],
      };
    }),

  removeTask: (taskId) =>
    set((state) => ({
      tasks: state.tasks.filter((task) => task.id !== taskId),
      selectedCompareTaskId:
        state.selectedCompareTaskId === taskId
          ? null
          : state.selectedCompareTaskId,
    })),

  clearCompleted: () =>
    set((state) => {
      const remaining = state.tasks.filter(
        (task) => task.status !== "completed" && task.status !== "cancelled",
      );
      const selectedStillExists = remaining.some(
        (task) => task.id === state.selectedCompareTaskId,
      );
      return {
        tasks: remaining,
        selectedCompareTaskId: selectedStillExists
          ? state.selectedCompareTaskId
          : null,
      };
    }),

  updateTaskStatus: (taskId, status) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, taskId, (task) => ({
        ...task,
        status,
        error: status === "running" || status === "queued" ? null : task.error,
      })),
    })),

  updateTaskMetadata: (taskId, metadata) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, taskId, (task) => ({
        ...task,
        metadata,
        status: task.status === "probing" ? "queued" : task.status,
      })),
    })),

  updateTaskProgress: (event) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, event.taskId, (task) => ({
        ...task,
        status: task.status === "paused" ? "paused" : "running",
        progress: Math.min(100, Math.max(0, event.percent)),
        speed: event.speed ?? task.speed,
        fps: event.fps ?? task.fps,
        bitrate: event.bitrate ?? task.bitrate,
        encoderUsed: event.encoderUsed,
        usedFallback: event.usedFallback || task.usedFallback,
      })),
    })),

  setTaskFallbackNotice: (taskId, notice) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, taskId, (task) => ({
        ...task,
        usedFallback: true,
        fallbackNotice: notice,
      })),
    })),

  markTaskCompleted: (result) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, result.taskId, (task) => ({
        ...task,
        status: "completed",
        progress: 100,
        outputPath: result.outputPath,
        encoderUsed: result.encoderUsed,
        usedFallback: result.usedFallback || task.usedFallback,
        result,
        error: null,
      })),
    })),

  markTaskCancelled: (taskId) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, taskId, (task) => ({
        ...task,
        status: "cancelled",
        progress: 0,
        speed: null,
        fps: null,
        bitrate: null,
        error: null,
      })),
    })),

  markTaskFailed: (taskId, error) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, taskId, (task) => ({
        ...task,
        status: "failed",
        error,
      })),
    })),

  resetTaskForRetry: (taskId, options) =>
    set((state) => ({
      tasks: updateSingleTask(state.tasks, taskId, (task) => ({
        ...task,
        status: task.metadata ? "queued" : "probing",
        progress: 0,
        speed: null,
        fps: null,
        bitrate: null,
        encoderUsed: null,
        usedFallback: false,
        fallbackNotice: null,
        result: null,
        outputPath: null,
        error: null,
        options: { ...options },
      })),
    })),

  setGlobalOptions: (patch) =>
    set((state) => {
      const nextGlobal = {
        ...state.globalOptions,
        ...patch,
      };
      return {
        globalOptions: nextGlobal,
        tasks: state.tasks.map((task) =>
          task.status === "queued" || task.status === "probing"
            ? { ...task, options: { ...nextGlobal } }
            : task,
        ),
      };
    }),

  applyGlobalOptionsToQueuedTasks: () =>
    set((state) => ({
      tasks: state.tasks.map((task) =>
        task.status === "queued" || task.status === "probing"
          ? { ...task, options: { ...state.globalOptions } }
          : task,
      ),
    })),

  setHardware: (hardware) => set({ hardware }),

  setSidecarStatus: (sidecarStatus) => set({ sidecarStatus }),

  setSelectedCompareTaskId: (selectedCompareTaskId) =>
    set({ selectedCompareTaskId }),

  setQueueRunning: (queueRunning) => set({ queueRunning }),

  setConcurrency: (concurrency) =>
    set({ concurrency: Math.min(2, Math.max(1, Math.round(concurrency))) }),
}));
