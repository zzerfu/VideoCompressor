use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::hardware::encoder_ffmpeg_name;
use crate::models::{
    CompressionOptions, CompressionPresetId, EncoderKind, EncodingPlanPreview, VideoMetadata,
};

/// Complete FFmpeg argument plan computed for a specific video and encoder.
#[derive(Debug, Clone)]
pub struct EncodingPlan {
    pub encoder: EncoderKind,
    pub pre_input_args: Vec<String>,
    pub post_input_args: Vec<String>,
    pub target_video_bitrate_kbps: Option<u32>,
    pub audio_bitrate_kbps: Option<u32>,
    pub output_width: u32,
    pub output_height: u32,
    pub estimated_size_mb: Option<f64>,
    pub summary: String,
}

impl EncodingPlan {
    /// Converts this plan into a frontend-safe preview DTO.
    pub fn to_preview(&self) -> EncodingPlanPreview {
        EncodingPlanPreview {
            encoder: self.encoder,
            target_video_bitrate_kbps: self.target_video_bitrate_kbps,
            audio_bitrate_kbps: self.audio_bitrate_kbps,
            output_width: self.output_width,
            output_height: self.output_height,
            estimated_size_mb: self.estimated_size_mb,
            summary: self.summary.clone(),
        }
    }
}

fn round_even(value: u32) -> u32 {
    (value / 2 * 2).max(2)
}

fn compute_output_dimensions(
    source_width: u32,
    source_height: u32,
    max_width: Option<u32>,
) -> (u32, u32) {
    let safe_src_w = source_width.max(2);
    let safe_src_h = source_height.max(2);

    let capped_w = max_width
        .map(|cap| cap.max(2).min(safe_src_w))
        .unwrap_or(safe_src_w);
    let output_width = round_even(capped_w);

    let scaled_h = if output_width < safe_src_w {
        ((safe_src_h as f64) * (output_width as f64 / safe_src_w as f64)).round() as u32
    } else {
        safe_src_h
    };
    let output_height = round_even(scaled_h);

    (output_width, output_height)
}

