export const STATUS_META: Record<string, { label: string; color: string }> = {
  live: { label: "直播中", color: "success" },
  connecting: { label: "连接中", color: "processing" },
  polling: { label: "等待开播", color: "blue" },
  offline: { label: "未开播", color: "default" },
  error: { label: "重连中", color: "warning" },
  idle: { label: "已停止", color: "default" },
};

export const QUALITY_META: Record<string, string> = {
  origin: "原画",
  hd: "高清",
  sd: "标清",
  ld: "流畅",
};

export const PLATFORM_META: Record<string, { label: string; color: string }> = {
  douyin: { label: "抖音", color: "default" },
  // bilibili: { label: "B站", color: "magenta" },
  // kuaishou: { label: "快手", color: "orange" },
  // huya: { label: "虎牙", color: "gold" },
  // xiaohongshu: { label: "小红书", color: "red" },
  // tiktok: { label: "TikTok", color: "cyan" },
};

export type AddPresetKey = "monitor_only" | "record_video" | "audio_transcribe" | "realtime_watch";

export interface AddPresetItem {
  key: AddPresetKey;
  title: string;
  desc: string;
  recordMode: "none" | "video" | "audio";
  transcribeMode: "none" | "after_live" | "realtime";
  quality: "origin" | "hd" | "sd" | "ld";
  segmentMinutes: number;
}

export const ADD_PRESETS: AddPresetItem[] = [
  {
    key: "monitor_only",
    title: "只盯数据",
    desc: "追踪弹幕、礼物与关键词提醒，不占硬盘",
    recordMode: "none",
    transcribeMode: "none",
    quality: "origin",
    segmentMinutes: 30,
  },
  {
    key: "record_video",
    title: "留存录播",
    desc: "开播自动录视频 · 每 30 分钟防坏片分段",
    recordMode: "video",
    transcribeMode: "none",
    quality: "origin",
    segmentMinutes: 30,
  },
  {
    key: "audio_transcribe",
    title: "话术复盘",
    desc: "仅录音频省空间 · 下播自动生成文稿",
    recordMode: "audio",
    transcribeMode: "after_live",
    quality: "origin",
    segmentMinutes: 30,
  },
  {
    key: "realtime_watch",
    title: "实时盯盘",
    desc: "边播边转每分钟出字 · 同步关键词提醒",
    recordMode: "none",
    transcribeMode: "realtime",
    quality: "origin",
    segmentMinutes: 30,
  },
];

export function formatTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function formatLiveDuration(sec: number): string {
  if (!sec || sec <= 0) return "00:00";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}
