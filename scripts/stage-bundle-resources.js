import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const source = path.join(root, "extraResources");
const activeDest = path.join(root, "build", "bundle-resources", "active");

fs.rmSync(activeDest, { recursive: true, force: true });
fs.mkdirSync(activeDest, { recursive: true });

if (process.platform === "win32") {
  if (!fs.existsSync(path.join(source, "ffmpeg.exe")) || !fs.existsSync(path.join(source, "ffprobe.exe"))) {
    console.log("[stage-bundle] 缺少 win32 ffmpeg.exe/ffprobe.exe，正在自动初始化...");
    execFileSync(process.execPath, [path.join(root, "scripts", "setup-win-sidecars.js")], {
      cwd: root,
      stdio: "inherit",
    });
  }
  for (const name of ["ffmpeg.exe", "ffprobe.exe"]) {
    const from = path.join(source, name);
    if (!fs.existsSync(from)) {
      console.error(`[stage-bundle] 缺少 ${from}`);
      process.exit(1);
    }
    fs.copyFileSync(from, path.join(activeDest, name));
  }
  console.log(`[stage-bundle] win32 -> ${activeDest}`);
} else if (process.platform === "darwin") {
  const rawArch = process.env.DATAMEDIA_MAC_ARCH || process.arch;
  const arch = rawArch === "arm64" || rawArch === "aarch64" ? "arm64" : "x64";
  const darwinSrc = path.join(source, "darwin", arch);

  if (!fs.existsSync(path.join(darwinSrc, "ffmpeg")) || !fs.existsSync(path.join(darwinSrc, "ffprobe"))) {
    console.log(`[stage-bundle] 缺少 darwin/${arch} ffmpeg/ffprobe，正在自动初始化...`);
    execFileSync("bash", [path.join(root, "scripts", "setup-mac-sidecars.sh"), arch], {
      cwd: root,
      stdio: "inherit",
    });
  }

  const darwinDest = path.join(activeDest, "darwin", arch);
  fs.mkdirSync(darwinDest, { recursive: true });
  for (const name of ["ffmpeg", "ffprobe"]) {
    const from = path.join(darwinSrc, name);
    if (!fs.existsSync(from)) {
      console.error(`[stage-bundle] 缺少 ${from}`);
      process.exit(1);
    }
    const to = path.join(darwinDest, name);
    fs.copyFileSync(from, to);
    fs.chmodSync(to, 0o755);
  }
  console.log(`[stage-bundle] darwin/${arch} -> ${darwinDest}`);
} else if (process.platform === "linux") {
  const rawArch = process.env.DATAMEDIA_LINUX_ARCH || process.arch;
  const arch = rawArch === "arm64" || rawArch === "aarch64" ? "arm64" : "x64";
  const linuxSrc = path.join(source, "linux", arch);

  if (!fs.existsSync(path.join(linuxSrc, "ffmpeg")) || !fs.existsSync(path.join(linuxSrc, "ffprobe"))) {
    console.log(`[stage-bundle] 缺少 linux/${arch} ffmpeg/ffprobe，正在自动初始化...`);
    execFileSync(process.execPath, [path.join(root, "scripts", "setup-linux-sidecars.js"), arch], {
      cwd: root,
      stdio: "inherit",
    });
  }

  const linuxDest = path.join(activeDest, "linux", arch);
  fs.mkdirSync(linuxDest, { recursive: true });
  for (const name of ["ffmpeg", "ffprobe"]) {
    const from = path.join(linuxSrc, name);
    if (!fs.existsSync(from)) {
      console.error(`[stage-bundle] 缺少 ${from}`);
      process.exit(1);
    }
    const to = path.join(linuxDest, name);
    fs.copyFileSync(from, to);
    fs.chmodSync(to, 0o755);
  }
  console.log(`[stage-bundle] linux/${arch} -> ${linuxDest}`);
} else {
  console.log(`[stage-bundle] ${process.platform}: 跳过内置二进制暂存，使用系统 PATH`);
}
