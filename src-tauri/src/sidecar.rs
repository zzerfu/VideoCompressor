use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::models::{SidecarStatus, SidecarTargetEntry};

/// Windows creation flag (`CREATE_NO_WINDOW`) to prevent flashing a CMD console window.
#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// All target triples supported by this cross-platform desktop build.
pub const REQUIRED_TARGETS: [(&str, &str); 3] = [
    ("aarch64-apple-darwin", "ffmpeg-aarch64-apple-darwin"),
    ("x86_64-apple-darwin", "ffmpeg-x86_64-apple-darwin"),
    (
        "x86_64-pc-windows-msvc",
        "ffmpeg-x86_64-pc-windows-msvc.exe",
    ),
];

/// Returns the active compile-time Rust target triple.
pub fn current_target_triple() -> &'static str {
    if let Some(triple) = option_env!("TARGET_TRIPLE") {
        if !triple.is_empty() && triple != "unknown" {
            return triple;
        }
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "aarch64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu"
    }
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64"),
    )))]
    {
        "unknown"
    }
}

/// Computes the expected sidecar binary filename for a given Rust target triple.
pub fn expected_binary_name_for_triple(triple: &str) -> String {
    if triple.contains("windows") {
        format!("ffmpeg-{triple}.exe")
    } else {
        format!("ffmpeg-{triple}")
    }
}

/// Returns the filename Tauri uses when placing the bundled sidecar next to the app binary.
fn bundled_sidecar_filename(triple: &str) -> &'static str {
    if triple.contains("windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

fn is_file_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }

    #[cfg(not(unix))]
    {
        true
    }
}

fn collect_candidate_paths(triple: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let bundled_name = bundled_sidecar_filename(triple);
    let triple_name = expected_binary_name_for_triple(triple);

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(exe_dir.join(bundled_name));
            candidates.push(exe_dir.join(&triple_name));
        }
    }

    if cfg!(debug_assertions) {
        candidates.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("binaries")
                .join(&triple_name),
        );
    }

    candidates
}

/// Resolves the bundled static FFmpeg sidecar path without touching system PATH or network.
pub fn resolve_ffmpeg_path() -> Result<PathBuf, AppError> {
    let triple = current_target_triple();
    let candidates = collect_candidate_paths(triple);
    let mut searched = Vec::with_capacity(candidates.len());

    for candidate in candidates {
        searched.push(candidate.display().to_string());
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if meta.is_file() && meta.len() > 0 {
                if !is_file_executable(&candidate) {
                    return Err(AppError::SidecarNotExecutable {
                        path: candidate.display().to_string(),
                    });
                }
                return Ok(candidate);
            }
        }
    }

    Err(AppError::SidecarMissing {
        target_triple: triple.to_string(),
        searched,
    })
}

/// Creates a `std::process::Command` pointing to the bundled FFmpeg sidecar.
/// On Windows, applies `CREATE_NO_WINDOW` (`0x08000000`) to suppress CMD console popups.
pub fn build_std_ffmpeg_command() -> Result<std::process::Command, AppError> {
    let ffmpeg_path = resolve_ffmpeg_path()?;
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(ffmpeg_path);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    Ok(cmd)
}

/// Creates a `tokio::process::Command` inheriting the Windows `CREATE_NO_WINDOW` flag.
pub fn build_tokio_ffmpeg_command() -> Result<tokio::process::Command, AppError> {
    let std_cmd = build_std_ffmpeg_command()?;
    Ok(tokio::process::Command::from(std_cmd))
}

/// Validates a user-provided filesystem path safely across Windows backslashes, spaces, CJK, and Emoji.
pub fn validate_existing_file(raw_path: &str) -> Result<PathBuf, AppError> {
    if raw_path.trim().is_empty() {
        return Err(AppError::InvalidPath {
            path: raw_path.to_string(),
            reason: String::from("路径不能为空"),
        });
    }

    if raw_path.contains('\0') {
        return Err(AppError::InvalidPath {
            path: raw_path.to_string(),
            reason: String::from("路径包含非法的 NUL 字符"),
        });
    }

    let path = PathBuf::from(raw_path);
    if !path.exists() {
        return Err(AppError::InvalidPath {
            path: raw_path.to_string(),
            reason: String::from("文件不存在或已被移动"),
        });
    }

    if !path.is_file() {
        return Err(AppError::InvalidPath {
            path: raw_path.to_string(),
            reason: String::from("目标路径不是有效文件"),
        });
    }

    Ok(path)
}

