import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const targetArg = (
  process.argv[2] ||
  process.env.DATAMEDIA_LINUX_ARCH ||
  process.arch
).toLowerCase();

let arches;
if (["x64", "x86_64", "amd64"].includes(targetArg)) {
  arches = ["x64"];
} else if (["arm64", "aarch64"].includes(targetArg)) {
  arches = ["arm64"];
} else if (targetArg === "all") {
  arches = ["x64", "arm64"];
} else {
  console.error("用法: node scripts/setup-linux-sidecars.js [x64|arm64|all]");
  process.exit(1);
}

function findFileRecursive(dir, targetName) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      const found = findFileRecursive(fullPath, targetName);
      if (found) return found;
    } else if (entry.isFile() && entry.name === targetName) {
      return fullPath;
    }
  }
  return null;
}

async function resolveLinuxTarUrl(btbnArch) {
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
      const nightlyRe = new RegExp(`^ffmpeg-N-.*-${btbnArch}-lgpl\\.tar\\.xz$`);
      const anyLgplRe = new RegExp(`^ffmpeg-.*-${btbnArch}-lgpl(?:-\\d+\\.\\d+)?\\.tar\\.xz$`);
      const match =
        assets.find((a) => nightlyRe.test(a?.name || "")) ||
        assets.find((a) => anyLgplRe.test(a?.name || ""));
      if (match?.browser_download_url) {
        return match.browser_download_url;
      }
    }
  } catch (err) {
    console.warn(`[setup-linux-sidecars] 查询 latest release 失败，将使用固定回退版本: ${err?.message || err}`);
  }

  return `https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-24-14-01/ffmpeg-N-130659-g2e805fa820-${btbnArch}-lgpl.tar.xz`;
}

async function setupArch(arch) {
  const destDir = path.join(root, "extraResources", "linux", arch);
  const ffmpegDest = path.join(destDir, "ffmpeg");
  const ffprobeDest = path.join(destDir, "ffprobe");

  if (fs.existsSync(ffmpegDest) && fs.existsSync(ffprobeDest)) {
    console.log(`[setup-linux-sidecars] linux/${arch} ffmpeg 与 ffprobe 已存在，跳过`);
    return;
  }

  const btbnArch = arch === "arm64" ? "linuxarm64" : "linux64";
  const tarUrl =
    (arches.length === 1 && process.env.FFMPEG_LINUX_TAR_URL) ||
    (await resolveLinuxTarUrl(btbnArch));

  const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), `dm-linux-ffmpeg-${arch}-`));
  const tarPath = path.join(tempDir, `ffmpeg-${btbnArch}-lgpl.tar.xz`);
  const extractDir = path.join(tempDir, "extracted");

  try {
    console.log(`[setup-linux-sidecars] 正在下载 Linux (${arch}) LGPL FFmpeg: ${tarUrl}`);
    const response = await fetch(tarUrl, { redirect: "follow" });
    if (!response.ok) {
      throw new Error(`下载失败: HTTP ${response.status} ${response.statusText}`);
    }
    const buffer = Buffer.from(await response.arrayBuffer());
    fs.writeFileSync(tarPath, buffer);
    fs.mkdirSync(extractDir, { recursive: true });

    execFileSync("tar", ["-xJf", tarPath, "-C", extractDir], { stdio: "inherit" });

    fs.mkdirSync(destDir, { recursive: true });
    for (const [name, target] of [
      ["ffmpeg", ffmpegDest],
      ["ffprobe", ffprobeDest],
    ]) {
      const src = findFileRecursive(extractDir, name);
      if (!src) {
        throw new Error(`压缩包内未找到 ${name}`);
      }
      fs.copyFileSync(src, target);
      fs.chmodSync(target, 0o755);
      console.log(`[setup-linux-sidecars] 已就绪: ${target}`);
    }
  } finally {
    fs.rmSync(tempDir, { recursive: true, force: true });
  }
}

for (const arch of arches) {
  await setupArch(arch);
}
