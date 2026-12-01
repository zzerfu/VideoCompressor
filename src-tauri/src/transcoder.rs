use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::sync::oneshot;

use crate::error::AppError;
use crate::hardware;
use crate::models::{
    CompressionFallbackEvent, CompressionOptions, CompressionProgressEvent, CompressionResult,
    EncoderKind, HardwareCapability, TaskLifecycleEvent, VideoMetadata,
};
use crate::preset::{self, EncodingPlan};
use crate::sidecar;

struct ActiveJobHandle {
    pid: u32,
    temp_path: PathBuf,
    cancelled: Arc<AtomicBool>,
    paused: bool,
    cancel_tx: Option<oneshot::Sender<()>>,
}

/// Coordinates active FFmpeg child processes, progress streaming, fallback, and cleanup.
#[derive(Default)]
pub struct TranscodeManager {
    active_jobs: Arc<Mutex<HashMap<String, ActiveJobHandle>>>,
}

#[derive(Debug, Default, Clone)]
pub struct ProgressAccumulator {
    pub out_time_us: u64,
    pub speed: Option<String>,
    pub fps: Option<f64>,
    pub bitrate: Option<String>,
}

impl ProgressAccumulator {
    /// Applies a single `-progress pipe:1` line. Returns `Some(is_end)` when a `progress=` boundary arrives.
    pub fn apply_line(&mut self, line: &str) -> Option<bool> {
        let (key, raw_val) = line.trim().split_once('=')?;
        let val = raw_val.trim();

        match key {
            "out_time_us" => {
                if let Ok(us) = val.parse::<u64>() {
                    self.out_time_us = us;
                }
            }
            "out_time_ms" => {
                if self.out_time_us == 0 {
                    if let Ok(us) = val.parse::<u64>() {
                        self.out_time_us = us;
                    }
                }
            }
            "speed" => {
                if val != "N/A" && !val.is_empty() {
                    self.speed = Some(val.to_string());
                }
            }
            "fps" => {
                if let Ok(parsed) = val.parse::<f64>() {
                    if parsed.is_finite() && parsed > 0.0 {
                        self.fps = Some(parsed);
                    }
                }
            }
            "bitrate" => {
                if val != "N/A" && !val.is_empty() {
                    self.bitrate = Some(val.to_string());
                }
            }
            "progress" => {
                return Some(val == "end");
            }
            _ => {}
        }

        None
    }

    /// Computes percentage against total duration (clamped to `[0.0, 99.9]` during active encoding).
    pub fn to_event(
        &self,
        task_id: &str,
        total_duration_us: u64,
        encoder_used: EncoderKind,
        used_fallback: bool,
    ) -> CompressionProgressEvent {
        let percent = if total_duration_us > 0 {
            ((self.out_time_us as f64 / total_duration_us as f64) * 100.0).clamp(0.0, 99.9)
        } else {
            0.0
        };

        CompressionProgressEvent {
            task_id: task_id.to_string(),
            percent,
            out_time_us: self.out_time_us,
            total_duration_us,
            speed: self.speed.clone(),
            fps: self.fps,
            bitrate: self.bitrate.clone(),
            encoder_used,
            used_fallback,
        }
    }
}

#[cfg(unix)]
fn send_unix_signal(pid: u32, signal: &str) -> Result<(), AppError> {
    let output = std::process::Command::new("/bin/kill")
        .arg(signal)
        .arg(pid.to_string())
        .output()
        .map_err(|err| AppError::ProcessControl {
            message: format!("调用 /bin/kill 失败: {err}"),
        })?;

    if output.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(AppError::ProcessControl {
            message: if msg.is_empty() {
                format!("向进程 {pid} 发送信号 {signal} 失败")
            } else {
                msg
            },
        })
    }
}

#[cfg(unix)]
fn pause_process(pid: u32) -> Result<(), AppError> {
    send_unix_signal(pid, "-STOP")
}

