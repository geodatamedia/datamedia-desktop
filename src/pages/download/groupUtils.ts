import type { DownloadRow } from "../../api";

export type Filter = "all" | "downloading" | "completed" | "failed";
export type ViewMode = "grouped" | "flat";

export interface DramaGroup {
  key: string;
  title: string;
  isDrama: boolean;
  items: { row: DownloadRow; episodeNumber: number | null }[];
  latestAt: number;
}

export interface MergeTarget {
  drama: string;
  rows: DownloadRow[];
  episodeNumbers: number[];
  totalBytes: number;
}

export function parseEpisodeFilename(filename: string): { drama: string; episode: number } | null {
  const match = filename
    .trim()
    .match(/^(.+?)-第(\d+)集(?:-[^/\\]+?)?(?:\s*\(\d+\))?(?:\.[^.]+)?$/);
  if (!match) return null;
  const drama = match[1].trim();
  const episode = Number(match[2]);
  if (!drama || !Number.isFinite(episode)) return null;
  return { drama, episode };
}

export function groupDownloadRows(rows: DownloadRow[]): DramaGroup[] {
  const map = new Map<string, DramaGroup>();
  for (const row of rows) {
    const parsed = parseEpisodeFilename(row.filename);
    const key = parsed ? `drama:${parsed.drama}` : "__other__";
    const existing = map.get(key);
    if (existing) {
      existing.items.push({ row, episodeNumber: parsed?.episode ?? null });
      existing.latestAt = Math.max(existing.latestAt, row.createdAt);
    } else {
      map.set(key, {
        key,
        title: parsed ? parsed.drama : "其他下载",
        isDrama: parsed !== null,
        items: [{ row, episodeNumber: parsed?.episode ?? null }],
        latestAt: row.createdAt,
      });
    }
  }

  const list = Array.from(map.values());
  for (const group of list) {
    if (group.isDrama) {
      group.items.sort((a, b) => {
        const ea = a.episodeNumber ?? Number.MAX_SAFE_INTEGER;
        const eb = b.episodeNumber ?? Number.MAX_SAFE_INTEGER;
        if (ea !== eb) return ea - eb;
        return b.row.createdAt - a.row.createdAt;
      });
    }
  }
  list.sort((a, b) => {
    if (a.isDrama !== b.isDrama) return a.isDrama ? -1 : 1;
    return b.latestAt - a.latestAt;
  });
  return list;
}

export function summarizeEpisodes(numbers: number[]): string {
  if (!numbers.length) return "";
  if (numbers.length === 1) return `第 ${numbers[0]} 集`;
  const first = numbers[0];
  const last = numbers[numbers.length - 1];
  const contiguous = numbers.every((num, idx) => idx === 0 || num === numbers[idx - 1] + 1);
  if (contiguous) return `第 ${first} - ${last} 集（共 ${numbers.length} 集）`;
  const preview = numbers.slice(0, 6).join("、");
  return `第 ${preview}${numbers.length > 6 ? " 等" : ""}（共 ${numbers.length} 集）`;
}
