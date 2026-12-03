use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use regex::Regex;
use tokio::io::AsyncReadExt;
use tokio::sync::oneshot;

use crate::error::AppError;
use crate::logger;
use crate::models::VideoMetadata;
use crate::process_control;
use crate::sidecar;

struct ActiveProbeHandle {
    pid: u32,
    cancelled: Arc<AtomicBool>,
    cancel_tx: Option<oneshot::Sender<()>>,
}

/// Manages active `ffmpeg -i` probe processes so cancelled tasks terminate immediately.
#[derive(Default)]
pub struct ProbeManager {
    active_probes: Mutex<HashMap<String, ActiveProbeHandle>>,
    pre_cancelled: Mutex<HashSet<String>>,
}

impl ProbeManager {
    /// Cancels an active (or queued) metadata probe for `task_id`. Returns `true` if cancelled.
    pub async fn cancel_probe(&self, task_id: &str) -> bool {
        let handle = {
            let mut active = self.active_probes.lock().expect("active_probes lock");
            if let Some(mut job) = active.remove(task_id) {
                job.cancelled.store(true, Ordering::SeqCst);
                Some((job.pid, job.cancel_tx.take()))
            } else {
                let mut pre = self.pre_cancelled.lock().expect("pre_cancelled lock");
                pre.insert(task_id.to_string());
                None
            }
        };

        if let Some((pid, cancel_tx)) = handle {
            if let Some(tx) = cancel_tx {
                let _ = tx.send(());
            }
            let _ = tokio::task::spawn_blocking(move || process_control::kill_process_by_pid(pid))
                .await;
            logger::info(
                "probe",
                format!("已中止正在解析的任务 {task_id} 的 FFmpeg 探测进程 (PID {pid})"),
            );
            return true;
        }

        false
    }

    /// Synchronously terminates all active FFmpeg probe child processes during app exit.
    pub fn terminate_all_sync(&self) {
        let drained: Vec<(u32, Arc<AtomicBool>, Option<oneshot::Sender<()>>)> = {
            let mut active = self.active_probes.lock().expect("active_probes lock");
            active
                .drain()
                .map(|(_, mut job)| {
                    job.cancelled.store(true, Ordering::SeqCst);
                    (job.pid, job.cancelled, job.cancel_tx.take())
                })
                .collect()
        };

        for (pid, cancelled, cancel_tx) in drained {
            cancelled.store(true, Ordering::SeqCst);
            if let Some(tx) = cancel_tx {
                let _ = tx.send(());
            }
            process_control::kill_process_by_pid(pid);
        }
    }

    fn take_pre_cancelled(&self, task_id: &str) -> bool {
        let mut pre = self.pre_cancelled.lock().expect("pre_cancelled lock");
        pre.remove(task_id)
    }

    fn register(
        &self,
        task_id: &str,
        pid: u32,
        cancelled: Arc<AtomicBool>,
        cancel_tx: oneshot::Sender<()>,
    ) -> bool {
        if self.take_pre_cancelled(task_id) {
            cancelled.store(true, Ordering::SeqCst);
            return false;
        }
        let mut active = self.active_probes.lock().expect("active_probes lock");
        active.insert(
            task_id.to_string(),
            ActiveProbeHandle {
                pid,
                cancelled,
                cancel_tx: Some(cancel_tx),
            },
        );
        true
    }

    fn unregister(&self, task_id: &str) {
        let mut active = self.active_probes.lock().expect("active_probes lock");
        active.remove(task_id);
        let mut pre = self.pre_cancelled.lock().expect("pre_cancelled lock");
        pre.remove(task_id);
    }
}

fn duration_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"Duration:\s*(\d{2,}):(\d{2}):(\d{2})(?:\.(\d+))?")
            .expect("valid duration regex")
    })
}

fn overall_bitrate_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"bitrate:\s*(\d+)\s*kb/s").expect("valid overall bitrate regex"))
}

fn video_codec_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"Video:\s*([a-zA-Z0-9_.-]+)").expect("valid video codec regex"))
}

fn audio_codec_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"Audio:\s*([a-zA-Z0-9_.-]+)").expect("valid audio codec regex"))
}

fn audio_channels_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\b(\d+)\s*channels?\b").expect("valid audio channels regex"))
}

