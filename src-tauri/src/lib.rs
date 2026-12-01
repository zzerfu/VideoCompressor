mod error;
mod hardware;
mod models;
mod preset;
mod probe;
mod sidecar;
mod transcoder;

use tauri::{Manager, RunEvent};
use tauri_plugin_opener::OpenerExt;

use crate::error::AppError;
use crate::hardware::HardwareProbeCache;
use crate::models::{
    CompressionOptions, CompressionResult, EncodingPlanPreview, HardwareCapability, SidecarStatus,
    VideoMetadata,
};
use crate::transcoder::TranscodeManager;

/// Returns the current FFmpeg sidecar readiness and all 3 cross-platform binary statuses.
#[tauri::command]
fn get_sidecar_status() -> SidecarStatus {
    sidecar::inspect_sidecar_status()
}

/// Authorizes an existing local media file in Tauri's asset protocol scope for `convertFileSrc`.
#[tauri::command]
fn allow_asset_file(app: tauri::AppHandle, path: String) -> Result<String, AppError> {
    let validated = sidecar::validate_existing_file(&path)?;
    app.asset_protocol_scope()
        .allow_file(&validated)
        .map_err(|err| AppError::AssetScope {
            message: err.to_string(),
        })?;

    Ok(validated.to_string_lossy().into_owned())
}

/// Reveals a local input or compressed output file in Finder (macOS) or Explorer (Windows).
#[tauri::command]
fn reveal_in_folder(app: tauri::AppHandle, path: String) -> Result<(), AppError> {
    let validated = sidecar::validate_existing_file(&path)?;
    app.opener()
        .reveal_item_in_dir(&validated)
        .map_err(|err| AppError::Opener {
            message: err.to_string(),
        })?;

    Ok(())
}

/// Probes video metadata via `ffmpeg -i <input>` (no `ffprobe`) and permits asset protocol access.
#[tauri::command]
async fn probe_video(app: tauri::AppHandle, path: String) -> Result<VideoMetadata, AppError> {
    let metadata = probe::probe_video_file(&path).await?;
    if let Err(err) = app.asset_protocol_scope().allow_file(&metadata.path) {
        eprintln!("授权源视频至 Asset Protocol 失败: {err}");
    }
    Ok(metadata)
}

/// Detects cross-platform hardware acceleration encoders with automatic CPU fallback.
#[tauri::command]
async fn detect_hardware_encoders(
    cache: tauri::State<'_, HardwareProbeCache>,
    force_refresh: Option<bool>,
) -> Result<HardwareCapability, AppError> {
    cache.get_or_probe(force_refresh.unwrap_or(false)).await
}

/// Computes an encoding plan preview (target bitrate, output dimensions, estimated size).
#[tauri::command]
async fn preview_compression_plan(
    cache: tauri::State<'_, HardwareProbeCache>,
    metadata: VideoMetadata,
    options: CompressionOptions,
) -> Result<EncodingPlanPreview, AppError> {
    let capability = cache.get_or_probe(false).await?;
    let encoder = hardware::select_encoder(&capability, options.codec, options.prefer_hardware);
    Ok(preset::build_encoding_plan(&metadata, &options, encoder).to_preview())
}

/// Executes a single video compression task with `-progress pipe:1` events and automatic fallback.
#[tauri::command]
async fn start_compression(
    app: tauri::AppHandle,
    cache: tauri::State<'_, HardwareProbeCache>,
    manager: tauri::State<'_, TranscodeManager>,
    task_id: String,
    input_path: String,
    metadata: VideoMetadata,
    options: CompressionOptions,
) -> Result<CompressionResult, AppError> {
    let capability = cache.get_or_probe(false).await?;
    manager
        .run_task(&app, &capability, &task_id, &input_path, &metadata, &options)
        .await
}

/// Pauses an active FFmpeg child process.
#[tauri::command]
fn pause_compression(
    app: tauri::AppHandle,
    manager: tauri::State<'_, TranscodeManager>,
    task_id: String,
) -> Result<(), AppError> {
    manager.pause_task(&app, &task_id)
}

/// Resumes a paused FFmpeg child process.
#[tauri::command]
fn resume_compression(
    app: tauri::AppHandle,
    manager: tauri::State<'_, TranscodeManager>,
    task_id: String,
) -> Result<(), AppError> {
    manager.resume_task(&app, &task_id)
}

/// Cancels an active FFmpeg child process and deletes its residual temporary file.
#[tauri::command]
fn cancel_compression(
    app: tauri::AppHandle,
    manager: tauri::State<'_, TranscodeManager>,
    task_id: String,
) -> Result<(), AppError> {
    manager.cancel_task(&app, &task_id)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .manage(HardwareProbeCache::default())
        .manage(TranscodeManager::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            get_sidecar_status,
            allow_asset_file,
            reveal_in_folder,
            probe_video,
            detect_hardware_encoders,
            preview_compression_plan,
            start_compression,
            pause_compression,
            resume_compression,
            cancel_compression
        ])
        .build(tauri::generate_context!())
        .expect("error while building VideoCompressor application");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { .. } | RunEvent::Exit => {
            app_handle
                .state::<TranscodeManager>()
                .terminate_all_sync();
        }
        _ => {}
    });
}
