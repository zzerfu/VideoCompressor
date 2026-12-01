use std::collections::HashSet;
use std::process::Stdio;
use std::time::Duration;

use tokio::sync::RwLock;

use crate::error::AppError;
use crate::models::{EncoderKind, HardwareCapability, VideoCodecChoice};
use crate::sidecar;

/// Thread-safe cache of detected hardware and software encoder capabilities.
#[derive(Default)]
pub struct HardwareProbeCache {
    inner: RwLock<Option<HardwareCapability>>,
}

impl HardwareProbeCache {
    /// Returns cached hardware capability or runs a fresh detection pass.
    pub async fn get_or_probe(&self, force_refresh: bool) -> Result<HardwareCapability, AppError> {
        if !force_refresh {
            let guard = self.inner.read().await;
            if let Some(cached) = guard.as_ref() {
                return Ok(cached.clone());
            }
        }

        let detected = detect_hardware_capability().await?;
        let mut guard = self.inner.write().await;
        *guard = Some(detected.clone());
        Ok(detected)
    }
}

/// Maps `EncoderKind` to the exact FFmpeg `-c:v` encoder identifier.
pub fn encoder_ffmpeg_name(kind: EncoderKind) -> &'static str {
    match kind {
        EncoderKind::H264Videotoolbox => "h264_videotoolbox",
        EncoderKind::HevcVideotoolbox => "hevc_videotoolbox",
        EncoderKind::H264Nvenc => "h264_nvenc",
        EncoderKind::H264Qsv => "h264_qsv",
        EncoderKind::H264Amf => "h264_amf",
        EncoderKind::Libx264 => "libx264",
        EncoderKind::Libx265 => "libx265",
    }
}

/// Returns a human-readable label for summary formatting.
pub fn encoder_display_name(kind: EncoderKind) -> &'static str {
    match kind {
        EncoderKind::H264Videotoolbox => "Apple VideoToolbox (H.264)",
        EncoderKind::HevcVideotoolbox => "Apple VideoToolbox (HEVC)",
        EncoderKind::H264Nvenc => "NVIDIA NVENC (H.264)",
        EncoderKind::H264Qsv => "Intel QuickSync (H.264)",
        EncoderKind::H264Amf => "AMD AMF (H.264)",
        EncoderKind::Libx264 => "CPU 软件编码 (libx264)",
        EncoderKind::Libx265 => "CPU 软件编码 (libx265)",
    }
}

/// Returns `true` if the encoder relies on platform GPU/hardware acceleration.
pub fn is_hardware_encoder(kind: EncoderKind) -> bool {
    !matches!(kind, EncoderKind::Libx264 | EncoderKind::Libx265)
}

/// Returns the corresponding CPU software fallback encoder for the requested codec family.
pub fn software_fallback_for(codec: VideoCodecChoice) -> EncoderKind {
    match codec {
        VideoCodecChoice::H264 => EncoderKind::Libx264,
        VideoCodecChoice::Hevc => EncoderKind::Libx265,
    }
}

/// Chooses the optimal encoder given detected hardware capabilities and user preferences.
pub fn select_encoder(
    capability: &HardwareCapability,
    codec: VideoCodecChoice,
    prefer_hardware: bool,
) -> EncoderKind {
    if !prefer_hardware {
        return software_fallback_for(codec);
    }

    match codec {
        VideoCodecChoice::H264 => {
            if is_hardware_encoder(capability.preferred_h264) {
                capability.preferred_h264
            } else {
                EncoderKind::Libx264
            }
        }
        VideoCodecChoice::Hevc => match capability.preferred_hevc {
            Some(hevc) if is_hardware_encoder(hevc) => hevc,
            _ => EncoderKind::Libx265,
        },
    }
}

/// Parses video encoder identifiers from `ffmpeg -hide_banner -encoders` output.
pub fn parse_listed_encoders(stdout: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    for line in stdout.lines() {
        let trimmed = line.trim_start();
        let mut parts = trimmed.split_whitespace();
        if let (Some(flags), Some(name)) = (parts.next(), parts.next()) {
            if flags.len() == 6 && flags.starts_with('V') {
                set.insert(name.to_string());
            }
        }
    }
    set
}

fn platform_h264_candidates() -> &'static [EncoderKind] {
    #[cfg(target_os = "macos")]
    {
        &[EncoderKind::H264Videotoolbox]
    }
    #[cfg(target_os = "windows")]
    {
        &[
            EncoderKind::H264Nvenc,
            EncoderKind::H264Qsv,
            EncoderKind::H264Amf,
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        &[]
    }
}

fn platform_hevc_candidates() -> &'static [EncoderKind] {
    #[cfg(target_os = "macos")]
    {
        &[EncoderKind::HevcVideotoolbox]
    }
    #[cfg(not(target_os = "macos"))]
    {
        &[]
    }
}

async fn list_supported_encoders() -> Result<HashSet<String>, AppError> {
    let mut cmd = sidecar::build_tokio_ffmpeg_command()?;
    cmd.arg("-hide_banner")
        .arg("-encoders")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let output = tokio::time::timeout(Duration::from_secs(8), cmd.output())
        .await
        .map_err(|_| AppError::ProcessSpawn {
            message: String::from("枚举 FFmpeg 编码器超时"),
        })?
        .map_err(|err| AppError::ProcessSpawn {
            message: format!("无法启动 FFmpeg 枚举编码器: {err}"),
        })?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_listed_encoders(&stdout))
}

