import { chmodSync, existsSync, statSync } from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const BINARIES_DIR = path.resolve(__dirname, "../src-tauri/binaries");

/**
 * 必须覆盖的目标三元组与对应的静态 FFmpeg Sidecar 文件名
 */
const REQUIRED_TARGETS = [
  {
    triple: "aarch64-apple-darwin",
    fileName: "ffmpeg-aarch64-apple-darwin",
    label: "macOS Apple Silicon (arm64)",
    unixExec: true,
  },
  {
    triple: "x86_64-apple-darwin",
    fileName: "ffmpeg-x86_64-apple-darwin",
    label: "macOS Intel (x86_64)",
    unixExec: true,
  },
  {
    triple: "x86_64-pc-windows-msvc",
    fileName: "ffmpeg-x86_64-pc-windows-msvc.exe",
    label: "Windows x64 (MSVC)",
    unixExec: false,
  },
];

function detectActiveTargetTriple() {
  const override = process.env.TAURI_ENV_TARGET_TRIPLE?.trim();
  if (override) {
    return override;
  }

  if (process.platform === "darwin") {
    return process.arch === "arm64"
      ? "aarch64-apple-darwin"
      : "x86_64-apple-darwin";
  }

  if (process.platform === "win32") {
    return "x86_64-pc-windows-msvc";
  }

  return `${process.arch}-unknown-${process.platform}`;
}

function formatSizeMb(bytes) {
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function inspectAndFixSidecars() {
  const args = new Set(process.argv.slice(2));
  const strictCurrent = args.has("--strict");
  const strictAll = args.has("--all");
  const activeTriple = detectActiveTargetTriple();
  const isWindowsHost = process.platform === "win32";

  console.log(`[sidecar-check] 二进制目录: ${BINARIES_DIR}`);
  console.log(`[sidecar-check] 当前宿主目标三元组: ${activeTriple}`);

  let activeReady = false;
  let allReady = true;

  for (const target of REQUIRED_TARGETS) {
    const filePath = path.join(BINARIES_DIR, target.fileName);
    const isActive = target.triple === activeTriple;
    const tag = isActive ? "[ACTIVE]" : "[CROSS ]";

    if (!existsSync(filePath)) {
      allReady = false;
      console.log(
        `  ${tag} ${target.triple.padEnd(24)} -> 缺失 (${target.fileName}) [${target.label}]`,
      );
      continue;
    }

    const stat = statSync(filePath);
    if (!stat.isFile() || stat.size === 0) {
      allReady = false;
      console.log(
        `  ${tag} ${target.triple.padEnd(24)} -> 无效/空文件 (${target.fileName})`,
      );
      continue;
    }

    let execStatus = target.unixExec ? "n/a" : "PE(.exe)";
    if (!isWindowsHost && target.unixExec) {
      const mode = stat.mode & 0o777;
      if ((mode & 0o111) !== 0o111) {
        const nextMode = mode | 0o755;
        chmodSync(filePath, nextMode);
        execStatus = `已自动修复权限 (${nextMode.toString(8)})`;
      } else {
        execStatus = `可执行 (${mode.toString(8)})`;
      }
    }

    if (isActive) {
      activeReady = true;
    }

    console.log(
      `  ${tag} ${target.triple.padEnd(24)} -> 就绪 (${formatSizeMb(stat.size)}, ${execStatus})`,
    );
  }

  if (strictAll && !allReady) {
    console.error(
      "\n[sidecar-check] 错误: 仍有跨平台 FFmpeg 静态二进制未放置。请参考 src-tauri/binaries/README.md。",
    );
    process.exit(1);
  }

  if (strictCurrent && !activeReady) {
    const activeEntry = REQUIRED_TARGETS.find((t) => t.triple === activeTriple);
    const expectedName = activeEntry
      ? activeEntry.fileName
      : `ffmpeg-${activeTriple}${isWindowsHost ? ".exe" : ""}`;
    console.error(
      `\n[sidecar-check] 错误: 当前目标平台 (${activeTriple}) 缺少静态 FFmpeg Sidecar:\n  请放置至: ${path.join(BINARIES_DIR, expectedName)}`,
    );
    process.exit(1);
  }

  if (!activeReady) {
    console.warn(
      "\n[sidecar-check] 提示: 当前平台尚未放置静态 ffmpeg 二进制；完成下载并放置前无法打包或执行本地转码。",
    );
  }
}

inspectAndFixSidecars();
