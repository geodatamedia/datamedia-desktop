import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const destDir = path.join(root, "extraResources");
const ffmpegDest = path.join(destDir, "ffmpeg.exe");
const ffprobeDest = path.join(destDir, "ffprobe.exe");

if (fs.existsSync(ffmpegDest) && fs.existsSync(ffprobeDest)) {
  console.log("[setup-win-sidecars] ffmpeg.exe 与 ffprobe.exe 已存在，跳过");
  process.exit(0);
}

const zipUrl =
  process.env.FFMPEG_WIN_ZIP_URL ||
  "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-lgpl.zip";

function findFileRecursive(dir, targetName) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      const found = findFileRecursive(fullPath, targetName);
      if (found) return found;
    } else if (entry.isFile() && entry.name.toLowerCase() === targetName.toLowerCase()) {
      return fullPath;
    }
  }
  return null;
}

const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "dm-win-ffmpeg-"));
const zipPath = path.join(tempDir, "ffmpeg-win64-lgpl.zip");
const extractDir = path.join(tempDir, "extracted");

try {
  console.log(`[setup-win-sidecars] 正在下载 Windows LGPL FFmpeg: ${zipUrl}`);
  const response = await fetch(zipUrl, { redirect: "follow" });
  if (!response.ok) {
    throw new Error(`下载失败: HTTP ${response.status} ${response.statusText}`);
  }
  const buffer = Buffer.from(await response.arrayBuffer());
  fs.writeFileSync(zipPath, buffer);
  fs.mkdirSync(extractDir, { recursive: true });

  if (process.platform === "win32") {
    try {
      execFileSync("tar", ["-xf", zipPath, "-C", extractDir], { stdio: "inherit" });
    } catch {
      const escapedZip = zipPath.replace(/'/g, "''");
      const escapedDest = extractDir.replace(/'/g, "''");
      execFileSync(
        "powershell",
        [
          "-NoProfile",
          "-Command",
          `Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::ExtractToDirectory('${escapedZip}', '${escapedDest}')`,
        ],
        { stdio: "inherit" },
      );
    }
  } else {
    execFileSync("unzip", ["-o", zipPath, "-d", extractDir], { stdio: "inherit" });
  }

  fs.mkdirSync(destDir, { recursive: true });
  for (const [name, target] of [
    ["ffmpeg.exe", ffmpegDest],
    ["ffprobe.exe", ffprobeDest],
  ]) {
    const src = findFileRecursive(extractDir, name);
    if (!src) {
      throw new Error(`压缩包内未找到 ${name}`);
    }
    fs.copyFileSync(src, target);
    console.log(`[setup-win-sidecars] 已就绪: ${target}`);
  }
} finally {
  fs.rmSync(tempDir, { recursive: true, force: true });
}
