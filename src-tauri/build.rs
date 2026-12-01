use std::path::Path;

#[cfg(unix)]
fn ensure_unix_sidecar_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if !metadata.is_file() {
        return;
    }

    let mut permissions = metadata.permissions();
    let mode = permissions.mode();
    if (mode & 0o111) != 0o111 {
        permissions.set_mode(mode | 0o755);
        if let Err(err) = std::fs::set_permissions(path, permissions) {
            println!(
                "cargo:warning=无法为 macOS/Unix Sidecar {} 自动设置可执行权限: {}",
                path.display(),
                err
            );
        } else {
            println!(
                "cargo:warning=已为 Sidecar {} 自动补全可执行权限 (chmod +x)",
                path.display()
            );
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=binaries");

    let target = std::env::var("TARGET").unwrap_or_else(|_| String::from("unknown"));
    println!("cargo:rustc-env=TARGET_TRIPLE={target}");

    #[cfg(unix)]
    {
        for mac_binary in [
            "binaries/ffmpeg-aarch64-apple-darwin",
            "binaries/ffmpeg-x86_64-apple-darwin",
        ] {
            let path = Path::new(mac_binary);
            if path.is_file() {
                ensure_unix_sidecar_executable(path);
            }
        }
    }

    let expected_binary = if target.contains("windows") {
        format!("binaries/ffmpeg-{target}.exe")
    } else {
        format!("binaries/ffmpeg-{target}")
    };

    let active_path = Path::new(&expected_binary);
    match std::fs::metadata(active_path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => {}
        _ => {
            println!(
                "cargo:warning=缺少当前目标平台 ({target}) 的静态 FFmpeg Sidecar: src-tauri/{expected_binary}。请参考 src-tauri/binaries/README.md 放置对应二进制后再打包。"
            );
        }
    }

    tauri_build::build()
}
