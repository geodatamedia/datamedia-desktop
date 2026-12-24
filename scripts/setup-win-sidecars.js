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

async function resolveWinZipUrl() {
  const apiHeaders = {
    Accept: "application/vnd.github+json",
    "User-Agent": "datamedia-desktop-setup",
  };
  const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
  if (token) {
    apiHeaders.Authorization = `Bearer ${token}`;
  }

  try {
    const res = await fetch(
      "https://api.github.com/repos/FFmpeg-Builds/FFmpeg-Builds/releases/latest",
      { headers: apiHeaders, redirect: "follow" },
    );
    if (res.ok) {
      const release = await res.json();
      const assets = Array.isArray(release?.assets) ? release.assets : [];
      const match =
        assets.find((a) => /^ffmpeg-N-.*-win64-lgpl\.zip$/.test(a?.name || "")) ||
        assets.find((a) => /^ffmpeg-.*-win64-lgpl(?:-\d+\.\d+)?\.zip$/.test(a?.name || ""));
      if (match?.browser_download_url) {
        return match.browser_download_url;
      }
    }
  } catch (err) {
    console.warn(`[setup-win-sidecars] 查询 latest release 失败，将使用固定回退版本: ${err?.message || err}`);
  }

  return "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-24-14-01/ffmpeg-N-130659-g2e805fa820-win64-lgpl.zip";
}

const zipUrl = process.env.FFMPEG_WIN_ZIP_URL || (await resolveWinZipUrl());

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
