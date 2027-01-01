import {
  CloudOutlined,
  CopyOutlined,
  DeleteOutlined,
  DesktopOutlined,
  DownloadOutlined,
  EyeOutlined,
  FolderAddOutlined,
  ReloadOutlined,
  SearchOutlined,
  SettingOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import {
  App as AntApp,
  Badge,
  Button,
  Empty,
  Input,
  Popconfirm,
  Progress,
  Segmented,
  Space,
  Table,
  Tag,
  Tooltip,
} from "antd";
import { useCallback, useEffect, useMemo, useState } from "react";

import {
  isDesktop,
  pickMediaFile,
  tinyasrGetStatus,
  transcribeExportText,
  whisperGetStatus,
  whisperSaveConfig,
  type TinyAsrStatus,
  type TranscribeTaskRow,
  type WhisperStatus,
} from "../api";
import { errorText } from "../format";
import { transcribeQueue } from "../lib/transcribeQueue";
import TranscriptDetailModal from "./transcribe/TranscriptDetailModal";
import TranscriptPreviewCell from "./transcribe/TranscriptPreviewCell";
import {
  buildSrt,
  formatDateTime,
  formatTranscriptForCopy,
  parseSegments,
  SOURCE_META,
  STATUS_META,
} from "./transcribe/transcriptUtils";

export default function TranscribeCenter({
  active,
  onOpenEngineSettings,
}: {
  active: boolean;
  onOpenEngineSettings: () => void;
}) {
  const { message, modal } = AntApp.useApp();

  const [tasks, setTasks] = useState<TranscribeTaskRow[]>([]);
  const [whisperStatus, setWhisperStatus] = useState<WhisperStatus | null>(null);
  const [tinyasrStatus, setTinyasrStatus] = useState<TinyAsrStatus | null>(null);
  const [sourceFilter, setSourceFilter] = useState<string>("all");
  const [keyword, setKeyword] = useState("");
  const [selectedIds, setSelectedIds] = useState<React.Key[]>([]);

  const [previewTask, setPreviewTask] = useState<TranscribeTaskRow | null>(null);
  const [previewTimestamps, setPreviewTimestamps] = useState(true);

  const loadWhisperStatus = useCallback(async () => {
    if (!isDesktop) return;
    try {
      const [w, t] = await Promise.all([
        whisperGetStatus(),
        tinyasrGetStatus().catch(() => null),
      ]);
      setWhisperStatus(w);
      if (t) setTinyasrStatus(t);
    } catch {
      // 后端未就绪时回落为默认云端展示
    }
  }, []);

  useEffect(() => {
    void transcribeQueue.init();
    void loadWhisperStatus();
    return transcribeQueue.subscribe(setTasks);
  }, [loadWhisperStatus]);

  useEffect(() => {
    if (active) {
      void transcribeQueue.refresh();
      void loadWhisperStatus();
    }
  }, [active, loadWhisperStatus]);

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

  const counts = useMemo(
    () => ({
      all: tasks.length,
      drama: tasks.filter((t) => t.sourceType === "drama").length,
      live: tasks.filter((t) => t.sourceType === "live").length,
      local: tasks.filter((t) => t.sourceType === "local").length,
    }),
    [tasks],
  );

  const openFullPreview = (task: TranscribeTaskRow, initialTimestamps = true) => {
    setPreviewTask(task);
    setPreviewTimestamps(initialTimestamps);
  };

  const pickAndEnqueueLocal = async () => {
    try {
      const picked = await pickMediaFile(["mp4", "mov", "mkv", "mp3", "m4a", "wav", "flac", "aac"]);
      if (!picked) return;
      await transcribeQueue.enqueue([
        { sourceType: "local", title: picked.filename, filePath: picked.path },
      ]);
      message.success(`已加入转文本队列：${picked.filename}`);
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handlePickLocal = async () => {
    const provider = whisperStatus?.config.provider;
    if (provider === "tinyasr" && !tinyasrStatus?.ready) {
      modal.confirm({
        title: "TinyASR 尚未下载语音模型",
        content: "内置引擎已就绪，只需下载约 35 MB 的中文轻量模型即可免费离线转写（并支持直播实时字幕）。",
        okText: "前往下载模型",
        cancelText: "改用官方云端",
        onOk: () => onOpenEngineSettings(),
        onCancel: async () => {
          if (!whisperStatus) return;
          try {
            const updated = await whisperSaveConfig({
              ...whisperStatus.config,
              provider: "cloud",
            });
            setWhisperStatus(updated);
            message.success("已切换为 DataMedia 官方云端转录");
            await pickAndEnqueueLocal();
          } catch (e) {
            message.error(errorText(e));
          }
        },
      });
      return;
    }
    if (provider === "local" && !whisperStatus?.ready) {
      modal.confirm({
        title: "本地 Whisper 尚未完成安装",
        content: "请先完成本地引擎与模型安装，或临时切换为 DataMedia 官方云端转录。",
        okText: "前往安装",
        cancelText: "改用官方云端",
        onOk: () => onOpenEngineSettings(),
        onCancel: async () => {
          if (!whisperStatus) return;
          try {
            const updated = await whisperSaveConfig({
              ...whisperStatus.config,
              provider: "cloud",
            });
            setWhisperStatus(updated);
            message.success("已切换为 DataMedia 官方云端转录");
            await pickAndEnqueueLocal();
          } catch (e) {
            message.error(errorText(e));
          }
        },
      });
      return;
    }
    await pickAndEnqueueLocal();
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

  const currentProvider = whisperStatus?.config.provider || "cloud";
  const isTinyAsr = currentProvider === "tinyasr";
  const isLocalWhisper = currentProvider === "local";
  const isAnyLocal = isTinyAsr || isLocalWhisper;
  const localReady = isTinyAsr ? Boolean(tinyasrStatus?.ready) : Boolean(whisperStatus?.ready);
  const engineLabel = isTinyAsr
    ? localReady
      ? "TinyASR 极速"
      : "TinyASR · 待下载"
    : isLocalWhisper
      ? localReady
        ? "本地 Whisper"
        : "本地 Whisper · 待安装"
      : "官方云端";
  const engineTooltip = isTinyAsr
    ? localReady
      ? "当前使用内置 TinyASR 极速引擎（支持离线与直播秒级字幕），点击管理模型或切换引擎"
      : "TinyASR 尚未下载语言模型，点击前往一键下载（约 35 MB）"
    : isLocalWhisper
      ? localReady
        ? "当前使用本地 Whisper 离线转录（已就绪），点击可管理模型或切换引擎"
        : "本地 Whisper 尚未完成安装，点击前往设置"
      : "当前使用 DataMedia 官方云端转录，点击可切换本地引擎";

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">转文本中心</h1>
          <p className="dm-page-subtitle">
            统一管理短剧、直播与本地音视频的转写任务，悬浮文案即可快捷预览时间轴
          </p>
        </div>
        <Space wrap>
          <Tooltip title={engineTooltip}>
            <Button
              icon={
                isTinyAsr ? (
                  <ThunderboltOutlined />
                ) : isLocalWhisper ? (
                  <DesktopOutlined />
                ) : (
                  <CloudOutlined />
                )
              }
              onClick={onOpenEngineSettings}
            >
              <Space size={6}>
                <span>{engineLabel}</span>
                {isAnyLocal ? (
                  <Badge status={localReady ? "success" : "warning"} />
                ) : null}
                <SettingOutlined style={{ opacity: 0.55 }} />
              </Space>
            </Button>
          </Tooltip>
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

      <div className="dm-card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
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
                  description="暂无转文本任务，可在「下载列表」「直播监控」发起，或直接添加本地音视频"
                >
                  <Button type="primary" icon={<FolderAddOutlined />} onClick={() => void handlePickLocal()}>
                    添加本地音视频
                  </Button>
                </Empty>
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
                  const isLiveStreaming = r.sourceType === "live" && !r.filePath && r.status === "transcribing";
                  const meta = isLiveStreaming
                    ? { label: "实时字幕中", color: "purple" }
                    : STATUS_META[r.status] || { label: r.status, color: "default" };
                  const activeState = !isLiveStreaming && ["preparing", "uploading", "transcribing"].includes(r.status);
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
                width: 210,
                render: (_, r) => {
                  const hasTranscript = Boolean(r.transcript.trim());
                  return (
                    <Space size={4}>
                      {r.status === "completed" || hasTranscript ? (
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
                          <Tooltip title="导出 TXT 文本">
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
                  );
                },
              },
            ]}
          />
      </div>

      <TranscriptDetailModal
        task={previewTask}
        initialShowTimestamps={previewTimestamps}
        onClose={() => setPreviewTask(null)}
        onCopy={(text) => void handleCopy(text)}
        onExport={(task, ext, withTs) => void handleExportOne(task, ext, withTs)}
      />
    </div>
  );
}
