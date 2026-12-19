import fs from "node:fs";
import path from "node:path";

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (!arg.startsWith("--")) continue;
    const key = arg.slice(2);
    const val = argv[i + 1];
    if (val !== undefined && !val.startsWith("--")) {
      out[key] = val;
      i += 1;
    } else {
      out[key] = "true";
    }
  }
  return out;
}

function classifyPlatformKeys(filename) {
  const lower = filename.toLowerCase();
  if (lower.endsWith(".app.tar.gz")) {
    if (lower.includes("aarch64") || lower.includes("arm64")) {
      return ["darwin-aarch64", "darwin-aarch64-app"];
    }
    if (lower.includes("x64") || lower.includes("x86_64") || lower.includes("amd64")) {
      return ["darwin-x86_64", "darwin-x86_64-app"];
    }
  }
  if (lower.endsWith("-setup.exe") || lower.endsWith(".nsis.zip")) {
    return ["windows-x86_64", "windows-x86_64-nsis"];
  }
  if (lower.endsWith(".msi") || lower.endsWith(".msi.zip")) {
    return ["windows-x86_64-msi", "windows-x86_64"];
  }
  if (lower.endsWith(".deb")) {
    return ["linux-x86_64", "linux-x86_64-deb"];
  }
  if (lower.endsWith(".appimage") || lower.endsWith(".appimage.tar.gz")) {
    return ["linux-x86_64", "linux-x86_64-appimage"];
  }
  return [];
}

export function buildLatestManifest({ assetsDir, repo, tag, notes, pubDate }) {
  const cleanTag = String(tag || "").trim();
  const version = cleanTag.replace(/^v/i, "");
  if (!version) {
    throw new Error("Missing --tag (e.g. v0.1.0)");
  }
  const cleanRepo = String(repo || "").trim().replace(/^\/+|\/+$/g, "");
  if (!cleanRepo || !cleanRepo.includes("/")) {
    throw new Error("Missing --repo (e.g. geodatamedia/datamedia-desktop)");
  }

  const entries = fs.readdirSync(assetsDir, { withFileTypes: true });
  const fileSet = new Set(entries.filter((e) => e.isFile()).map((e) => e.name));
  const platforms = {};

  for (const filename of Array.from(fileSet).sort()) {
    if (filename.endsWith(".sig")) continue;
    const sigName = `${filename}.sig`;
    if (!fileSet.has(sigName)) continue;

    const keys = classifyPlatformKeys(filename);
    if (keys.length === 0) continue;

    const signature = fs.readFileSync(path.join(assetsDir, sigName), "utf8").trim();
    if (!signature) {
      throw new Error(`Signature file is empty: ${sigName}`);
    }
    const url = `https://github.com/${cleanRepo}/releases/download/${encodeURIComponent(cleanTag)}/${encodeURIComponent(filename)}`;
    for (const key of keys) {
      if (!platforms[key]) {
        platforms[key] = { signature, url };
      }
    }
  }

  if (Object.keys(platforms).length === 0) {
    throw new Error(`No signed updater artifacts (*.sig) found in ${assetsDir}`);
  }

  return {
    version,
    notes: String(notes || "").trim() || `DataMedia Desktop ${cleanTag}`,
    pub_date: pubDate || new Date().toISOString(),
    platforms,
  };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const args = parseArgs(process.argv.slice(2));
  const assetsDir = args["assets-dir"] || "release-assets";
  const outFile = args.out || path.join(assetsDir, "latest.json");
  const manifest = buildLatestManifest({
    assetsDir,
    repo: args.repo || process.env.GITHUB_REPOSITORY,
    tag: args.tag || process.env.GITHUB_REF_NAME,
    notes: args.notes || process.env.RELEASE_NOTES || "",
  });
  fs.writeFileSync(outFile, JSON.stringify(manifest, null, 2) + "\n", "utf8");
  console.log(`[generate-latest-json] wrote ${outFile} with platforms:`, Object.keys(manifest.platforms).join(", "));
}
