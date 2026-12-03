use serde::Serialize;

/// Unified application error serialized to structured JSON for the Tauri frontend.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("当前平台 ({target_triple}) 缺少内置的静态 FFmpeg 转码引擎")]
    SidecarMissing {
        target_triple: String,
        searched: Vec<String>,
    },

    #[error("内置 FFmpeg 转码引擎缺少可执行权限: {path}")]
    SidecarNotExecutable { path: String },

    #[error("无效的文件路径 ({path}): {reason}")]
    InvalidPath { path: String, reason: String },

    #[error("文件系统 I/O 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("启动外部进程失败: {message}")]
    ProcessSpawn { message: String },

    #[error("媒体信息解析失败: {message}")]
    ProbeFailed { message: String },

    #[error("当前 FFmpeg 缺少可用的视频编码器: {message}")]
    NoAvailableEncoder { message: String },

    #[error("视频转码失败: {message}")]
    TranscodeFailed { message: String },

    #[error("转码任务已被取消")]
    TaskCancelled,

    #[error("未找到对应的运行中任务: {task_id}")]
    TaskNotFound { task_id: String },

    #[error("任务 {task_id} 已在运行中，请勿重复启动")]
    TaskAlreadyRunning { task_id: String },

    #[error("进程生命周期控制失败: {message}")]
    ProcessControl { message: String },

    #[error("配置本地视频安全访问作用域失败: {message}")]
    AssetScope { message: String },

    #[error("打开系统文件管理器失败: {message}")]
    Opener { message: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SerializedAppError<'a> {
    code: &'a str,
    message: String,
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::SidecarMissing { .. } => "SIDECAR_MISSING",
            Self::SidecarNotExecutable { .. } => "SIDECAR_NOT_EXECUTABLE",
            Self::InvalidPath { .. } => "INVALID_PATH",
            Self::Io(_) => "IO_ERROR",
            Self::ProcessSpawn { .. } => "PROCESS_SPAWN_ERROR",
            Self::ProbeFailed { .. } => "PROBE_FAILED",
            Self::NoAvailableEncoder { .. } => "NO_AVAILABLE_ENCODER",
            Self::TranscodeFailed { .. } => "TRANSCODE_FAILED",
            Self::TaskCancelled => "TASK_CANCELLED",
            Self::TaskNotFound { .. } => "TASK_NOT_FOUND",
            Self::TaskAlreadyRunning { .. } => "TASK_ALREADY_RUNNING",
            Self::ProcessControl { .. } => "PROCESS_CONTROL_ERROR",
            Self::AssetScope { .. } => "ASSET_SCOPE_ERROR",
            Self::Opener { .. } => "OPENER_ERROR",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let message = match self {
            Self::SidecarMissing {
                target_triple,
                searched,
            } => format!(
                "当前平台 ({target_triple}) 缺少内置的静态 FFmpeg 转码引擎。已检索路径: {}",
                searched.join(" | ")
            ),
            other => other.to_string(),
        };

        SerializedAppError {
            code: self.code(),
            message,
        }
        .serialize(serializer)
    }
}
