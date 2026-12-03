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
    pub audio_note: Option<String>,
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
            audio_note: self.audio_note.clone(),
        }
    }
}

const MIN_TARGET_VIDEO_KBPS: u32 = 150;
const MAX_TARGET_VIDEO_KBPS: u32 = 50_000;

fn round_even(value: u32) -> u32 {
    (value / 2 * 2).max(2)
}

fn compute_output_dimensions(
    source_width: u32,
    source_height: u32,
    max_long_edge: Option<u32>,
) -> (u32, u32) {
    let safe_src_w = source_width.max(2);
    let safe_src_h = source_height.max(2);
    let long_edge = safe_src_w.max(safe_src_h);

    if let Some(cap) = max_long_edge.map(|c| c.max(2)).filter(|&c| c < long_edge) {
        let capped_long = round_even(cap);
        if safe_src_w >= safe_src_h {
            let scaled_h =
                ((safe_src_h as f64) * (capped_long as f64 / safe_src_w as f64)).round() as u32;
            (capped_long, round_even(scaled_h))
        } else {
            let scaled_w =
                ((safe_src_w as f64) * (capped_long as f64 / safe_src_h as f64)).round() as u32;
            (round_even(scaled_w), capped_long)
        }
    } else {
        (round_even(safe_src_w), round_even(safe_src_h))
    }
}