fn resolution_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r",\s*(\d{2,5})x(\d{2,5})(?:\s*\[|,|\s|$)").expect("valid resolution regex")
    })
}

fn fps_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)\s*fps").expect("valid fps regex"))
}

fn tbr_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)\s*tbr").expect("valid tbr regex"))
}

fn stream_bitrate_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\d+)\s*kb/s").expect("valid stream bitrate regex"))
}

fn rotation_displaymatrix_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)displaymatrix:\s*rotation of\s*[+-]?(?:90|270)(?:\.\d+)?\s*degrees")
            .expect("valid displaymatrix rotation regex")
    })
}

fn rotation_tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\brotate\s*:\s*[+-]?(?:90|270)\b").expect("valid rotate tag regex")
    })
}

fn parse_duration_us(stderr: &str) -> Option<u64> {
    let caps = duration_regex().captures(stderr)?;
    let hours: u64 = caps.get(1)?.as_str().parse().ok()?;
    let mins: u64 = caps.get(2)?.as_str().parse().ok()?;
    let secs: u64 = caps.get(3)?.as_str().parse().ok()?;

    let frac_us: u64 = match caps.get(4) {
        Some(m) => {
            let raw = m.as_str();
            let mut padded = String::with_capacity(6);
            for ch in raw.chars().take(6) {
                padded.push(ch);
            }
            while padded.len() < 6 {
                padded.push('0');
            }
            padded.parse().unwrap_or(0)
        }
        None => 0,
    };

    let whole_secs = hours
        .saturating_mul(3600)
        .saturating_add(mins.saturating_mul(60))
        .saturating_add(secs);
    Some(whole_secs.saturating_mul(1_000_000).saturating_add(frac_us))
}

fn leading_spaces(line: &str) -> usize {
    line.chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .count()
}

fn select_primary_video_section(stderr: &str) -> Option<(&str, String)> {
    let lines: Vec<&str> = stderr.lines().collect();
    let mut fallback_idx = None;
    let mut primary_idx = None;

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("Stream #") && line.contains("Video:") {
            let lower = line.to_ascii_lowercase();
            if !lower.contains("(attached pic)") {
                primary_idx = Some(idx);
                break;
            }
            if fallback_idx.is_none() {
                fallback_idx = Some(idx);
            }
        }
    }

    let start_idx = primary_idx.or(fallback_idx)?;
    let video_line = lines[start_idx];
    let stream_indent = leading_spaces(video_line);
    let mut section = String::from(video_line);

    for line in &lines[start_idx + 1..] {
        let trimmed = line.trim_start();
        if !trimmed.is_empty()
            && (leading_spaces(line) <= stream_indent
                || trimmed.starts_with("Stream #")
                || trimmed.starts_with("Chapter #")
                || trimmed.starts_with("Program ")
                || trimmed.starts_with("Input #")
                || trimmed.starts_with("Output #"))
        {
            break;
        }
        section.push('\n');
        section.push_str(line);
    }

    Some((video_line, section))
}

fn parse_channels_from_audio_line(line: &str) -> Option<u32> {
    let lower = line.to_ascii_lowercase();
    if lower.contains("7.1") {
        return Some(8);
    }
    if lower.contains("5.1") {
        return Some(6);
    }
    if lower.contains("quad") {
        return Some(4);
    }
    if lower.contains("stereo") {
        return Some(2);
    }
    if lower.contains("mono") {
        return Some(1);
    }
    audio_channels_regex()
        .captures(line)
        .and_then(|caps| caps.get(1)?.as_str().parse::<u32>().ok())
}

fn parse_audio_info(stderr: &str) -> (Option<String>, u32, Option<u32>) {
    let mut primary_codec = None;
    let mut primary_channels = None;
    let mut count = 0u32;

    for line in stderr.lines() {
        if line.contains("Stream #") && line.contains("Audio:") {
            count = count.saturating_add(1);
            if primary_codec.is_none() {
                primary_codec = audio_codec_regex()
                    .captures(line)
                    .and_then(|caps| caps.get(1))
                    .map(|m| m.as_str().to_string());
                primary_channels = parse_channels_from_audio_line(line);
            }
        }
    }

    (primary_codec, count, primary_channels)
}

fn has_quarter_turn_rotation(video_section: &str) -> bool {
    rotation_displaymatrix_regex().is_match(video_section)
        || rotation_tag_regex().is_match(video_section)
}

