import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

// Tauri v2 在 dev 编译阶段也会校验 tauri.conf.json 中 bundle.resources 声明的路径是否存在。
// 开发态实际从 extraResources/ 读取 sidecar，无需复制数百 MB 二进制，确保占位目录存在即可。
fs.mkdirSync(path.join(root, "build", "bundle-resources", "active"), { recursive: true });

if (process.platform === "darwin") {
  const arch = process.arch === "arm64" ? "arm64" : "x64";
  const dir = path.join(root, "extraResources", "darwin", arch);
  const ffmpeg = path.join(dir, "ffmpeg");
  const ffprobe = path.join(dir, "ffprobe");

  if (!fs.existsSync(ffmpeg) || !fs.existsSync(ffprobe)) {
    console.log(`[ensure-dev-sidecars] 检测到缺少 macOS (${arch}) ffmpeg/ffprobe，正在自动初始化...`);
    execFileSync("bash", [path.join(root, "scripts", "setup-mac-sidecars.sh"), arch], {
      cwd: root,
      stdio: "inherit",
    });
  }
} else if (process.platform === "win32") {
  const ffmpeg = path.join(root, "extraResources", "ffmpeg.exe");
  const ffprobe = path.join(root, "extraResources", "ffprobe.exe");

  if (!fs.existsSync(ffmpeg) || !fs.existsSync(ffprobe)) {
    console.log("[ensure-dev-sidecars] 检测到缺少 Windows ffmpeg.exe/ffprobe.exe，正在自动初始化...");
    execFileSync(process.execPath, [path.join(root, "scripts", "setup-win-sidecars.js")], {
      cwd: root,
      stdio: "inherit",
    });
  }
} else if (process.platform === "linux") {
  const arch = process.arch === "arm64" ? "arm64" : "x64";
  const dir = path.join(root, "extraResources", "linux", arch);
  const ffmpeg = path.join(dir, "ffmpeg");
  const ffprobe = path.join(dir, "ffprobe");

  if (!fs.existsSync(ffmpeg) || !fs.existsSync(ffprobe)) {
    console.log(`[ensure-dev-sidecars] 检测到缺少 Linux (${arch}) ffmpeg/ffprobe，正在自动初始化...`);
    execFileSync(process.execPath, [path.join(root, "scripts", "setup-linux-sidecars.js"), arch], {
      cwd: root,
      stdio: "inherit",
    });
  }
}
