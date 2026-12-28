import type { ReactNode } from "react";

import type { TranscribeTaskRow } from "../../api";

export const SOURCE_META: Record<string, { label: string; color: string }> = {
  drama: { label: "短剧", color: "purple" },
  live: { label: "直播", color: "blue" },
  local: { label: "本地文件", color: "default" },
};

export const STATUS_META: Record<string, { label: string; color: string }> = {
  queued: { label: "排队中", color: "default" },
  preparing: { label: "提取声音", color: "processing" },
  uploading: { label: "上传中", color: "processing" },
  transcribing: { label: "识别中", color: "processing" },
  completed: { label: "已完成", color: "success" },
  failed: { label: "失败", color: "error" },
};

export interface TranscriptSegment {
  start?: number | null;
  end?: number | null;
  start_time?: number | string | null;
  end_time?: number | string | null;
  text?: string;
}

export function formatDateTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** 秒 → MM:SS；≥1 小时用 H:MM:SS */
export function formatAxisTime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds + 1e-6));
  const hrs = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

/** 兼容秒与毫秒（≥10000 视为毫秒） */
export function normalizeSec(raw: unknown): number | null {
  const value = Number(raw);
  if (!Number.isFinite(value) || value < 0) return null;
  if (value >= 10000) return value / 1000;
  return value;
}

export function formatSegmentTimestamp(seg: TranscriptSegment): string {
  const start = normalizeSec(seg.start ?? seg.start_time) ?? 0;
  const end = normalizeSec(seg.end ?? seg.end_time);
  if (end !== null && end > start) {
    return `${formatAxisTime(start)} - ${formatAxisTime(end)}`;
  }
  return formatAxisTime(start);
}

export function parseSegments(task: TranscribeTaskRow): TranscriptSegment[] {
  try {
    const arr = JSON.parse(task.segmentsJson || "[]");
    if (Array.isArray(arr)) {
      return arr.filter((item) => item && typeof item === "object" && String(item.text || "").trim());
    }
  } catch {
    // ignore malformed json
  }
  return [];
}

export function formatTranscriptForCopy(
  task: TranscribeTaskRow,
  segments: TranscriptSegment[],
  withTimestamps: boolean,
): string {
  if (withTimestamps && segments.length > 0) {
    return segments
      .map((seg) => `[${formatSegmentTimestamp(seg)}] ${String(seg.text || "").trim()}`)
      .join("\n");
  }
  return task.transcript;
}

function formatSrtTime(sec: number): string {
  const totalMs = Math.max(0, Math.round(sec * 1000));
  const ms = totalMs % 1000;
  const totalSec = Math.floor(totalMs / 1000);
  const s = totalSec % 60;
  const m = Math.floor(totalSec / 60) % 60;
  const h = Math.floor(totalSec / 3600);
  const pad = (n: number, w = 2) => String(n).padStart(w, "0");
  return `${pad(h)}:${pad(m)}:${pad(s)},${pad(ms, 3)}`;
}

export function buildSrt(task: TranscribeTaskRow): string {
  const segs = parseSegments(task);
  if (segs.length > 0) {
    return segs
      .map((seg, idx) => {
        const start = normalizeSec(seg.start ?? seg.start_time) ?? idx * 5;
        const end = normalizeSec(seg.end ?? seg.end_time) ?? start + 4;
        const text = String(seg.text ?? "").trim();
        return `${idx + 1}\n${formatSrtTime(start)} --> ${formatSrtTime(Math.max(end, start + 0.5))}\n${text}\n`;
      })
      .join("\n");
  }
  return task.transcript
    .split(/\r?\n/)
    .filter((l) => l.trim())
    .map((line, idx) => `${idx + 1}\n${formatSrtTime(idx * 5)} --> ${formatSrtTime((idx + 1) * 5)}\n${line}\n`)
    .join("\n");
}

export function highlightMatch(text: string, query: string): ReactNode {
  const q = query.trim();
  if (!q) return text;
  const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const parts = text.split(new RegExp(`(${escaped})`, "gi"));
  return parts.map((part, idx) =>
    part.toLowerCase() === q.toLowerCase() ? (
      <mark
        key={idx}
        style={{
          background: "rgba(250, 204, 21, 0.45)",
          color: "inherit",
          padding: "0 2px",
          borderRadius: 3,
        }}
      >
        {part}
      </mark>
    ) : (
      part
    ),
  );
}