/// Parses FFmpeg `-i` stderr output into structured `VideoMetadata` without needing `ffprobe`.
pub fn parse_ffmpeg_stderr(
    stderr: &str,
    path: &Path,
    file_size_bytes: u64,
) -> Result<VideoMetadata, AppError> {
    let duration_us = parse_duration_us(stderr)
        .filter(|&us| us > 0)
        .ok_or_else(|| AppError::ProbeFailed {
            message: String::from("无法从媒体文件提取有效时长，请确认文件未损坏且包含视频轨道"),
        })?;
    let duration_seconds = duration_us as f64 / 1_000_000.0;

    let (video_line, video_block) =
        select_primary_video_section(stderr).ok_or_else(|| AppError::ProbeFailed {
            message: String::from("未在该文件中检测到有效的视频流"),
        })?;

    let video_codec = video_codec_regex()
        .captures(video_line)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| AppError::ProbeFailed {
            message: String::from("无法识别视频编码格式"),
        })?;

    let (mut width, mut height) = resolution_regex()
        .captures(video_line)
        .and_then(|caps| {
            let w = caps.get(1)?.as_str().parse::<u32>().ok()?;
            let h = caps.get(2)?.as_str().parse::<u32>().ok()?;
            Some((w, h))
        })
        .filter(|&(w, h)| w > 0 && h > 0)
        .ok_or_else(|| AppError::ProbeFailed {
            message: String::from("无法解析视频分辨率"),
        })?;

    if has_quarter_turn_rotation(&video_block) {
        std::mem::swap(&mut width, &mut height);
    }

    let fps = fps_regex()
        .captures(video_line)
        .and_then(|caps| caps.get(1)?.as_str().parse::<f64>().ok())
        .or_else(|| {
            tbr_regex()
                .captures(video_line)
                .and_then(|caps| caps.get(1)?.as_str().parse::<f64>().ok())
        })
        .filter(|&v| v > 0.0 && v.is_finite())
        .unwrap_or(30.0);

    let bitrate_kbps = overall_bitrate_regex()
        .captures(stderr)
        .and_then(|caps| caps.get(1)?.as_str().parse::<u32>().ok())
        .or_else(|| {
            stream_bitrate_regex()
                .captures(video_line)
                .and_then(|caps| caps.get(1)?.as_str().parse::<u32>().ok())
        })
        .or_else(|| {
            if duration_seconds > 0.0 && file_size_bytes > 0 {
                let estimated =
                    ((file_size_bytes as f64 * 8.0) / duration_seconds / 1000.0).round();
                if estimated.is_finite() && estimated > 0.0 {
                    Some(estimated as u32)
                } else {
                    None
                }
            } else {
                None
            }
        });

    let (audio_codec, audio_stream_count, audio_channels) = parse_audio_info(stderr);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());

    Ok(VideoMetadata {
        path: path.to_string_lossy().into_owned(),
        file_name,
        file_size_bytes,
        duration_seconds,
        duration_us,
        width,
        height,
        fps,
        video_codec,
        audio_codec,
        audio_stream_count,
        audio_channels,
        bitrate_kbps,
    })
}