fn combine_max_width(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

fn push_hevc_tag_if_needed(args: &mut Vec<String>, encoder: EncoderKind) {
    if matches!(encoder, EncoderKind::Libx265 | EncoderKind::HevcVideotoolbox) {
        args.push(String::from("-tag:v"));
        args.push(String::from("hvc1"));
    }
}

fn push_quality_preset_args(
    args: &mut Vec<String>,
    preset: CompressionPresetId,
    encoder: EncoderKind,
) {
    match (preset, encoder) {
        (CompressionPresetId::Social, EncoderKind::Libx264) => {
            args.extend(["-preset", "medium", "-crf", "28"].map(String::from));
        }
        (CompressionPresetId::Social, EncoderKind::Libx265) => {
            args.extend(["-preset", "medium", "-crf", "30"].map(String::from));
        }
        (
            CompressionPresetId::Social,
            EncoderKind::H264Videotoolbox | EncoderKind::HevcVideotoolbox,
        ) => {
            args.extend(["-q:v", "52"].map(String::from));
        }
        (CompressionPresetId::Social, EncoderKind::H264Nvenc) => {
            args.extend(["-preset", "p4", "-rc", "vbr", "-cq", "31", "-b:v", "0"].map(String::from));
        }
        (CompressionPresetId::Social, EncoderKind::H264Qsv) => {
            args.extend(["-global_quality", "30"].map(String::from));
        }
        (CompressionPresetId::Social, EncoderKind::H264Amf) => {
            args.extend(["-rc", "cqp", "-qp_i", "30", "-qp_p", "30"].map(String::from));
        }

        (CompressionPresetId::Balanced, EncoderKind::Libx264) => {
            args.extend(["-preset", "medium", "-crf", "23"].map(String::from));
        }
        (CompressionPresetId::Balanced, EncoderKind::Libx265) => {
            args.extend(["-preset", "medium", "-crf", "25"].map(String::from));
        }
        (
            CompressionPresetId::Balanced,
            EncoderKind::H264Videotoolbox | EncoderKind::HevcVideotoolbox,
        ) => {
            args.extend(["-q:v", "65"].map(String::from));
        }
        (CompressionPresetId::Balanced, EncoderKind::H264Nvenc) => {
            args.extend(["-preset", "p4", "-rc", "vbr", "-cq", "25", "-b:v", "0"].map(String::from));
        }
        (CompressionPresetId::Balanced, EncoderKind::H264Qsv) => {
            args.extend(["-global_quality", "24"].map(String::from));
        }
        (CompressionPresetId::Balanced, EncoderKind::H264Amf) => {
            args.extend(["-rc", "cqp", "-qp_i", "24", "-qp_p", "24"].map(String::from));
        }

        (CompressionPresetId::Archive, EncoderKind::Libx264) => {
            args.extend(["-preset", "slow", "-crf", "18"].map(String::from));
        }
        (CompressionPresetId::Archive, EncoderKind::Libx265) => {
            args.extend(["-preset", "slow", "-crf", "20"].map(String::from));
        }
        (
            CompressionPresetId::Archive,
            EncoderKind::H264Videotoolbox | EncoderKind::HevcVideotoolbox,
        ) => {
            args.extend(["-q:v", "78"].map(String::from));
        }
        (CompressionPresetId::Archive, EncoderKind::H264Nvenc) => {
            args.extend(["-preset", "p5", "-rc", "vbr", "-cq", "19", "-b:v", "0"].map(String::from));
        }
        (CompressionPresetId::Archive, EncoderKind::H264Qsv) => {
            args.extend(["-global_quality", "18"].map(String::from));
        }
        (CompressionPresetId::Archive, EncoderKind::H264Amf) => {
            args.extend(["-rc", "cqp", "-qp_i", "18", "-qp_p", "18"].map(String::from));
        }

        (CompressionPresetId::TargetSize, _) => {}
    }

    push_hevc_tag_if_needed(args, encoder);
}

fn push_target_bitrate_args(
    args: &mut Vec<String>,
    encoder: EncoderKind,
    video_kbps: u32,
) {
    match encoder {
        EncoderKind::Libx264 | EncoderKind::Libx265 => {
            args.extend(["-preset", "medium"].map(String::from));
        }
        EncoderKind::H264Nvenc => {
            args.extend(["-preset", "p4"].map(String::from));
        }
        _ => {}
    }

    let maxrate_kbps = ((video_kbps as f64) * 1.45).round() as u32;
    let bufsize_kbps = video_kbps.saturating_mul(2);

    args.push(String::from("-b:v"));
    args.push(format!("{video_kbps}k"));
    args.push(String::from("-maxrate"));
    args.push(format!("{maxrate_kbps}k"));
    args.push(String::from("-bufsize"));
    args.push(format!("{bufsize_kbps}k"));

    push_hevc_tag_if_needed(args, encoder);
}

/// Builds a full FFmpeg argument plan for the given video metadata, compression options, and encoder.
pub fn build_encoding_plan(
    metadata: &VideoMetadata,
    options: &CompressionOptions,
    encoder: EncoderKind,
) -> EncodingPlan {
    let has_audio = metadata.audio_codec.is_some() && !options.strip_audio;
    let pre_input_args = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-y",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    let mut post_input_args = vec![String::from("-map"), String::from("0:v:0")];

    let (target_video_bitrate_kbps, audio_bitrate_kbps, effective_max_width, estimated_size_mb) =
        match options.preset {
            CompressionPresetId::TargetSize => {
                let target_mb = options.target_size_mb.unwrap_or(25.0).max(0.5);
                let duration_s = metadata.duration_seconds.max(1.0);
                let total_kbps =
                    (target_mb * 1024.0 * 1024.0 * 8.0 / 1000.0 * 0.96) / duration_s;

                let audio_kbps = if !has_audio {
                    0
                } else if total_kbps < 450.0 {
                    64
                } else if total_kbps < 1200.0 {
                    96
                } else {
                    128
                };

                let video_kbps = (total_kbps - audio_kbps as f64).max(150.0).round() as u32;
                let auto_cap = if video_kbps < 650 {
                    Some(854)
                } else if video_kbps < 1600 {
                    Some(1280)
                } else if video_kbps < 4000 {
                    Some(1920)
                } else {
                    None
                };

                let combined_cap = combine_max_width(auto_cap, options.max_width);
                let audio_opt = if has_audio { Some(audio_kbps) } else { None };
                let estimated =
                    ((video_kbps + audio_kbps) as f64 * 1000.0 / 8.0 * duration_s)
                        / (1024.0 * 1024.0);

                (Some(video_kbps), audio_opt, combined_cap, Some(estimated))
            }
            CompressionPresetId::Social => {
                let cap = combine_max_width(Some(1920), options.max_width);
                (None, has_audio.then_some(96), cap, None)
            }
            CompressionPresetId::Balanced => {
                (None, has_audio.then_some(128), options.max_width, None)
            }
            CompressionPresetId::Archive => {
                (None, has_audio.then_some(192), options.max_width, None)
            }
        };

    let (output_width, output_height) =
        compute_output_dimensions(metadata.width, metadata.height, effective_max_width);
    let downscale_requested = effective_max_width.is_some_and(|cap| cap < metadata.width);

    if downscale_requested && output_width < metadata.width {
        post_input_args.push(String::from("-vf"));
        post_input_args.push(format!("scale={output_width}:-2:flags=lanczos"));
    } else if metadata.width % 2 != 0 || metadata.height % 2 != 0 {
        post_input_args.push(String::from("-vf"));
        post_input_args.push(String::from("scale=trunc(iw/2)*2:trunc(ih/2)*2"));
    }

    post_input_args.push(String::from("-c:v"));
    post_input_args.push(String::from(encoder_ffmpeg_name(encoder)));
    post_input_args.push(String::from("-pix_fmt"));
    post_input_args.push(String::from("yuv420p"));

    if let Some(video_kbps) = target_video_bitrate_kbps {
        push_target_bitrate_args(&mut post_input_args, encoder, video_kbps);
    } else {
        push_quality_preset_args(&mut post_input_args, options.preset, encoder);
    }

    if let Some(audio_kbps) = audio_bitrate_kbps {
        post_input_args.extend([
            String::from("-map"),
            String::from("0:a:0?"),
            String::from("-c:a"),
            String::from("aac"),
            String::from("-b:a"),
            format!("{audio_kbps}k"),
            String::from("-ac"),
            String::from("2"),
        ]);
    } else {
        post_input_args.push(String::from("-an"));
    }

    post_input_args.extend([String::from("-movflags"), String::from("+faststart")]);

    let summary = match target_video_bitrate_kbps {
        Some(kbps) => format!(
            "目标体积反推：{}x{} · 视频码率 {} kbps{} · 编码器 {}",
            output_width,
            output_height,
            kbps,
            audio_bitrate_kbps
                .map(|a| format!(" · 音频 {a} kbps"))
                .unwrap_or_else(|| String::from(" · 静音")),
            encoder_ffmpeg_name(encoder),
        ),
        None => format!(
            "输出规格：{}x{} · 编码器 {}{}",
            output_width,
            output_height,
            encoder_ffmpeg_name(encoder),
            audio_bitrate_kbps
                .map(|a| format!(" · AAC {a} kbps"))
                .unwrap_or_else(|| String::from(" · 无音频")),
        ),
    };

    EncodingPlan {
        encoder,
        pre_input_args,
        post_input_args,
        target_video_bitrate_kbps,
        audio_bitrate_kbps,
        output_width,
        output_height,
        estimated_size_mb,
        summary,
    }
}

/// Computes non-colliding final output path and an ASCII atomic temp path in the target directory.
pub fn resolve_output_and_temp_paths(
    input_path: &Path,
    output_dir: Option<&str>,
) -> Result<(PathBuf, PathBuf), AppError> {
    let target_dir = match output_dir {
        Some(raw_dir) if !raw_dir.trim().is_empty() => {
            if raw_dir.contains('\0') {
                return Err(AppError::InvalidPath {
                    path: raw_dir.to_string(),
                    reason: String::from("输出目录路径包含非法字符"),
                });
            }
            let dir = PathBuf::from(raw_dir);
            if !dir.is_dir() {
                return Err(AppError::InvalidPath {
                    path: raw_dir.to_string(),
                    reason: String::from("自定义输出目录不存在或不是目录"),
                });
            }
            dir
        }
        _ => input_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .ok_or_else(|| AppError::InvalidPath {
                path: input_path.display().to_string(),
                reason: String::from("无法确定输入文件所在目录"),
            })?,
    };

    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| String::from("video"));

    let mut final_output = target_dir.join(format!("{stem}_compressed.mp4"));
    let mut suffix = 2u32;
    while final_output.exists() || final_output == input_path {
        final_output = target_dir.join(format!("{stem}_compressed_{suffix}.mp4"));
        suffix = suffix.saturating_add(1);
    }

    let temp_name = format!(".vc_tmp_{}.mp4", uuid::Uuid::new_v4().simple());
    let temp_path = target_dir.join(temp_name);

    Ok((final_output, temp_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::VideoCodecChoice;

    fn sample_metadata(width: u32, height: u32, duration_seconds: f64) -> VideoMetadata {
        VideoMetadata {
            path: String::from("/tmp/sample.mp4"),
            file_name: String::from("sample.mp4"),
            file_size_bytes: 100_000_000,
            duration_seconds,
            duration_us: (duration_seconds * 1_000_000.0) as u64,
            width,
            height,
            fps: 30.0,
            video_codec: String::from("h264"),
            audio_codec: Some(String::from("aac")),
            bitrate_kbps: Some(8000),
        }
    }

    #[test]
    fn target_size_computes_bitrate_and_downscales_when_needed() {
        let meta = sample_metadata(3840, 2160, 120.0);
        let opts = CompressionOptions {
            preset: CompressionPresetId::TargetSize,
            codec: VideoCodecChoice::H264,
            target_size_mb: Some(15.0),
            max_width: None,
            prefer_hardware: true,
            output_dir: None,
            strip_audio: false,
        };

        let plan = build_encoding_plan(&meta, &opts, EncoderKind::Libx264);
        assert!(plan.pre_input_args.contains(&String::from("-progress")));
        assert!(plan.pre_input_args.contains(&String::from("pipe:1")));
        assert!(plan.pre_input_args.contains(&String::from("-nostats")));
        assert_eq!(plan.audio_bitrate_kbps, Some(96));
        assert!(plan.target_video_bitrate_kbps.unwrap_or(0) < 1200);
        assert_eq!(plan.output_width, 1280);
        assert_eq!(plan.output_height, 720);
        assert!(plan
            .post_input_args
            .contains(&String::from("scale=1280:-2:flags=lanczos")));
    }

    #[test]
    fn rounds_odd_source_dimensions_even_without_downscaling() {
        let meta = sample_metadata(1919, 1079, 20.0);
        let opts = CompressionOptions {
            preset: CompressionPresetId::Balanced,
            codec: VideoCodecChoice::Hevc,
            target_size_mb: None,
            max_width: None,
            prefer_hardware: false,
            output_dir: None,
            strip_audio: true,
        };

        let plan = build_encoding_plan(&meta, &opts, EncoderKind::Libx265);
        assert_eq!(plan.output_width, 1918);
        assert_eq!(plan.output_height, 1078);
        assert!(plan
            .post_input_args
            .contains(&String::from("scale=trunc(iw/2)*2:trunc(ih/2)*2")));
        assert!(plan.post_input_args.contains(&String::from("-an")));
        assert!(plan.post_input_args.contains(&String::from("hvc1")));
    }

    #[test]
    fn resolves_non_colliding_output_and_temp_paths_with_unicode() {
        let unique = uuid::Uuid::new_v4();
        let dir = std::env::temp_dir().join(format!("vc_preset_{unique}_中文 🎬"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let input = dir.join("我的视频 2026 🚀.mov");
        std::fs::write(&input, b"src").expect("write source");
        let existing_out = dir.join("我的视频 2026 🚀_compressed.mp4");
        std::fs::write(&existing_out, b"out").expect("write existing compressed");

        let (final_out, temp_out) =
            resolve_output_and_temp_paths(&input, None).expect("resolve paths");
        assert_eq!(
            final_out.file_name().and_then(|s| s.to_str()),
            Some("我的视频 2026 🚀_compressed_2.mp4")
        );
        assert!(temp_out
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.starts_with(".vc_tmp_") && n.ends_with(".mp4")));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
