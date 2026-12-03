# FFmpeg 静态编译 Sidecar 二进制目录

本应用采用 **100% 纯本地离线运行（Air-gapped Ready）** 策略，运行时不会从网络下载任何组件，也不依赖系统全局 `PATH` 中的 FFmpeg。所有平台的静态编译 `ffmpeg` 二进制文件必须在打包前放置在本目录中。

> **极简包体积说明**：本应用**故意不打包 `ffprobe`**。媒体元信息（时长、分辨率、帧率、原始码率、编码格式）直接通过执行 `ffmpeg -i <input>` 并用正则解析 `stderr` 输出提取，可减少约一半的二进制体积。

## 必需文件清单（Target Triple 命名规范）

Tauri v2 `bundle.externalBin` 配置为 `["binaries/ffmpeg"]`，因此构建与打包时必须包含以下三种目标三元组（Target Triple）对应的静态编译二进制文件：

| 目标平台 | Target Triple | 本目录必需文件名 |
| --- | --- | --- |
| macOS Apple Silicon (M1–M4) | `aarch64-apple-darwin` | `ffmpeg-aarch64-apple-darwin` |
| macOS Intel (x86_64) | `x86_64-apple-darwin` | `ffmpeg-x86_64-apple-darwin` |
| Windows x64 | `x86_64-pc-windows-msvc` | `ffmpeg-x86_64-pc-windows-msvc.exe` |

## 推荐静态二进制来源（离线打包前下载放置）

- **macOS (`aarch64` / `x86_64`)**：从官方或可信静态构建源（如 `evermeet.cx/ffmpeg/` 或 `osxexperts.net` 或自建静态编译产物）获取无外部动态库依赖（或仅依赖系统内置框架如 `VideoToolbox`）的 `ffmpeg` 二进制，分别重命名为 `ffmpeg-aarch64-apple-darwin` 与 `ffmpeg-x86_64-apple-darwin`。
  - 如需支持 Apple Silicon / Intel 硬编，请确保构建包含 `h264_videotoolbox` / `hevc_videotoolbox`。
- **Windows (`x86_64-pc-windows-msvc`)**：从 `gyan.dev`（`release-essentials` 静态版本）或 `BtbN/FFmpeg-Builds`（`win64-gpl` 静态构建）解压 `bin/ffmpeg.exe`，重命名为 `ffmpeg-x86_64-pc-windows-msvc.exe`。

## macOS 权限与隔离属性设置（必做）

将 macOS 二进制放入本目录后，请务必授予可执行权限并移除浏览器下载附带的 Apple Quarantine 属性，否则 `tauri dev` / `tauri build` 或打包后的应用会被 Gatekeeper 拦截：

```bash
chmod +x src-tauri/binaries/ffmpeg-aarch64-apple-darwin src-tauri/binaries/ffmpeg-x86_64-apple-darwin
xattr -dr com.apple.quarantine src-tauri/binaries/ffmpeg-*
```

## 验证命令

```bash
# 检查各平台 sidecar 文件状态并自动修复 macOS/Unix 可执行权限
npm run check:sidecars

# 严格检查当前宿主机目标平台二进制是否已就位（注意：直接给 npm run check:sidecars 传 --strict 会被 npm 消费）
npm run check:sidecars:strict

# 严格检查全部 3 个平台二进制是否均已就位
npm run check:sidecars:all
```