fn inspect_target_entry(
    triple: &str,
    file_name: &str,
    active_triple: &str,
    dev_binaries_dir: Option<&Path>,
    bundled_resolved: Option<&Path>,
) -> SidecarTargetEntry {
    let is_active = triple == active_triple;
    let relative_path = format!("src-tauri/binaries/{file_name}");

    let candidate = dev_binaries_dir
        .map(|dir| dir.join(file_name))
        .filter(|path| path.is_file())
        .or_else(|| {
            if is_active {
                bundled_resolved.map(Path::to_path_buf)
            } else {
                None
            }
        });

    let (present, executable, size_bytes) = match candidate {
        Some(path) => match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() && meta.len() > 0 => {
                let exec = if triple.contains("windows") {
                    true
                } else {
                    is_file_executable(&path)
                };
                (true, exec, Some(meta.len()))
            }
            _ => (false, false, None),
        },
        None => (false, false, None),
    };

    SidecarTargetEntry {
        target_triple: triple.to_string(),
        file_name: file_name.to_string(),
        relative_path,
        present,
        executable,
        size_bytes,
        is_active_target: is_active,
    }
}

/// Inspects active sidecar readiness and cross-platform binary presence for the UI.
pub fn inspect_sidecar_status() -> SidecarStatus {
    let active_triple = current_target_triple();
    let dev_binaries_dir = if cfg!(debug_assertions) {
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"))
    } else {
        None
    };

    let resolved = resolve_ffmpeg_path();
    let resolved_path_buf = resolved.as_ref().ok().map(PathBuf::as_path);

    let targets = REQUIRED_TARGETS
        .iter()
        .map(|(triple, file_name)| {
            inspect_target_entry(
                triple,
                file_name,
                active_triple,
                dev_binaries_dir.as_deref(),
                resolved_path_buf,
            )
        })
        .collect();

    let (ready, resolved_path, message) = match resolved {
        Ok(path) => (
            true,
            Some(path.display().to_string()),
            format!("FFmpeg Sidecar 已就绪 ({active_triple})"),
        ),
        Err(err) => (false, None, err.to_string()),
    };

    SidecarStatus {
        ready,
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        target_triple: active_triple.to_string(),
        resolved_path,
        targets,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_triple_binary_naming_covers_macos_and_windows() {
        assert_eq!(
            expected_binary_name_for_triple("aarch64-apple-darwin"),
            "ffmpeg-aarch64-apple-darwin"
        );
        assert_eq!(
            expected_binary_name_for_triple("x86_64-apple-darwin"),
            "ffmpeg-x86_64-apple-darwin"
        );
        assert_eq!(
            expected_binary_name_for_triple("x86_64-pc-windows-msvc"),
            "ffmpeg-x86_64-pc-windows-msvc.exe"
        );
    }

    #[test]
    fn rejects_empty_and_nul_byte_paths() {
        assert!(matches!(
            validate_existing_file(""),
            Err(AppError::InvalidPath { .. })
        ));
        assert!(matches!(
            validate_existing_file("   "),
            Err(AppError::InvalidPath { .. })
        ));
        assert!(matches!(
            validate_existing_file("/tmp/demo\0video.mp4"),
            Err(AppError::InvalidPath { .. })
        ));
    }

    #[test]
    fn accepts_unicode_spaces_and_emoji_file_paths() {
        let unique = uuid::Uuid::new_v4();
        let dir = std::env::temp_dir().join(format!("vc_test_{unique}_中文 🎬"));
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let file = dir.join("测试 视频 2026 🚀.mp4");
        std::fs::write(&file, b"demo").expect("write temp test file");

        let raw = file.to_string_lossy().into_owned();
        let validated = validate_existing_file(&raw).expect("validate unicode emoji path");
        assert_eq!(validated, file);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
