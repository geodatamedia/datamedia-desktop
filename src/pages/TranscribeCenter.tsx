import {
  ClockCircleOutlined,
  CopyOutlined,
  DeleteOutlined,
  DownloadOutlined,
  EyeOutlined,
  FileTextOutlined,
  FolderAddOutlined,
  ReloadOutlined,
  SearchOutlined,
} from "@ant-design/icons";
import {
  App as AntApp,
  Button,
  Empty,
  Input,
  Modal,
  Popconfirm,
  Popover,
  Progress,
  Segmented,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
} from "antd";
import type { ReactNode } from "react";
import { useEffect, useMemo, useState } from "react";

import {
  pickMediaFile,
  transcribeExportText,
  type TranscribeTaskRow,
} from "../api";
import { errorText } from "../format";
import { transcribeQueue } from "../lib/transcribeQueue";

const SOURCE_META: Record<string, { label: string; color: string }> = {
  drama: { label: "短剧", color: "purple" },
  live: { label: "直播", color: "blue" },
  local: { label: "本地文件", color: "default" },
};

const STATUS_META: Record<string, { label: string; color: string }> = {
  queued: { label: "排队中", color: "default" },
  preparing: { label: "提取声音", color: "processing" },
  uploading: { label: "上传中", color: "processing" },
  transcribing: { label: "识别中", color: "processing" },
  completed: { label: "已完成", color: "success" },
  failed: { label: "失败", color: "error" },
};

interface TranscriptSegment {
  start?: number | null;
  end?: number | null;
  start_time?: number | string | null;
  end_time?: number | string | null;
  text?: string;
}

function formatDateTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** 秒 → MM:SS；≥1 小时用 H:MM:SS（对齐 dataclaw） */
function formatAxisTime(seconds: number): string {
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
function normalizeSec(raw: unknown): number | null {
  const value = Number(raw);
  if (!Number.isFinite(value) || value < 0) return null;
  if (value >= 10000) return value / 1000;
  return value;
}

function formatSegmentTimestamp(seg: TranscriptSegment): string {
  const start = normalizeSec(seg.start ?? seg.start_time) ?? 0;
  const end = normalizeSec(seg.end ?? seg.end_time);
  if (end !== null && end > start) {
    return `${formatAxisTime(start)} - ${formatAxisTime(end)}`;
  }
  return formatAxisTime(start);
}

function parseSegments(task: TranscribeTaskRow): TranscriptSegment[] {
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

function formatTranscriptForCopy(task: TranscribeTaskRow, segments: TranscriptSegment[], withTimestamps: boolean): string {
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

function buildSrt(task: TranscribeTaskRow): string {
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

function highlightMatch(text: string, query: string): ReactNode {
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

/** 表格内联文稿预览单元格：参考 dataclaw LongTextCell（2 行省略 + 悬浮/点击快捷预览 + 时间轴切换 + 全屏详情） */
function TranscriptPreviewCell({
  task,
  onOpenFull,
  onCopy,
}: {
  task: TranscribeTaskRow;
  onOpenFull: (task: TranscribeTaskRow, showTimestamps: boolean) => void;
  onCopy: (text: string) => void;
}) {
  const [popoverOpen, setPopoverOpen] = useState(false);
  const [showTimestamps, setShowTimestamps] = useState(true);
  const segments = useMemo(() => parseSegments(task), [task]);

  if (!task.transcript) {
    if (task.error) {
      return <span style={{ fontSize: 12, color: "#dc2626" }}>{task.error}</span>;
    }
    return <span style={{ opacity: 0.4 }}>—</span>;
  }

  const popoverContent = (
    <div style={{ width: 480, maxWidth: "min(480px, 76vw)" }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          paddingBottom: 8,
          marginBottom: 8,
          borderBottom: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
        }}
      >
        <Space size={10}>
          <span style={{ fontWeight: 700, fontSize: 13 }}>内容详情</span>
          {segments.length > 0 ? (
            <Space size={4}>
              <span style={{ fontSize: 12, opacity: 0.6 }}>时间轴</span>
              <Switch size="small" checked={showTimestamps} onChange={setShowTimestamps} />
            </Space>
          ) : null}
        </Space>
        <Space size={4}>
          <Button
            size="small"
            type="text"
            icon={<CopyOutlined />}
            onClick={() => onCopy(formatTranscriptForCopy(task, segments, showTimestamps))}
          >
            复制
          </Button>
          <Button
            size="small"
            type="text"
            icon={<EyeOutlined />}
            onClick={() => {
              setPopoverOpen(false);
              onOpenFull(task, showTimestamps);
            }}
          >
            全屏
          </Button>
        </Space>
      </div>

      <div
        style={{
          maxHeight: 360,
          minHeight: 100,
          overflowY: "auto",
          lineHeight: 1.75,
          fontSize: 13,
          userSelect: "text",
        }}
      >
        {showTimestamps && segments.length > 0 ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {segments.map((seg, idx) => (
              <div key={idx} style={{ display: "flex", gap: 8, alignItems: "flex-start" }}>
                <span
                  style={{
                    flexShrink: 0,
                    whiteSpace: "nowrap",
                    fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
                    fontSize: 12,
                    color: "#e11d48",
                    paddingTop: 1,
                  }}
                >
                  [{formatSegmentTimestamp(seg)}]
                </span>
                <span style={{ wordBreak: "break-word" }}>{seg.text}</span>
              </div>
            ))}
          </div>
        ) : (
          <div style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}>{task.transcript}</div>
        )}
      </div>
    </div>
  );

  return (
    <Popover
      content={popoverContent}
      trigger={["hover", "click"]}
      placement="topLeft"
      open={popoverOpen}
      onOpenChange={setPopoverOpen}
      mouseLeaveDelay={0.35}
    >
      <div style={{ cursor: "pointer" }}>
        <Typography.Paragraph
          ellipsis={{ rows: 2 }}
          style={{ marginBottom: 0, fontSize: 13, opacity: 0.85 }}
        >
          {task.transcript}
        </Typography.Paragraph>
      </div>
    </Popover>
  );
}

export default function TranscribeCenter({ active }: { active: boolean }) {
  const { message } = AntApp.useApp();

  const [tasks, setTasks] = useState<TranscribeTaskRow[]>([]);
  const [sourceFilter, setSourceFilter] = useState<string>("all");
  const [keyword, setKeyword] = useState("");
  const [selectedIds, setSelectedIds] = useState<React.Key[]>([]);

  // 全屏详情弹窗状态（参考 dataclaw）
  const [previewTask, setPreviewTask] = useState<TranscribeTaskRow | null>(null);
  const [modalShowTimestamps, setModalShowTimestamps] = useState(true);
  const [modalSearch, setModalSearch] = useState("");

  useEffect(() => {
    void transcribeQueue.init();
    return transcribeQueue.subscribe(setTasks);
  }, []);

  useEffect(() => {
    if (active) void transcribeQueue.refresh();
  }, [active]);

  const filtered = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return tasks.filter((t) => {
      if (sourceFilter !== "all" && t.sourceType !== sourceFilter) return false;
      if (!kw) return true;
      return [t.title, t.transcript].join(" ").toLowerCase().includes(kw);
    });
  }, [tasks, sourceFilter, keyword]);

  const selectedCompleted = useMemo(() => {
    const idSet = new Set(selectedIds.map(String));
    return tasks.filter((t) => idSet.has(t.id) && t.status === "completed" && t.transcript.trim());
  }, [tasks, selectedIds]);

  const previewSegments = useMemo(
    () => (previewTask ? parseSegments(previewTask) : []),
    [previewTask],
  );

  const openFullPreview = (task: TranscribeTaskRow, initialTimestamps = true) => {
    setPreviewTask(task);
    setModalShowTimestamps(initialTimestamps);
    setModalSearch("");
  };

  const handlePickLocal = async () => {
    try {
      const picked = await pickMediaFile(["mp4", "mov", "mkv", "mp3", "m4a", "wav", "flac", "aac"]);
      if (!picked) return;
      await transcribeQueue.enqueue([
        {
          sourceType: "local",
          title: picked.filename,
          filePath: picked.path,
        },
      ]);
      message.success(`已加入转文本队列：${picked.filename}`);
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleCopy = async (text: string) => {
    if (!text.trim()) {
      message.warning("没有可复制的内容");
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      message.success("已复制到剪贴板");
    } catch {
      message.error("复制失败");
    }
  };

  const handleExportOne = async (task: TranscribeTaskRow, ext: "txt" | "srt", withTimestamps = false) => {
    try {
      const segs = parseSegments(task);
      const content =
        ext === "srt" ? buildSrt(task) : formatTranscriptForCopy(task, segs, withTimestamps);
      const saved = await transcribeExportText(`${task.title}.${ext}`, content, ext);
      if (saved) message.success(`已导出至 ${saved}`);
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleMergeExport = async () => {
    if (selectedCompleted.length === 0) {
      message.warning("请先勾选已完成的转文本记录");
      return;
    }
    const ordered = [...selectedCompleted].sort((a, b) => a.createdAt - b.createdAt);
    const merged = ordered
      .map((t, i) => `===== ${i + 1}. ${t.title} =====\n\n${t.transcript.trim()}`)
      .join("\n\n\n");
    try {
      const saved = await transcribeExportText(`合并文稿_${ordered.length}篇.txt`, merged, "txt");
      if (saved) message.success(`已合并导出 ${ordered.length} 篇文稿至 ${saved}`);
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const counts = useMemo(
    () => ({
      all: tasks.length,
      drama: tasks.filter((t) => t.sourceType === "drama").length,
      live: tasks.filter((t) => t.sourceType === "live").length,
      local: tasks.filter((t) => t.sourceType === "local").length,
    }),
    [tasks],
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          flexWrap: "wrap",
          gap: 12,
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: 18, fontWeight: 700 }}>转文本中心</h2>
          <div style={{ fontSize: 12, opacity: 0.65, marginTop: 2 }}>
            统一管理短剧剧集、直播录制与本地音视频的转写任务，悬浮文案即可快捷预览时间轴
          </div>
        </div>
        <Space wrap>
          {selectedCompleted.length > 0 ? (
            <Button type="primary" icon={<DownloadOutlined />} onClick={() => void handleMergeExport()}>
              合并导出已选 ({selectedCompleted.length})
            </Button>
          ) : null}
          <Popconfirm
            title="清理所有已完成和失败的记录？"
            okText="清理"
            cancelText="取消"
            onConfirm={() =>
              void transcribeQueue.clearCompleted().then((n) => {
                setSelectedIds([]);
                message.success(`已清理 ${n} 条记录`);
              })
            }
          >
            <Button disabled={tasks.length === 0}>清理已结束</Button>
          </Popconfirm>
          <Button type="primary" icon={<FolderAddOutlined />} onClick={() => void handlePickLocal()}>
            添加本地文件
          </Button>
        </Space>
      </div>

      <div style={{ display: "flex", flexWrap: "wrap", gap: 10, alignItems: "center" }}>
        <Segmented
          value={sourceFilter}
          onChange={(v) => setSourceFilter(String(v))}
          options={[
            { value: "all", label: `全部 (${counts.all})` },
            { value: "drama", label: `短剧 (${counts.drama})` },
            { value: "live", label: `直播 (${counts.live})` },
            { value: "local", label: `本地 (${counts.local})` },
          ]}
        />
        <Input
          prefix={<SearchOutlined />}
          placeholder="搜索标题或文稿内容..."
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          allowClear
          style={{ flex: 1, minWidth: 220 }}
        />
      </div>

      <Table<TranscribeTaskRow>
        rowKey="id"
        size="middle"
        dataSource={filtered}
        rowSelection={{
          selectedRowKeys: selectedIds,
          onChange: (keys) => setSelectedIds(keys),
        }}
        pagination={{ pageSize: 20, showSizeChanger: true, showTotal: (t) => `共 ${t} 条任务` }}
        locale={{
          emptyText: (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="暂无转文本任务，可在「下载列表」「直播监控」发起，或点击右上角添加本地文件"
            />
          ),
        }}
        columns={[
          {
            title: "来源 / 名称",
            key: "title",
            width: 240,
            render: (_, r) => {
              const src = SOURCE_META[r.sourceType] || { label: "其他", color: "default" };
              return (
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <Tag color={src.color} style={{ margin: 0 }}>
                      {src.label}
                    </Tag>
                    <span style={{ fontWeight: 600 }}>{r.title}</span>
                  </div>
                  <span className="tabular-nums" style={{ fontSize: 11, opacity: 0.55 }}>
                    {formatDateTime(r.createdAt)}
                    {r.transcript ? ` · ${r.transcript.length} 字` : ""}
                  </span>
                </div>
              );
            },
          },
          {
            title: "文稿预览（悬浮或点击查看）",
            key: "preview",
            render: (_, r) => (
              <TranscriptPreviewCell
                task={r}
                onOpenFull={openFullPreview}
                onCopy={(text) => void handleCopy(text)}
              />
            ),
          },
          {
            title: "状态",
            key: "status",
            width: 130,
            render: (_, r) => {
              const meta = STATUS_META[r.status] || { label: r.status, color: "default" };
              const activeState = ["preparing", "uploading", "transcribing"].includes(r.status);
              return (
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <Tag color={meta.color} style={{ width: "fit-content", margin: 0 }}>
                    {meta.label}
                  </Tag>
                  {activeState ? <Progress percent={r.percent} size="small" showInfo={false} /> : null}
                </div>
              );
            },
          },
          {
            title: "操作",
            key: "actions",
            width: 195,
            render: (_, r) => (
              <Space size={4}>
                {r.status === "completed" ? (
                  <>
                    <Button
                      size="small"
                      type="primary"
                      icon={<EyeOutlined />}
                      onClick={() => openFullPreview(r, true)}
                    >
                      预览
                    </Button>
                    <Tooltip title="复制文字">
                      <Button
                        size="small"
                        icon={<CopyOutlined />}
                        onClick={() => void handleCopy(r.transcript)}
                      />
                    </Tooltip>
                    <Tooltip title="导出文本">
                      <Button
                        size="small"
                        icon={<DownloadOutlined />}
                        onClick={() => void handleExportOne(r, "txt", false)}
                      />
                    </Tooltip>
                  </>
                ) : r.status === "failed" ? (
                  <Button
                    size="small"
                    icon={<ReloadOutlined />}
                    onClick={() => void transcribeQueue.retry(r.id)}
                  >
                    重试
                  </Button>
                ) : null}
                <Popconfirm
                  title="删除这条转文本记录？"
                  okText="删除"
                  cancelText="取消"
                  onConfirm={() => void transcribeQueue.remove(r.id)}
                >
                  <Button size="small" danger icon={<DeleteOutlined />} />
                </Popconfirm>
              </Space>
            ),
          },
        ]}
      />

      {/* 全屏内容详情弹窗（参考 dataclaw Modal 样式：时间轴开关 + 文内搜索高亮 + 跟随时间轴复制/导出） */}
      <Modal
        open={Boolean(previewTask)}
        onCancel={() => setPreviewTask(null)}
        width={760}
        title={
          previewTask ? (
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                flexWrap: "wrap",
                gap: 10,
                paddingRight: 28,
              }}
            >
              <Space size={8}>
                <FileTextOutlined />
                <span>{previewTask.title}</span>
                <Tag style={{ margin: 0 }}>{previewTask.transcript.length} 字</Tag>
              </Space>
              {previewSegments.length > 0 ? (
                <Space size={6}>
                  <ClockCircleOutlined style={{ opacity: 0.55 }} />
                  <span style={{ fontSize: 13, fontWeight: 400, opacity: 0.7 }}>显示时间轴</span>
                  <Switch
                    size="small"
                    checked={modalShowTimestamps}
                    onChange={setModalShowTimestamps}
                  />
                </Space>
              ) : null}
            </div>
          ) : (
            "内容详情"
          )
        }
        footer={
          previewTask ? (
            <Space wrap>
              <Button
                icon={<CopyOutlined />}
                onClick={() =>
                  void handleCopy(
                    formatTranscriptForCopy(previewTask, previewSegments, modalShowTimestamps),
                  )
                }
              >
                {modalShowTimestamps && previewSegments.length > 0 ? "复制带时间轴" : "复制全文"}
              </Button>
              <Button
                icon={<DownloadOutlined />}
                onClick={() => void handleExportOne(previewTask, "txt", modalShowTimestamps)}
              >
                导出文稿
              </Button>
              <Button onClick={() => void handleExportOne(previewTask, "srt")}>导出字幕</Button>
              <Button type="primary" onClick={() => setPreviewTask(null)}>
                关闭
              </Button>
            </Space>
          ) : null
        }
      >
        {previewTask ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 12, paddingTop: 4 }}>
            <Input
              prefix={<SearchOutlined />}
              placeholder="在文稿内搜索关键词高亮定位..."
              value={modalSearch}
              onChange={(e) => setModalSearch(e.target.value)}
              allowClear
            />
            <div
              style={{
                maxHeight: "62vh",
                minHeight: 220,
                overflowY: "auto",
                padding: "12px 14px",
                borderRadius: 10,
                border: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
                background: "var(--dm-surface, rgba(255,255,255,0.03))",
                lineHeight: 1.85,
                fontSize: 14,
                userSelect: "text",
              }}
            >
              {modalShowTimestamps && previewSegments.length > 0 ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  {previewSegments.map((seg, idx) => (
                    <div key={idx} style={{ display: "flex", gap: 10, alignItems: "flex-start" }}>
                      <span
                        style={{
                          flexShrink: 0,
                          whiteSpace: "nowrap",
                          fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
                          fontSize: 13,
                          color: "#e11d48",
                          paddingTop: 1,
                        }}
                      >
                        [{formatSegmentTimestamp(seg)}]
                      </span>
                      <span style={{ wordBreak: "break-word" }}>
                        {highlightMatch(String(seg.text || ""), modalSearch)}
                      </span>
                    </div>
                  ))}
                </div>
              ) : (
                <div style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}>
                  {highlightMatch(previewTask.transcript, modalSearch)}
                </div>
              )}
            </div>
          </div>
        ) : null}
      </Modal>
    </div>
  );
}