/// Executes `ffmpeg -hide_banner -i <input>` with cancellation support via `ProbeManager`.
pub async fn probe_video_file_cancellable(
    manager: &ProbeManager,
    task_id: Option<&str>,
    raw_path: &str,
) -> Result<VideoMetadata, AppError> {
    if let Some(id) = task_id {
        if manager.take_pre_cancelled(id) {
            return Err(AppError::TaskCancelled);
        }
    }

    let path = sidecar::validate_existing_file(raw_path)?;
    let file_size_bytes = std::fs::metadata(&path)?.len();

    let mut cmd = sidecar::build_tokio_ffmpeg_command()?;
    cmd.arg("-hide_banner")
        .arg("-i")
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|err| AppError::ProcessSpawn {
        message: format!("无法启动 FFmpeg 解析进程: {err}"),
    })?;

    let pid = child.id().ok_or_else(|| AppError::ProcessSpawn {
        message: String::from("未能获取 FFmpeg 解析子进程 PID"),
    })?;

    let stderr_pipe = child.stderr.take();
    let stderr_handle = tokio::spawn(async move {
        let mut buf = Vec::with_capacity(8192);
        if let Some(pipe) = stderr_pipe {
            let mut limited = pipe.take(64 * 1024);
            let _ = limited.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    let cancelled = Arc::new(AtomicBool::new(false));
    if let Some(id) = task_id {
        if !manager.register(id, pid, Arc::clone(&cancelled), cancel_tx) {
            let _ = child.start_kill();
            let _ = tokio::task::spawn_blocking(move || process_control::kill_process_by_pid(pid))
                .await;
            let _ = child.wait().await;
            let _ = stderr_handle.await;
            return Err(AppError::TaskCancelled);
        }
    }

    let wait_res = tokio::select! {
        biased;
        _ = &mut cancel_rx => Err(AppError::TaskCancelled),
        _ = tokio::time::sleep(Duration::from_secs(15)) => Err(AppError::ProbeFailed {
            message: String::from("解析视频信息超时（超过 15 秒）"),
        }),
        status_res = child.wait() => status_res.map_err(|err| AppError::ProbeFailed {
            message: format!("等待 FFmpeg 解析进程退出失败: {err}"),
        }),
    };

    if let Some(id) = task_id {
        manager.unregister(id);
    }

    match wait_res {
        Ok(_status) => {
            if cancelled.load(Ordering::SeqCst) {
                let _ = stderr_handle.await;
                return Err(AppError::TaskCancelled);
            }
            let stderr = stderr_handle.await.unwrap_or_default();
            parse_ffmpeg_stderr(&stderr, &path, file_size_bytes)
        }
        Err(err) => {
            let _ = child.start_kill();
            let _ = tokio::task::spawn_blocking(move || process_control::kill_process_by_pid(pid))
                .await;
            let _ = child.wait().await;
            let _ = stderr_handle.await;
            if cancelled.load(Ordering::SeqCst) {
                Err(AppError::TaskCancelled)
            } else {
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_1080p_mp4_stderr() {
        let stderr = r#"
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from '/Users/demo/sample.mp4':
  Metadata:
    major_brand     : isom
  Duration: 00:02:15.42, start: 0.000000, bitrate: 8420 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 8285 kb/s, 59.94 fps, 59.94 tbr, 60k tbn (default)
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 128 kb/s (default)
At least one output file must be specified
"#;

        let meta = parse_ffmpeg_stderr(stderr, Path::new("/Users/demo/sample.mp4"), 142_000_000)
            .expect("parse standard 1080p mp4");
        assert_eq!(meta.file_name, "sample.mp4");
        assert_eq!(meta.width, 1920);
        assert_eq!(meta.height, 1080);
        assert_eq!(meta.duration_us, 135_420_000);
        assert!((meta.duration_seconds - 135.42).abs() < 1e-6);
        assert!((meta.fps - 59.94).abs() < 1e-6);
        assert_eq!(meta.video_codec, "h264");
        assert_eq!(meta.audio_codec.as_deref(), Some("aac"));
        assert_eq!(meta.audio_stream_count, 1);
        assert_eq!(meta.audio_channels, Some(2));
        assert_eq!(meta.bitrate_kbps, Some(8420));
    }

    #[test]
    fn parses_rotated_4k_hevc_iphone_video_and_ignores_hex_tags() {
        let stderr = r#"
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'C:\Videos\测试 🎬\IMG_001.MOV':
  Duration: 00:00:18.5, start: 0.000000, bitrate: N/A
  Stream #0:0[0x1](und): Video: hevc (Main) (hvc1 / 0x31637668), yuv420p(tv, bt709), 3840x2160, 24100 kb/s, 30 fps, 30 tbr, 600 tbn (default)
    Side data:
      displaymatrix: rotation of -90.00 degrees
  Stream #0:1[0x2](und): Audio: aac (LC), 44100 Hz, stereo, fltp, 192 kb/s
"#;

        let meta = parse_ffmpeg_stderr(
            stderr,
            Path::new(r"C:\Videos\测试 🎬\IMG_001.MOV"),
            56_000_000,
        )
        .expect("parse rotated 4k hevc");
        assert_eq!(meta.width, 2160);
        assert_eq!(meta.height, 3840);
        assert_eq!(meta.duration_us, 18_500_000);
        assert_eq!(meta.video_codec, "hevc");
        assert_eq!(meta.bitrate_kbps, Some(24100));
    }

    #[test]
    fn parses_multi_audio_tracks_and_surround_channels() {
        let stderr = r#"
Input #0, matroska,webm, from '/tmp/movie.mkv':
  Duration: 00:01:00.00, start: 0.000000, bitrate: 5000 kb/s
  Stream #0:0: Video: h264, yuv420p, 1920x1080, 23.98 fps
  Stream #0:1(eng): Audio: ac3, 48000 Hz, 5.1(side), fltp, 448 kb/s
  Stream #0:2(chi): Audio: aac (LC), 48000 Hz, stereo, fltp, 192 kb/s
"#;

        let meta = parse_ffmpeg_stderr(stderr, Path::new("/tmp/movie.mkv"), 37_500_000)
            .expect("parse multi-track mkv");
        assert_eq!(meta.audio_stream_count, 2);
        assert_eq!(meta.audio_channels, Some(6));
        assert_eq!(meta.audio_codec.as_deref(), Some("ac3"));
    }

    #[test]
    fn parses_silent_webm_with_tbr_fallback_and_computed_bitrate() {
        let stderr = r#"
Input #0, matroska,webm, from '/tmp/clip.webm':
  Duration: 00:00:10.00, start: 0.000000, bitrate: N/A
  Stream #0:0: Video: vp9 (Profile 0), yuv420p(tv), 1280x720, 24 tbr, 1k tbn
"#;

        let meta = parse_ffmpeg_stderr(stderr, Path::new("/tmp/clip.webm"), 1_250_000)
            .expect("parse silent webm");
        assert_eq!(meta.width, 1280);
        assert_eq!(meta.height, 720);
        assert!((meta.fps - 24.0).abs() < 1e-6);
        assert_eq!(meta.audio_codec, None);
        assert_eq!(meta.audio_stream_count, 0);
        assert_eq!(meta.audio_channels, None);
        assert_eq!(meta.bitrate_kbps, Some(1000));
    }

    #[test]
    fn rejects_non_video_or_corrupted_stderr() {
        let stderr = "/tmp/broken.mp4: Invalid data found when processing input";
        let err = parse_ffmpeg_stderr(stderr, Path::new("/tmp/broken.mp4"), 1024)
            .expect_err("must fail on corrupted stderr");
        assert!(matches!(err, AppError::ProbeFailed { .. }));
    }

    #[test]
    fn ignores_rotation_metadata_on_cover_art_and_secondary_streams() {
        let stderr = r#"
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from '/tmp/cover_rotated.mp4':
  Duration: 00:00:30.00, start: 0.000000, bitrate: 6000 kb/s
  Stream #0:0[0x1](und): Video: h264 (High), yuv420p, 1920x1080, 5800 kb/s, 30 fps
  Stream #0:1[0x2](und): Audio: aac (LC), 48000 Hz, stereo, fltp, 128 kb/s
  Stream #0:2[0x0]: Video: mjpeg (Progressive), yuvj444p, 600x800, 90k tbn (attached pic)
    Metadata:
      rotate          : 90
    Side data:
      displaymatrix: rotation of -90.00 degrees
  Stream #0:3[0x3]: Video: h264, yuv420p, 640x480, 15 fps
    Metadata:
      rotate          : 270
"#;

        let meta = parse_ffmpeg_stderr(stderr, Path::new("/tmp/cover_rotated.mp4"), 22_500_000)
            .expect("parse mp4 with rotated attached cover");
        assert_eq!(meta.width, 1920);
        assert_eq!(meta.height, 1080);
    }

    #[test]
    fn detects_rotate_tag_on_primary_video_stream() {
        let stderr = r#"
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from '/tmp/portrait_tag.mp4':
  Duration: 00:00:12.00, start: 0.000000, bitrate: 4200 kb/s
  Stream #0:0[0x1](und): Video: h264 (Main), yuv420p, 1920x1080, 4000 kb/s, 30 fps
    Metadata:
      rotate          : 90
  Stream #0:1[0x2](und): Audio: aac (LC), 44100 Hz, stereo, fltp, 128 kb/s
"#;

        let meta = parse_ffmpeg_stderr(stderr, Path::new("/tmp/portrait_tag.mp4"), 6_300_000)
            .expect("parse portrait rotate tag on primary video stream");
        assert_eq!(meta.width, 1080);
        assert_eq!(meta.height, 1920);
    }
}
