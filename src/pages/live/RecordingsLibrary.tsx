import {
  AudioOutlined,
  DeleteOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  MergeCellsOutlined,
  ReloadOutlined,
  SearchOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import {
  App as AntApp,
  Button,
  Checkbox,
  Empty,
  Input,
  Popconfirm,
  Space,
  Tag,
  Tooltip,
} from "antd";
import { useMemo, useState } from "react";

import {
  liveDeleteRecording,
  mergeVideos,
  revealPath,
  type LiveRecordingRow,
  type Page,
} from "../../api";
import { errorText, formatBytes } from "../../format";
import { transcribeQueue } from "../../lib/transcribeQueue";

const QUALITY_LABELS: Record<string, string> = {
  origin: "原画",
  hd: "高清",
  sd: "标清",
  ld: "流畅",
};

function formatDuration(sec: number): string {
  if (!sec || sec <= 0) return "—";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

function formatDateTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export default function RecordingsLibrary({
  recordings,
  loading,
  onReload,
  onNavigate,
}: {
  recordings: LiveRecordingRow[];
  loading: boolean;
  onReload: () => void;
  onNavigate: (next: Page) => void;
}) {
  const { message } = AntApp.useApp();
  const [keyword, setKeyword] = useState("");
  const [deleteFile, setDeleteFile] = useState(true);
  const [selectedByAnchor, setSelectedByAnchor] = useState<Record<string, string[]>>({});
  const [mergingAnchor, setMergingAnchor] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    if (!kw) return recordings;
    return recordings.filter((r) =>
      [r.anchorName, r.title, r.filePath].join(" ").toLowerCase().includes(kw),
    );
  }, [recordings, keyword]);

  const groups = useMemo(() => {
    const map = new Map<string, LiveRecordingRow[]>();
    for (const r of filtered) {
      const key = r.anchorName || "未命名主播";
      const list = map.get(key) ?? [];
      list.push(r);
      map.set(key, list);
    }
    return Array.from(map.entries()).map(([anchor, items]) => ({
      anchor,
      items,
      totalBytes: items.reduce((s, x) => s + x.fileSize, 0),
    }));
  }, [filtered]);

  const toggleSelect = (anchor: string, id: string) => {
    setSelectedByAnchor((prev) => {
      const set = new Set(prev[anchor] ?? []);
      if (set.has(id)) set.delete(id);
      else set.add(id);
      return { ...prev, [anchor]: Array.from(set) };
    });
  };

  const handleTranscribe = async (items: LiveRecordingRow[]) => {
    if (items.length === 0) return;
    try {
      await transcribeQueue.enqueue(
        items.map((r) => ({
          sourceType: "live" as const,
          sourceRef: r.roomKey,
          title: `${r.anchorName || "直播"} · ${r.title}`,
          filePath: r.filePath,
        })),
      );
      message.success(`已将 ${items.length} 个录制文件加入转文本队列`);
      onNavigate("transcribe");
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleMergeAnchor = async (anchor: string, items: LiveRecordingRow[]) => {
    const selectedSet = new Set(selectedByAnchor[anchor] ?? []);
    const chosen = (selectedSet.size > 0 ? items.filter((i) => selectedSet.has(i.id)) : items)
      .filter((i) => i.recordMode === "video")
      .sort((a, b) => a.startedAt - b.startedAt);
    if (chosen.length < 2) {
      message.warning("请至少选择 2 段视频录制再合并");
      return;
    }
    setMergingAnchor(anchor);
    try {
      const res = await mergeVideos(
        chosen.map((i) => i.filePath),
        `${anchor}-直播合集-${chosen.length}段.mp4`,
        [],
      );
      message.success(`已无损合并 ${res.mergedCount} 段为 ${res.filename}`);
      setSelectedByAnchor((prev) => ({ ...prev, [anchor]: [] }));
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setMergingAnchor(null);
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await liveDeleteRecording(id, deleteFile);
      message.success("已删除录制记录");
      onReload();
    } catch (e) {
      message.error(errorText(e));
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 10, alignItems: "center", justifyContent: "space-between" }}>
        <Input
          prefix={<SearchOutlined />}
          placeholder="搜索主播名称或录制标题..."
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          allowClear
          style={{ flex: 1, minWidth: 220, maxWidth: 420 }}
        />
        <Space wrap>
          <Checkbox checked={deleteFile} onChange={(e) => setDeleteFile(e.target.checked)}>
            <span style={{ fontSize: 12 }}>删除记录时同时删本地文件</span>
          </Checkbox>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={onReload}>
            刷新
          </Button>
        </Space>
      </div>

      {groups.length === 0 ? (
        <div className="dm-card" style={{ padding: "40px 20px" }}>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description="暂无录制素材，开播自动录制或手动点击房间录制按钮后会自动归档到这里"
          />
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          {groups.map((g) => {
            const selectedIds = selectedByAnchor[g.anchor] ?? [];
            const selectedItems = g.items.filter((i) => selectedIds.includes(i.id));
            const videoCount = g.items.filter((i) => i.recordMode === "video").length;
            return (
              <div
                key={g.anchor}
                className="dm-card"
                style={{ padding: 0, overflow: "hidden" }}
              >
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    flexWrap: "wrap",
                    gap: 8,
                    padding: "12px 16px",
                    borderBottom: "1px solid var(--dm-border, rgba(148,163,184,0.16))",
                  }}
                >
                  <Space size={8} wrap>
                    <span style={{ fontWeight: 700, fontSize: 15 }}>{g.anchor}</span>
                    <Tag style={{ margin: 0 }}>{g.items.length} 个文件</Tag>
                    <span className="tabular-nums" style={{ fontSize: 12, opacity: 0.6 }}>
                      共 {formatBytes(g.totalBytes)}
                    </span>
                  </Space>
                  <Space size={6} wrap>
                    <Button
                      size="small"
                      icon={<FileTextOutlined />}
                      onClick={() => void handleTranscribe(selectedItems.length > 0 ? selectedItems : g.items)}
                    >
                      {selectedItems.length > 0 ? `转文本 (${selectedItems.length})` : "全部转文本"}
                    </Button>
                    {videoCount >= 2 ? (
                      <Button
                        size="small"
                        type="primary"
                        icon={<MergeCellsOutlined />}
                        loading={mergingAnchor === g.anchor}
                        onClick={() => void handleMergeAnchor(g.anchor, g.items)}
                      >
                        {selectedItems.length >= 2 ? `合并已选 (${selectedItems.length}段)` : "合并全部视频"}
                      </Button>
                    ) : null}
                  </Space>
                </div>

                <div style={{ display: "flex", flexDirection: "column" }}>
                  {g.items.map((item) => (
                    <div
                      key={item.id}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 12,
                        padding: "10px 16px",
                        borderBottom: "1px solid var(--dm-border, rgba(148,163,184,0.1))",
                      }}
                    >
                      <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0, flex: 1 }}>
                        <Checkbox
                          checked={selectedIds.includes(item.id)}
                          onChange={() => toggleSelect(g.anchor, item.id)}
                        />
                        <Tag
                          color={item.recordMode === "audio" ? "cyan" : "purple"}
                          icon={item.recordMode === "audio" ? <AudioOutlined /> : <VideoCameraOutlined />}
                          style={{ margin: 0 }}
                        >
                          {item.recordMode === "audio" ? "音频" : QUALITY_LABELS[item.quality] || "视频"}
                        </Tag>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <div
                            style={{
                              fontWeight: 600,
                              fontSize: 13,
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                            title={item.filePath}
                          >
                            {item.title}
                          </div>
                          <div className="tabular-nums" style={{ fontSize: 11.5, opacity: 0.6 }}>
                            {formatDateTime(item.startedAt)} · 时长 {formatDuration(item.durationSec)} ·{" "}
                            {formatBytes(item.fileSize)}
                          </div>
                        </div>
                      </div>
                      <Space size={4}>
                        <Tooltip title="打开文件位置">
                          <Button
                            size="small"
                            icon={<FolderOpenOutlined />}
                            onClick={() => void revealPath(item.filePath)}
                          />
                        </Tooltip>
                        <Button
                          size="small"
                          icon={<FileTextOutlined />}
                          onClick={() => void handleTranscribe([item])}
                        >
                          转文本
                        </Button>
                        <Popconfirm
                          title="删除这条录制记录？"
                          description={deleteFile ? "将同时删除本地视频/音频文件" : "仅删除记录，保留本地文件"}
                          okText="删除"
                          cancelText="取消"
                          onConfirm={() => void handleDelete(item.id)}
                        >
                          <Button size="small" danger icon={<DeleteOutlined />} />
                        </Popconfirm>
                      </Space>
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