async fn probe_encoder_live(kind: EncoderKind) -> bool {
    let Ok(mut cmd) = sidecar::build_tokio_ffmpeg_command() else {
        return false;
    };

    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=256x256:d=0.05",
        "-frames:v",
        "1",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        encoder_ffmpeg_name(kind),
        "-f",
        "null",
        "-",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .kill_on_drop(true);

    match tokio::time::timeout(Duration::from_secs(4), cmd.status()).await {
        Ok(Ok(status)) => status.success(),
        _ => false,
    }
}

/// Runs a 2-step cross-platform hardware acceleration probe and falls back cleanly to software encoders.
pub async fn detect_hardware_capability() -> Result<HardwareCapability, AppError> {
    let listed = list_supported_encoders().await?;
    let mut available_encoders = Vec::new();

    let mut preferred_h264 = EncoderKind::Libx264;
    for &candidate in platform_h264_candidates() {
        let name = encoder_ffmpeg_name(candidate);
        if listed.contains(name) && probe_encoder_live(candidate).await {
            available_encoders.push(candidate);
            if preferred_h264 == EncoderKind::Libx264 {
                preferred_h264 = candidate;
            }
        }
    }

    let mut preferred_hevc = None;
    for &candidate in platform_hevc_candidates() {
        let name = encoder_ffmpeg_name(candidate);
        if listed.contains(name) && probe_encoder_live(candidate).await {
            available_encoders.push(candidate);
            if preferred_hevc.is_none() {
                preferred_hevc = Some(candidate);
            }
        }
    }

    if listed.contains("libx264") || !is_hardware_encoder(preferred_h264) {
        available_encoders.push(EncoderKind::Libx264);
    }
    if listed.contains("libx265") {
        available_encoders.push(EncoderKind::Libx265);
        if preferred_hevc.is_none() {
            preferred_hevc = Some(EncoderKind::Libx265);
        }
    }

    let using_software_fallback = !is_hardware_encoder(preferred_h264);
    let probe_summary = if using_software_fallback {
        String::from("未检测到可用的 GPU 硬编器，已自动就绪 CPU 软件编码 (libx264 / libx265)")
    } else {
        let hevc_note = preferred_hevc
            .map(|hevc| format!("，HEVC: {}", encoder_display_name(hevc)))
            .unwrap_or_default();
        format!(
            "已启用硬件加速：{}{hevc_note}",
            encoder_display_name(preferred_h264)
        )
    };

    Ok(HardwareCapability {
        preferred_h264,
        preferred_hevc,
        available_encoders,
        using_software_fallback,
        probe_summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_encoder_names_accurately() {
        assert_eq!(
            encoder_ffmpeg_name(EncoderKind::H264Videotoolbox),
            "h264_videotoolbox"
        );
        assert_eq!(
            encoder_ffmpeg_name(EncoderKind::HevcVideotoolbox),
            "hevc_videotoolbox"
        );
        assert_eq!(encoder_ffmpeg_name(EncoderKind::H264Nvenc), "h264_nvenc");
        assert_eq!(encoder_ffmpeg_name(EncoderKind::H264Qsv), "h264_qsv");
        assert_eq!(encoder_ffmpeg_name(EncoderKind::H264Amf), "h264_amf");
        assert_eq!(encoder_ffmpeg_name(EncoderKind::Libx264), "libx264");
        assert_eq!(encoder_ffmpeg_name(EncoderKind::Libx265), "libx265");
    }

    #[test]
    fn parses_ffmpeg_encoders_list() {
        let sample = r#"
Encoders:
 V..... = Video
 A..... = Audio
 ------
 V..... libx264              libx264 H.264 / AVC
 V....D h264_videotoolbox    VideoToolbox H.264 Encoder
 V....D h264_nvenc           NVIDIA NVENC H.264 encoder
 A....D aac                  AAC (Advanced Audio Coding)
"#;
        let parsed = parse_listed_encoders(sample);
        assert!(parsed.contains("libx264"));
        assert!(parsed.contains("h264_videotoolbox"));
        assert!(parsed.contains("h264_nvenc"));
        assert!(!parsed.contains("aac"));
    }

    #[test]
    fn select_encoder_honors_software_fallback_preference() {
        let cap = HardwareCapability {
            preferred_h264: EncoderKind::H264Nvenc,
            preferred_hevc: Some(EncoderKind::Libx265),
            available_encoders: vec![
                EncoderKind::H264Nvenc,
                EncoderKind::Libx264,
                EncoderKind::Libx265,
            ],
            using_software_fallback: false,
            probe_summary: String::new(),
        };

        assert_eq!(
            select_encoder(&cap, VideoCodecChoice::H264, true),
            EncoderKind::H264Nvenc
        );
        assert_eq!(
            select_encoder(&cap, VideoCodecChoice::H264, false),
            EncoderKind::Libx264
        );
        assert_eq!(
            select_encoder(&cap, VideoCodecChoice::Hevc, true),
            EncoderKind::Libx265
        );
    }
}