#[cfg(unix)]
fn resume_process(pid: u32) -> Result<(), AppError> {
    send_unix_signal(pid, "-CONT")
}

#[cfg(unix)]
fn kill_process_by_pid(pid: u32) {
    let _ = send_unix_signal(pid, "-KILL");
}

#[cfg(target_os = "windows")]
mod win_proc {
    use core::ffi::c_void;

    use crate::error::AppError;

    type HANDLE = *mut c_void;
    type HMODULE = *mut c_void;
    type FARPROC = *const c_void;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32)
            -> HANDLE;
        fn TerminateProcess(h_process: HANDLE, u_exit_code: u32) -> i32;
        fn CloseHandle(h_object: HANDLE) -> i32;
        fn GetModuleHandleA(lp_module_name: *const u8) -> HMODULE;
        fn GetProcAddress(h_module: HMODULE, lp_proc_name: *const u8) -> FARPROC;
    }

    fn call_nt_suspend_or_resume(pid: u32, proc_name: &[u8]) -> Result<(), AppError> {
        // SAFETY: Win32 handle lifetime is strictly scoped and closed before returning.
        unsafe {
            let ntdll = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
            if ntdll.is_null() {
                return Err(AppError::ProcessControl {
                    message: String::from("无法定位 ntdll.dll"),
                });
            }

            let proc_addr = GetProcAddress(ntdll, proc_name.as_ptr());
            if proc_addr.is_null() {
                return Err(AppError::ProcessControl {
                    message: String::from("无法获取进程挂起/恢复系统函数"),
                });
            }

            let func: unsafe extern "system" fn(HANDLE) -> i32 = std::mem::transmute(proc_addr);
            let handle = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
            if handle.is_null() {
                return Err(AppError::ProcessControl {
                    message: format!("无法打开目标进程 {pid}"),
                });
            }

            let nt_status = func(handle);
            CloseHandle(handle);

            if nt_status == 0 {
                Ok(())
            } else {
                Err(AppError::ProcessControl {
                    message: format!("Win32 进程控制失败 (NTSTATUS: 0x{nt_status:08x})"),
                })
            }
        }
    }

    pub fn pause_process(pid: u32) -> Result<(), AppError> {
        call_nt_suspend_or_resume(pid, b"NtSuspendProcess\0")
    }

    pub fn resume_process(pid: u32) -> Result<(), AppError> {
        call_nt_suspend_or_resume(pid, b"NtResumeProcess\0")
    }

    pub fn kill_process_by_pid(pid: u32) {
        // SAFETY: Opens handle for termination only and immediately closes it.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !handle.is_null() {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(target_os = "windows")]
use win_proc::{kill_process_by_pid, pause_process, resume_process};

fn cleanup_temp_file(path: &Path) {
    if !path.exists() {
        return;
    }

    for attempt in 0..5 {
        match std::fs::remove_file(path) {
            Ok(()) => return,
            Err(_) if attempt < 4 => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => return,
        }
    }
}

fn emit_lifecycle(app: &AppHandle, task_id: &str, status: &str, message: Option<String>) {
    let _ = app.emit(
        "compression:status",
        TaskLifecycleEvent {
            task_id: task_id.to_string(),
            status: status.to_string(),
            message,
        },
    );
}

impl TranscodeManager {
    /// Executes a single transcode task with automatic hardware -> CPU software fallback.
    pub async fn run_task(
        &self,
        app: &AppHandle,
        capability: &HardwareCapability,
        task_id: &str,
        raw_input_path: &str,
        metadata: &VideoMetadata,
        options: &CompressionOptions,
    ) -> Result<CompressionResult, AppError> {
        let input_path = sidecar::validate_existing_file(raw_input_path)?;
        let (final_output_path, temp_path) =
            preset::resolve_output_and_temp_paths(&input_path, options.output_dir.as_deref())?;

        let primary_encoder =
            hardware::select_encoder(capability, options.codec, options.prefer_hardware);
        let started = Instant::now();

        let primary_plan = preset::build_encoding_plan(metadata, options, primary_encoder);
        let primary_attempt = self
            .execute_single_pass(
                app,
                task_id,
                &input_path,
                &temp_path,
                metadata.duration_us,
                &primary_plan,
                false,
            )
            .await;

        let used_encoder = match primary_attempt {
            Ok(()) => (primary_encoder, false),
            Err(AppError::TaskCancelled) => {
                cleanup_temp_file(&temp_path);
                return Err(AppError::TaskCancelled);
            }
            Err(primary_err) if hardware::is_hardware_encoder(primary_encoder) => {
                cleanup_temp_file(&temp_path);
                let fallback_encoder = hardware::software_fallback_for(options.codec);
                let reason = primary_err.to_string();

                let _ = app.emit(
                    "compression:fallback",
                    CompressionFallbackEvent {
                        task_id: task_id.to_string(),
                        failed_encoder: primary_encoder,
                        fallback_encoder,
                        reason,
                    },
                );

                let fallback_plan = preset::build_encoding_plan(metadata, options, fallback_encoder);
                self.execute_single_pass(
                    app,
                    task_id,
                    &input_path,
                    &temp_path,
                    metadata.duration_us,
                    &fallback_plan,
                    true,
                )
                .await?;

                (fallback_encoder, true)
            }
            Err(err) => {
                cleanup_temp_file(&temp_path);
                return Err(err);
            }
        };

        if let Err(_rename_err) = std::fs::rename(&temp_path, &final_output_path) {
            std::fs::copy(&temp_path, &final_output_path)?;
            cleanup_temp_file(&temp_path);
        }

        if let Err(err) = app.asset_protocol_scope().allow_file(&final_output_path) {
            eprintln!("授权输出文件至 Asset Protocol 失败: {err}");
        }

        let output_size_bytes = std::fs::metadata(&final_output_path)?.len();
        let input_size_bytes = metadata.file_size_bytes.max(1);
        let compression_ratio = output_size_bytes as f64 / input_size_bytes as f64;
        let elapsed_ms = started.elapsed().as_millis() as u64;

        let _ = app.emit(
            "compression:progress",
            CompressionProgressEvent {
                task_id: task_id.to_string(),
                percent: 100.0,
                out_time_us: metadata.duration_us,
                total_duration_us: metadata.duration_us,
                speed: None,
                fps: None,
                bitrate: None,
                encoder_used: used_encoder.0,
                used_fallback: used_encoder.1,
            },
        );
        emit_lifecycle(app, task_id, "completed", None);

        Ok(CompressionResult {
            task_id: task_id.to_string(),
            input_path: input_path.to_string_lossy().into_owned(),
            output_path: final_output_path.to_string_lossy().into_owned(),
            input_size_bytes: metadata.file_size_bytes,
            output_size_bytes,
            compression_ratio,
            encoder_used: used_encoder.0,
            used_fallback: used_encoder.1,
            elapsed_ms,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_single_pass(
        &self,
        app: &AppHandle,
        task_id: &str,
        input_path: &Path,
        temp_path: &Path,
        total_duration_us: u64,
        plan: &EncodingPlan,
        used_fallback: bool,
    ) -> Result<(), AppError> {
        let mut cmd = sidecar::build_tokio_ffmpeg_command()?;
        cmd.args(&plan.pre_input_args)
            .arg("-i")
            .arg(input_path)
            .args(&plan.post_input_args)
            .arg(temp_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|err| AppError::ProcessSpawn {
            message: format!("启动 FFmpeg 转码进程失败: {err}"),
        })?;

        let pid = child.id().ok_or_else(|| AppError::ProcessSpawn {
            message: String::from("未能获取 FFmpeg 子进程 PID"),
        })?;

        let stdout = child.stdout.take().ok_or_else(|| AppError::ProcessSpawn {
            message: String::from("无法接管 FFmpeg stdout 进度管道"),
        })?;
        let stderr = child.stderr.take();

        let stderr_handle = tokio::spawn(async move {
            let mut buf = Vec::with_capacity(4096);
            if let Some(err_pipe) = stderr {
                let mut limited = err_pipe.take(16 * 1024);
                let _ = limited.read_to_end(&mut buf).await;
            }
            String::from_utf8_lossy(&buf).trim().to_string()
        });

        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            jobs.insert(
                task_id.to_string(),
                ActiveJobHandle {
                    pid,
                    temp_path: temp_path.to_path_buf(),
                    cancelled: Arc::clone(&cancelled),
                    paused: false,
                    cancel_tx: Some(cancel_tx),
                },
            );
        }

        emit_lifecycle(app, task_id, "running", None);

        let mut lines = BufReader::new(stdout).lines();
        let mut accumulator = ProgressAccumulator::default();
        let mut last_emit: Option<Instant> = None;
        let mut was_cancelled = false;

        loop {
            tokio::select! {
                biased;
                _ = &mut cancel_rx => {
                    was_cancelled = true;
                    break;
                }
                line_res = lines.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            if let Some(is_end) = accumulator.apply_line(&line) {
                                let should_emit = is_end
                                    || last_emit
                                        .is_none_or(|t| t.elapsed() >= Duration::from_millis(100));
                                if should_emit {
                                    last_emit = Some(Instant::now());
                                    let event = accumulator.to_event(
                                        task_id,
                                        total_duration_us,
                                        plan.encoder,
                                        used_fallback,
                                    );
                                    let _ = app.emit("compression:progress", event);
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(err) => {
                            eprintln!("读取 FFmpeg 进度管道失败: {err}");
                            break;
                        }
                    }
                }
            }
        }

        if was_cancelled || cancelled.load(Ordering::SeqCst) {
            let _ = child.start_kill();
            kill_process_by_pid(pid);
            let _ = child.wait().await;
            let _ = stderr_handle.await;
            self.remove_job(task_id);
            cleanup_temp_file(temp_path);
            return Err(AppError::TaskCancelled);
        }

        let status = child.wait().await.map_err(|err| {
            self.remove_job(task_id);
            cleanup_temp_file(temp_path);
            AppError::TranscodeFailed {
                message: format!("等待 FFmpeg 进程退出失败: {err}"),
            }
        })?;

        let stderr_text = stderr_handle.await.unwrap_or_default();
        self.remove_job(task_id);

        if cancelled.load(Ordering::SeqCst) {
            cleanup_temp_file(temp_path);
            return Err(AppError::TaskCancelled);
        }

        if !status.success() {
            cleanup_temp_file(temp_path);
            let detail = if stderr_text.is_empty() {
                format!("FFmpeg 异常退出（退出码: {:?}）", status.code())
            } else {
                stderr_text
            };
            return Err(AppError::TranscodeFailed { message: detail });
        }

        Ok(())
    }

    fn remove_job(&self, task_id: &str) {
        let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
        jobs.remove(task_id);
    }

    /// Suspends an active FFmpeg child process (`SIGSTOP` on Unix, `NtSuspendProcess` on Windows).
    pub fn pause_task(&self, app: &AppHandle, task_id: &str) -> Result<(), AppError> {
        let pid = {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            let job = jobs.get_mut(task_id).ok_or_else(|| AppError::TaskNotFound {
                task_id: task_id.to_string(),
            })?;
            if job.paused {
                return Ok(());
            }
            job.paused = true;
            job.pid
        };

        if let Err(err) = pause_process(pid) {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            if let Some(job) = jobs.get_mut(task_id) {
                job.paused = false;
            }
            return Err(err);
        }

        emit_lifecycle(app, task_id, "paused", None);
        Ok(())
    }

    /// Resumes a paused FFmpeg child process (`SIGCONT` on Unix, `NtResumeProcess` on Windows).
    pub fn resume_task(&self, app: &AppHandle, task_id: &str) -> Result<(), AppError> {
        let pid = {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            let job = jobs.get_mut(task_id).ok_or_else(|| AppError::TaskNotFound {
                task_id: task_id.to_string(),
            })?;
            if !job.paused {
                return Ok(());
            }
            job.paused = false;
            job.pid
        };

        if let Err(err) = resume_process(pid) {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            if let Some(job) = jobs.get_mut(task_id) {
                job.paused = true;
            }
            return Err(err);
        }

        emit_lifecycle(app, task_id, "running", None);
        Ok(())
    }

    /// Immediately terminates an active FFmpeg child process and removes its residual temp file.
    pub fn cancel_task(&self, app: &AppHandle, task_id: &str) -> Result<(), AppError> {
        let (pid, temp_path, cancel_tx) = {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            let Some(job) = jobs.get_mut(task_id) else {
                return Err(AppError::TaskNotFound {
                    task_id: task_id.to_string(),
                });
            };
            job.cancelled.store(true, Ordering::SeqCst);
            (job.pid, job.temp_path.clone(), job.cancel_tx.take())
        };

        if let Some(tx) = cancel_tx {
            let _ = tx.send(());
        }
        kill_process_by_pid(pid);
        cleanup_temp_file(&temp_path);
        emit_lifecycle(app, task_id, "cancelled", None);
        Ok(())
    }

    /// Synchronously terminates all active FFmpeg child processes and deletes temp files on app exit.
    pub fn terminate_all_sync(&self) {
        let drained: Vec<(u32, PathBuf, Arc<AtomicBool>, Option<oneshot::Sender<()>>)> = {
            let mut jobs = self.active_jobs.lock().expect("active_jobs lock");
            jobs.drain()
                .map(|(_, mut job)| {
                    job.cancelled.store(true, Ordering::SeqCst);
                    (job.pid, job.temp_path, job.cancelled, job.cancel_tx.take())
                })
                .collect()
        };

        for (pid, temp_path, cancelled, cancel_tx) in drained {
            cancelled.store(true, Ordering::SeqCst);
            if let Some(tx) = cancel_tx {
                let _ = tx.send(());
            }
            kill_process_by_pid(pid);
            cleanup_temp_file(&temp_path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_progress_blocks_and_clamps_percent() {
        let mut acc = ProgressAccumulator::default();
        assert_eq!(acc.apply_line("frame=120"), None);
        assert_eq!(acc.apply_line("fps=58.5"), None);
        assert_eq!(acc.apply_line("bitrate=1420.3kbits/s"), None);
        assert_eq!(acc.apply_line("out_time_us=5000000"), None);
        assert_eq!(acc.apply_line("speed=2.45x"), None);
        assert_eq!(acc.apply_line("progress=continue"), Some(false));

        let ev = acc.to_event("task-1", 10_000_000, EncoderKind::H264Videotoolbox, false);
        assert!((ev.percent - 50.0).abs() < 1e-6);
        assert_eq!(ev.out_time_us, 5_000_000);
        assert_eq!(ev.speed.as_deref(), Some("2.45x"));
        assert_eq!(ev.fps, Some(58.5));
        assert_eq!(ev.bitrate.as_deref(), Some("1420.3kbits/s"));

        assert_eq!(acc.apply_line("fps=N/A"), None);
        assert_eq!(acc.apply_line("speed=N/A"), None);
        assert_eq!(acc.apply_line("out_time_us=12000000"), None);
        assert_eq!(acc.apply_line("progress=end"), Some(true));

        let clamped = acc.to_event("task-1", 10_000_000, EncoderKind::Libx264, true);
        assert!((clamped.percent - 99.9).abs() < 1e-6);
        assert!(clamped.used_fallback);
    }
}
