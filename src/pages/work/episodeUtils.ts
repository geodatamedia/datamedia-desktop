import type { DownloadRow, Episode } from "../../api";

export const EPISODE_CHUNK_SIZE = 50;

export interface EpisodeChunk {
  label: string;
  episodes: Episode[];
}

export function buildEpisodeChunks(episodes: Episode[]): EpisodeChunk[] {
  const list: EpisodeChunk[] = [];
  for (let i = 0; i < episodes.length; i += EPISODE_CHUNK_SIZE) {
    const slice = episodes.slice(i, i + EPISODE_CHUNK_SIZE);
    const first = slice[0]?.index ?? i + 1;
    const last = slice[slice.length - 1]?.index ?? i + slice.length;
    list.push({ label: `${first}-${last}`, episodes: slice });
  }
  return list;
}

export function isNumericEpisodeGrid(episodes: Episode[]): boolean {
  return episodes.every((ep) => /^第?\s*\d+\s*集?$/.test(ep.title.trim()) || ep.title.trim().length <= 6);
}

export function buildStatusByFilename(rows: DownloadRow[]): Map<string, DownloadRow["status"]> {
  const map = new Map<string, DownloadRow["status"]>();
  for (const row of rows) {
    if (!map.has(row.filename)) {
      map.set(row.filename, row.status);
    }
  }
  return map;
}

export function getEpisodeQueueStatus(
  statusByFilename: Map<string, DownloadRow["status"]>,
  dramaTitle: string,
  episodeIndex: number,
): "completed" | "active" | null {
  const exact = `${dramaTitle}-第${episodeIndex}集.mp4`;
  const prefixed = `${dramaTitle}-第${episodeIndex}集-`;
  let completed = false;
  let active = false;
  for (const [name, status] of statusByFilename) {
    if (name !== exact && !(name.startsWith(prefixed) && name.endsWith(".mp4"))) continue;
    if (status === "downloading" || status === "paused") active = true;
    else if (status === "completed") completed = true;
  }
  if (active) return "active";
  if (completed) return "completed";
  return null;
}
