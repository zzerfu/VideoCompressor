use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;

use crate::error::AppError;
use crate::models::VideoMetadata;
use crate::sidecar;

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

fn resolution_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r",\s*(\d{2,5})x(\d{2,5})(?:\s*\[|,|\s|$)")
            .expect("valid resolution regex")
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
    RE.get_or_init(|| Regex::new(r"(?i)\brotate\s*:\s*(?:90|270)\b").expect("valid rotate tag regex"))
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

fn select_primary_video_line(stderr: &str) -> Option<&str> {
    let mut fallback_line = None;
    for line in stderr.lines() {
        if line.contains("Stream #") && line.contains("Video:") {
            let lower = line.to_ascii_lowercase();
            if !lower.contains("(attached pic)") {
                return Some(line);
            }
            if fallback_line.is_none() {
                fallback_line = Some(line);
            }
        }
    }
    fallback_line
}

fn parse_audio_codec(stderr: &str) -> Option<String> {
    for line in stderr.lines() {
        if line.contains("Stream #") && line.contains("Audio:") {
            if let Some(caps) = audio_codec_regex().captures(line) {
                return caps.get(1).map(|m| m.as_str().to_string());
            }
        }
    }
    None
}

fn has_quarter_turn_rotation(stderr: &str) -> bool {
    rotation_displaymatrix_regex().is_match(stderr) || rotation_tag_regex().is_match(stderr)
}

/// Parses FFmpeg `-i` stderr output into structured `VideoMetadata` without needing `ffprobe`.
pub fn parse_ffmpeg_stderr(
    stderr: &str,
    path: &Path,
    file_size_bytes: u64,
) -> Result<VideoMetadata, AppError> {
    let duration_us = parse_duration_us(stderr).filter(|&us| us > 0).ok_or_else(|| {
        AppError::ProbeFailed {
            message: String::from("无法从媒体文件提取有效时长，请确认文件未损坏且包含视频轨道"),
        }
    })?;
    let duration_seconds = duration_us as f64 / 1_000_000.0;

    let video_line = select_primary_video_line(stderr).ok_or_else(|| AppError::ProbeFailed {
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

    if has_quarter_turn_rotation(stderr) {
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
                let estimated = ((file_size_bytes as f64 * 8.0) / duration_seconds / 1000.0).round();
                if estimated.is_finite() && estimated > 0.0 {
                    Some(estimated as u32)
                } else {
                    None
                }
            } else {
                None
            }
        });

    let audio_codec = parse_audio_codec(stderr);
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
        bitrate_kbps,
    })
}

/// Executes `ffmpeg -hide_banner -i <input>` and parses metadata from stderr.
pub async fn probe_video_file(raw_path: &str) -> Result<VideoMetadata, AppError> {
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

    let output = tokio::time::timeout(Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| AppError::ProbeFailed {
            message: String::from("解析视频信息超时（超过 15 秒）"),
        })?
        .map_err(|err| AppError::ProcessSpawn {
            message: format!("无法启动 FFmpeg 解析进程: {err}"),
        })?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_ffmpeg_stderr(&stderr, &path, file_size_bytes)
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
        assert_eq!(meta.bitrate_kbps, Some(1000));
    }

    #[test]
    fn rejects_non_video_or_corrupted_stderr() {
        let stderr = "/tmp/broken.mp4: Invalid data found when processing input";
        let err = parse_ffmpeg_stderr(stderr, Path::new("/tmp/broken.mp4"), 1024)
            .expect_err("must fail on corrupted stderr");
        assert!(matches!(err, AppError::ProbeFailed { .. }));
    }
}