fn combine_max_long_edge(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

fn push_hevc_tag_if_needed(args: &mut Vec<String>, encoder: EncoderKind) {
    if matches!(
        encoder,
        EncoderKind::Libx265 | EncoderKind::HevcVideotoolbox
    ) {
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
            args.extend(
                ["-preset", "p4", "-rc", "vbr", "-cq", "31", "-b:v", "0"].map(String::from),
            );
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
            args.extend(
                ["-preset", "p4", "-rc", "vbr", "-cq", "25", "-b:v", "0"].map(String::from),
            );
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
            args.extend(
                ["-preset", "p5", "-rc", "vbr", "-cq", "19", "-b:v", "0"].map(String::from),
            );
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

fn push_target_bitrate_args(args: &mut Vec<String>, encoder: EncoderKind, video_kbps: u32) {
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

fn build_audio_note(
    options: &CompressionOptions,
    known_tracks: u32,
    channels: Option<u32>,
) -> Option<String> {
    if options.strip_audio {
        return Some(String::from(
            "已勾选移除音轨（-an），输出视频将不含任何声音",
        ));
    }

    let mut notes = Vec::new();
    if known_tracks == 0 {
        notes.push(String::from(
            "未探测到音轨；转码仍保留安全可选映射 (-map 0:a:0?) 防止漏解析误静音",
        ));
    } else if known_tracks > 1 {
        if options.keep_all_audio_tracks {
            notes.push(format!("检测到 {known_tracks} 条音轨，将全部保留转码"));
        } else {
            notes.push(format!(
                "检测到 {known_tracks} 条音轨，当前仅保留首条主音轨（可在右侧开启保留全部音轨）"
            ));
        }
    }

    if let Some(ch) = channels {
        if ch > 2 && options.downmix_stereo {
            notes.push(format!("检测到 {ch} 声道音频，将下混为立体声 (-ac 2)"));
        }
    }

    if notes.is_empty() {
        None
    } else {
        Some(notes.join("；"))
    }
}

/// Builds a full FFmpeg argument plan for the given video metadata, compression options, and encoder.
pub fn build_encoding_plan(
    metadata: &VideoMetadata,
    options: &CompressionOptions,
    encoder: EncoderKind,
) -> EncodingPlan {
    let known_tracks = metadata
        .audio_stream_count
        .max(u32::from(metadata.audio_codec.is_some()));
    let has_known_audio = known_tracks > 0 && !options.strip_audio;
    let budgeted_tracks = if options.strip_audio || known_tracks == 0 {
        0
    } else if options.keep_all_audio_tracks {
        known_tracks
    } else {
        1
    };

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

    let (
        target_video_bitrate_kbps,
        audio_encode_kbps,
        effective_max_edge,
        estimated_size_mb,
        capped_reason,
    ) = match options.preset {
        CompressionPresetId::TargetSize => {
            let target_mb = options.target_size_mb.unwrap_or(25.0).max(0.5);
            let duration_s = metadata.duration_seconds.max(0.5);
            let total_kbps = (target_mb * 1024.0 * 1024.0 * 8.0 / 1000.0 * 0.96) / duration_s;

            let per_track_kbps: u32 = if budgeted_tracks == 0 {
                0
            } else if total_kbps < 450.0 {
                64
            } else if total_kbps < 1200.0 {
                96
            } else {
                128
            };
            let total_audio_kbps = per_track_kbps.saturating_mul(budgeted_tracks);
            let raw_video_kbps = (total_kbps - total_audio_kbps as f64)
                .max(MIN_TARGET_VIDEO_KBPS as f64)
                .round() as u32;

            let source_total_kbps = metadata.bitrate_kbps.filter(|&b| b > 0).or_else(|| {
                if metadata.duration_seconds > 0.0 && metadata.file_size_bytes > 0 {
                    let est = ((metadata.file_size_bytes as f64 * 8.0)
                        / metadata.duration_seconds
                        / 1000.0)
                        .round();
                    if est.is_finite() && est > 0.0 {
                        Some(est as u32)
                    } else {
                        None
                    }
                } else {
                    None
                }
            });
            let source_video_cap = source_total_kbps.map(|src| {
                src.saturating_sub(total_audio_kbps)
                    .max(MIN_TARGET_VIDEO_KBPS)
            });
            let upper_bound = source_video_cap
                .map(|c| c.min(MAX_TARGET_VIDEO_KBPS))
                .unwrap_or(MAX_TARGET_VIDEO_KBPS);
            let capped_reason = if raw_video_kbps > upper_bound {
                if source_video_cap.is_some_and(|c| c <= MAX_TARGET_VIDEO_KBPS) {
                    Some("已按源码率上限封顶，防止体积膨胀")
                } else {
                    Some("已按安全码率上限封顶，防止体积膨胀")
                }
            } else {
                None
            };
            let video_kbps = raw_video_kbps.min(upper_bound);

            let auto_cap = if video_kbps < 650 {
                Some(854)
            } else if video_kbps < 1600 {
                Some(1280)
            } else if video_kbps < 4000 {
                Some(1920)
            } else {
                None
            };

            let combined_cap = combine_max_long_edge(auto_cap, options.max_width);
            let encode_kbps = if options.strip_audio {
                None
            } else {
                Some(if per_track_kbps > 0 {
                    per_track_kbps
                } else {
                    96
                })
            };
            let estimated = ((video_kbps + total_audio_kbps) as f64 * 1000.0 / 8.0
                * metadata.duration_seconds.max(0.1))
                / (1024.0 * 1024.0);

            (
                Some(video_kbps),
                encode_kbps,
                combined_cap,
                Some(estimated),
                capped_reason,
            )
        }
        CompressionPresetId::Social => {
            let cap = combine_max_long_edge(Some(1920), options.max_width);
            (None, (!options.strip_audio).then_some(96), cap, None, None)
        }
        CompressionPresetId::Balanced => (
            None,
            (!options.strip_audio).then_some(128),
            options.max_width,
            None,
            None,
        ),
        CompressionPresetId::Archive => (
            None,
            (!options.strip_audio).then_some(192),
            options.max_width,
            None,
            None,
        ),
    };

    let (output_width, output_height) =
        compute_output_dimensions(metadata.width, metadata.height, effective_max_edge);
    let source_long_edge = metadata.width.max(metadata.height);
    let downscale_requested = effective_max_edge.is_some_and(|cap| cap < source_long_edge);

    if downscale_requested && (output_width < metadata.width || output_height < metadata.height) {
        post_input_args.push(String::from("-vf"));
        let scale_expr = if metadata.width >= metadata.height {
            format!("scale={output_width}:-2:flags=lanczos")
        } else {
            format!("scale=-2:{output_height}:flags=lanczos")
        };
        post_input_args.push(scale_expr);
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

    if let Some(audio_kbps) = audio_encode_kbps {
        let map_spec = if options.keep_all_audio_tracks {
            "0:a?"
        } else {
            "0:a:0?"
        };
        post_input_args.extend([
            String::from("-map"),
            String::from(map_spec),
            String::from("-c:a"),
            String::from("aac"),
            String::from("-b:a"),
            format!("{audio_kbps}k"),
        ]);
        if options.downmix_stereo {
            post_input_args.extend([String::from("-ac"), String::from("2")]);
        }
    } else {
        post_input_args.push(String::from("-an"));
    }

    post_input_args.extend([String::from("-movflags"), String::from("+faststart")]);

    let reported_audio_kbps = if has_known_audio {
        audio_encode_kbps
    } else {
        None
    };

    let summary = match target_video_bitrate_kbps {
        Some(kbps) => format!(
            "目标体积反推：{}x{} · 视频码率 {} kbps{} · 编码器 {}{}",
            output_width,
            output_height,
            kbps,
            reported_audio_kbps
                .map(|a| format!(" · 音频 {a} kbps"))
                .unwrap_or_else(|| {
                    if options.strip_audio {
                        String::from(" · 静音")
                    } else {
                        String::from(" · 无探测音轨(可选保留)")
                    }
                }),
            encoder_ffmpeg_name(encoder),
            capped_reason
                .map(|note| format!(" · {note}"))
                .unwrap_or_default(),
        ),
        None => format!(
            "输出规格：{}x{} · 编码器 {}{}",
            output_width,
            output_height,
            encoder_ffmpeg_name(encoder),
            reported_audio_kbps
                .map(|a| format!(" · AAC {a} kbps"))
                .unwrap_or_else(|| {
                    if options.strip_audio {
                        String::from(" · 已移除音频")
                    } else {
                        String::from(" · 音频可选直通/转码")
                    }
                }),
        ),
    };

    let audio_note = build_audio_note(options, known_tracks, metadata.audio_channels);

    EncodingPlan {
        encoder,
        pre_input_args,
        post_input_args,
        target_video_bitrate_kbps,
        audio_bitrate_kbps: reported_audio_kbps,
        output_width,
        output_height,
        estimated_size_mb,
        summary,
        audio_note,
    }
}

/// Resolves a unique non-colliding `*_compressed[_N].mp4` output path inside `target_dir`.
pub fn resolve_non_colliding_output_path(input_path: &Path, target_dir: &Path) -> PathBuf {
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
    final_output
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

    let final_output = resolve_non_colliding_output_path(input_path, &target_dir);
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
            audio_stream_count: 1,
            audio_channels: Some(2),
            bitrate_kbps: Some(8000),
        }
    }

    fn default_options(preset: CompressionPresetId) -> CompressionOptions {
        CompressionOptions {
            preset,
            codec: VideoCodecChoice::H264,
            target_size_mb: None,
            max_width: None,
            prefer_hardware: true,
            output_dir: None,
            strip_audio: false,
            keep_all_audio_tracks: false,
            downmix_stereo: true,
        }
    }

    #[test]
    fn target_size_computes_bitrate_and_downscales_when_needed() {
        let meta = sample_metadata(3840, 2160, 120.0);
        let mut opts = default_options(CompressionPresetId::TargetSize);
        opts.target_size_mb = Some(15.0);

        let plan = build_encoding_plan(&meta, &opts, EncoderKind::Libx264);
        assert!(plan.pre_input_args.contains(&String::from("-progress")));
        assert!(plan.pre_input_args.contains(&String::from("pipe:1")));
        assert!(plan.pre_input_args.contains(&String::from("-nostats")));
        assert_eq!(plan.audio_bitrate_kbps, Some(96));
        assert!(plan.target_video_bitrate_kbps.unwrap_or(0) < 1200);
        assert_eq!(plan.output_width, 1280);
        assert_eq!(plan.output_height, 720);
        assert!(
            plan.post_input_args
                .contains(&String::from("scale=1280:-2:flags=lanczos"))
        );
    }

    #[test]
    fn rounds_odd_source_dimensions_even_without_downscaling() {
        let meta = sample_metadata(1919, 1079, 20.0);
        let mut opts = default_options(CompressionPresetId::Balanced);
        opts.codec = VideoCodecChoice::Hevc;
        opts.prefer_hardware = false;
        opts.strip_audio = true;

        let plan = build_encoding_plan(&meta, &opts, EncoderKind::Libx265);
        assert_eq!(plan.output_width, 1918);
        assert_eq!(plan.output_height, 1078);
        assert!(
            plan.post_input_args
                .contains(&String::from("scale=trunc(iw/2)*2:trunc(ih/2)*2"))
        );
        assert!(plan.post_input_args.contains(&String::from("-an")));
        assert!(plan.post_input_args.contains(&String::from("hvc1")));
    }

    #[test]
    fn preserves_optional_audio_mapping_and_supports_multitrack_policy() {
        let mut unprobed_audio = sample_metadata(1920, 1080, 30.0);
        unprobed_audio.audio_codec = None;
        unprobed_audio.audio_stream_count = 0;
        unprobed_audio.audio_channels = None;

        let opts = default_options(CompressionPresetId::Balanced);
        let safe_plan = build_encoding_plan(&unprobed_audio, &opts, EncoderKind::Libx264);
        assert!(!safe_plan.post_input_args.contains(&String::from("-an")));
        assert!(safe_plan.post_input_args.contains(&String::from("0:a:0?")));

        let mut multi_audio = sample_metadata(1920, 1080, 30.0);
        multi_audio.audio_stream_count = 2;
        multi_audio.audio_channels = Some(6);
        let mut multi_opts = default_options(CompressionPresetId::Balanced);
        multi_opts.keep_all_audio_tracks = true;
        multi_opts.downmix_stereo = false;

        let multi_plan = build_encoding_plan(&multi_audio, &multi_opts, EncoderKind::Libx264);
        assert!(multi_plan.post_input_args.contains(&String::from("0:a?")));
        assert!(!multi_plan.post_input_args.contains(&String::from("-ac")));
        assert!(
            multi_plan
                .audio_note
                .as_deref()
                .is_some_and(|n| n.contains("2 条音轨"))
        );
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
        assert!(
            temp_out
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with(".vc_tmp_") && n.ends_with(".mp4"))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downscales_portrait_video_by_long_edge_for_720p_and_480p() {
        let meta = sample_metadata(1080, 1920, 30.0);

        let mut opts_720p = default_options(CompressionPresetId::Balanced);
        opts_720p.max_width = Some(1280);
        let plan_720p = build_encoding_plan(&meta, &opts_720p, EncoderKind::Libx264);
        assert_eq!(plan_720p.output_width, 720);
        assert_eq!(plan_720p.output_height, 1280);
        assert!(
            plan_720p
                .post_input_args
                .contains(&String::from("scale=-2:1280:flags=lanczos"))
        );

        let mut opts_480p = default_options(CompressionPresetId::Balanced);
        opts_480p.max_width = Some(854);
        let plan_480p = build_encoding_plan(&meta, &opts_480p, EncoderKind::Libx264);
        assert_eq!(plan_480p.output_width, 480);
        assert_eq!(plan_480p.output_height, 854);
        assert!(
            plan_480p
                .post_input_args
                .contains(&String::from("scale=-2:854:flags=lanczos"))
        );

        let mut opts_1080p = default_options(CompressionPresetId::Balanced);
        opts_1080p.max_width = Some(1920);
        let plan_1080p = build_encoding_plan(&meta, &opts_1080p, EncoderKind::Libx264);
        assert_eq!(plan_1080p.output_width, 1080);
        assert_eq!(plan_1080p.output_height, 1920);
        assert!(!plan_1080p.post_input_args.contains(&String::from("-vf")));
    }

    #[test]
    fn target_size_auto_downscales_portrait_4k_video() {
        let meta = sample_metadata(2160, 3840, 120.0);
        let mut opts = default_options(CompressionPresetId::TargetSize);
        opts.target_size_mb = Some(15.0);

        let plan = build_encoding_plan(&meta, &opts, EncoderKind::Libx264);
        assert_eq!(plan.output_width, 720);
        assert_eq!(plan.output_height, 1280);
        assert!(
            plan.post_input_args
                .contains(&String::from("scale=-2:1280:flags=lanczos"))
        );
    }

    #[test]
    fn target_size_caps_bitrate_at_source_bitrate_and_absolute_ceiling() {
        let mut short_known = sample_metadata(1920, 1080, 2.0);
        short_known.file_size_bytes = 2_000_000;
        short_known.bitrate_kbps = Some(8000);

        let mut opts = default_options(CompressionPresetId::TargetSize);
        opts.target_size_mb = Some(100.0);

        let capped_by_source = build_encoding_plan(&short_known, &opts, EncoderKind::Libx264);
        assert_eq!(capped_by_source.target_video_bitrate_kbps, Some(7872));
        assert!(capped_by_source.estimated_size_mb.unwrap_or(99.0) < 3.0);
        assert!(capped_by_source.summary.contains("封顶"));

        let mut short_unknown = sample_metadata(1920, 1080, 2.0);
        short_unknown.file_size_bytes = 0;
        short_unknown.bitrate_kbps = None;

        let capped_by_ceiling = build_encoding_plan(&short_unknown, &opts, EncoderKind::Libx264);
        assert_eq!(
            capped_by_ceiling.target_video_bitrate_kbps,
            Some(MAX_TARGET_VIDEO_KBPS)
        );
        assert!(capped_by_ceiling.summary.contains("封顶"));
    }
}
