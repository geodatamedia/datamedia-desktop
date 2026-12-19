export function formatBytes(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value) || value < 0) return "未知大小";
  if (value === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = value;
  let index = 0;
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024;
    index += 1;
  }
  const digits = index === 0 || size >= 10 ? 0 : 1;
  return `${size.toFixed(digits)} ${units[index]}`;
}

export function formatSpeed(value: number): string {
  if (!value) return "0 B/s";
  return `${formatBytes(value)}/s`;
}

export function versionLabel(value: string): string {
  const text = value.trim();
  if (!text) return "未知版本";
  return /^v/i.test(text) ? text : `v${text}`;
}

export function errorText(error: unknown): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message) return error.message;
  return "操作失败";
}
