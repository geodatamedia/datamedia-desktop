import {
  AppstoreOutlined,
  CheckCircleOutlined,
  CloseOutlined,
  ExclamationCircleOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  ReloadOutlined,
  StopOutlined,
  SyncOutlined,
  UnorderedListOutlined,
} from "@ant-design/icons";
import { Alert, App, Button, Checkbox, Empty, Flex, Progress, Segmented } from "antd";
import { useEffect, useMemo, useRef, useState } from "react";

import {
  mergeVideos,
  pauseDownload,
  removeDownload,
  resumeDownload,
  revealPath,
  type DownloadRow,
  type MergeResult,
  type Page,
} from "../api";
import { errorText, formatBytes, formatSpeed } from "../format";
import { batchDownloadQueue, type BatchDownloadJob } from "../lib/batchDownloadQueue";
import { transcribeQueue } from "../lib/transcribeQueue";
import { trackEvent } from "../telemetry";
import DramaGroupCard from "./download/DramaGroupCard";
import { groupDownloadRows, type DramaGroup, type Filter, type MergeTarget, type ViewMode } from "./download/groupUtils";
import MergeModal from "./download/MergeModal";
import { DownloadRowActions, DownloadRowMeta, statusBadgeClass, statusIcon } from "./download/RowItem";

const FILTERS: { id: Filter; label: string }[] = [
  { id: "all", label: "全部" },
  { id: "downloading", label: "进行中" },
  { id: "completed", label: "已完成" },
  { id: "failed", label: "失败" },
];

export default function DownloadList({
  rows,
  speeds,
  onNavigate,
}: {
  rows: DownloadRow[];
  speeds: Record<string, number>;
  onNavigate: (page: Page) => void;
}) {
  const { message } = App.useApp();
  const [filter, setFilter] = useState<Filter>("all");
  const [viewMode, setViewMode] = useState<ViewMode>("grouped");
  const [deleteFile, setDeleteFile] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [selectedByGroup, setSelectedByGroup] = useState<Record<string, string[]>>({});
  const [mergeTarget, setMergeTarget] = useState<MergeTarget | null>(null);
  const [outputName, setOutputName] = useState("");
  const [deleteSourcesOnMerge, setDeleteSourcesOnMerge] = useState(false);
  const [merging, setMerging] = useState(false);
  const [lastMerged, setLastMerged] = useState<MergeResult | null>(null);
  const [batchJobs, setBatchJobs] = useState<BatchDownloadJob[]>(() => batchDownloadQueue.getJobs());
  const lastShiftRowRef = useRef<Record<string, number>>({});

  useEffect(() => batchDownloadQueue.subscribe(setBatchJobs), []);

  const counts = useMemo(() => {
    const downloading = rows.filter((row) => row.status === "downloading" || row.status === "paused").length;
    const active = rows.filter((row) => row.status === "downloading");
    return {
      all: rows.length,
      downloading,
      activeCount: active.length,
      completed: rows.filter((row) => row.status === "completed").length,
      failed: rows.filter((row) => row.status === "failed").length,
      totalSpeed: active.reduce((sum, row) => sum + (speeds[row.id] ?? 0), 0),
    };
  }, [rows, speeds]);

  const visible = useMemo(() => {
    if (filter === "all") return rows;
    if (filter === "downloading") return rows.filter((row) => row.status === "downloading" || row.status === "paused");
    return rows.filter((row) => row.status === filter);
  }, [filter, rows]);

  const groups = useMemo(() => groupDownloadRows(visible), [visible]);

  async function act(work: () => Promise<unknown>) {
    setError(null);
    try {
      await work();
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  function toggleRowSelection(group: DramaGroup, rowId: string, shiftKey: boolean) {
    const completedItems = group.items.filter((item) => item.row.status === "completed");
    const clickedIdx = completedItems.findIndex((item) => item.row.id === rowId);
    if (clickedIdx === -1) return;

    setSelectedByGroup((prev) => {
      const current = new Set(prev[group.key] ?? []);
      const lastIdx = lastShiftRowRef.current[group.key];
      if (shiftKey && typeof lastIdx === "number" && lastIdx >= 0 && lastIdx < completedItems.length) {
        const start = Math.min(lastIdx, clickedIdx);
        const end = Math.max(lastIdx, clickedIdx);
        const shouldSelect = !current.has(rowId);
        for (let i = start; i <= end; i += 1) {
          const id = completedItems[i].row.id;
          if (shouldSelect) current.add(id);
          else current.delete(id);
        }
      } else if (current.has(rowId)) {
        current.delete(rowId);
      } else {
        current.add(rowId);
      }
      return { ...prev, [group.key]: Array.from(current) };
    });
    lastShiftRowRef.current[group.key] = clickedIdx;
  }

  function toggleGroupAllCompleted(group: DramaGroup) {
    const completedIds = group.items.filter((item) => item.row.status === "completed").map((item) => item.row.id);
    if (!completedIds.length) return;
    setSelectedByGroup((prev) => {
      const current = new Set(prev[group.key] ?? []);
      const allSelected = completedIds.every((id) => current.has(id));
      return { ...prev, [group.key]: allSelected ? [] : completedIds };
    });
  }

  async function handleTranscribeGroup(group: DramaGroup) {
    const completedItems = group.items.filter((item) => item.row.status === "completed");
    const selectedSet = new Set(selectedByGroup[group.key] ?? []);
    const chosen = selectedSet.size > 0 ? completedItems.filter((item) => selectedSet.has(item.row.id)) : completedItems;
    if (chosen.length === 0) {
      message.warning("当前分组没有已完成的视频文件");
      return;
    }
    try {
      await transcribeQueue.enqueue(
        chosen.map((item) => ({
          sourceType: "drama" as const,
          sourceRef: item.row.id,
          title: item.row.filename.replace(/\.[^.]+$/, ""),
          filePath: item.row.dest,
        })),
      );
      message.success(`已将 ${chosen.length} 个文件加入转文本队列`);
      onNavigate("transcribe");
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function handleTranscribeRow(row: DownloadRow) {
    try {
      await transcribeQueue.enqueue([
        {
          sourceType: "drama",
          sourceRef: row.id,
          title: row.filename.replace(/\.[^.]+$/, ""),
          filePath: row.dest,
        },
      ]);
      message.success(`已将「${row.filename}」加入转文本队列`);
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  function openMergeModal(group: DramaGroup) {
    const completedItems = group.items.filter((item) => item.row.status === "completed");
    const selectedSet = new Set(selectedByGroup[group.key] ?? []);
    const chosen = selectedSet.size > 0 ? completedItems.filter((item) => selectedSet.has(item.row.id)) : completedItems;
    if (chosen.length < 2) return message.warning("请至少选择 2 个已完成的分集再合并");

    const numbers = chosen.map((item) => item.episodeNumber).filter((num): num is number => num !== null);
    const defaultName =
      chosen.length === completedItems.length || numbers.length < 2
        ? `${group.title}-合集.mp4`
        : `${group.title}-第${numbers[0]}-${numbers[numbers.length - 1]}集.mp4`;

    setError(null);
    setOutputName(defaultName);
    setDeleteSourcesOnMerge(false);
    setMergeTarget({
      drama: group.title,
      rows: chosen.map((item) => item.row),
      episodeNumbers: numbers,
      totalBytes: chosen.reduce((sum, item) => sum + (item.row.totalBytes || item.row.completedBytes), 0),
    });
  }

  async function confirmMerge() {
    if (!mergeTarget || merging) return;
    const trimmedName = outputName.trim();
    if (!trimmedName) return message.warning("请输入合并后的文件名");

    setMerging(true);
    setError(null);
    try {
      const result = await mergeVideos(
        mergeTarget.rows.map((row) => row.dest),
        trimmedName,
        deleteSourcesOnMerge ? mergeTarget.rows.map((row) => row.id) : [],
      );
      setLastMerged(result);
      setSelectedByGroup((prev) => ({ ...prev, [`drama:${mergeTarget.drama}`]: [] }));
      trackEvent("drama_merge", {
        eventType: "action",
        page: "list",
        target: "download.merge",
        label: result.filename,
        props: {
          drama: mergeTarget.drama,
          mergedCount: result.mergedCount,
          fileSize: result.fileSize,
          deleteSources: deleteSourcesOnMerge,
        },
      });
      setMergeTarget(null);
      message.success(`已无损合并 ${result.mergedCount} 集为 ${result.filename}`);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setMerging(false);
    }
  }

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">下载列表</h1>
          <p className="dm-page-subtitle">按剧集自动分组，支持勾选分集或一键无损合并为完整视频。</p>
        </div>

        <label
          style={{
            display: "inline-flex",
            alignItems: "center",
            padding: "7px 12px",
            borderRadius: 10,
            background: "var(--dm-surface)",
            border: "1px solid var(--dm-border)",
            cursor: "pointer",
          }}
        >
          <Checkbox checked={deleteFile} onChange={(event) => setDeleteFile(event.target.checked)}>
            <span style={{ fontSize: 13 }}>删除任务时同时删除本地文件</span>
          </Checkbox>
        </label>
      </div>

      <div className="dm-kpi-grid">
        <div className="dm-kpi-card">
          <span className="dm-kpi-label">全部任务</span>
          <span className="dm-kpi-value tabular-nums">{counts.all}</span>
        </div>
        <div className="dm-kpi-card">
          <span className="dm-kpi-label">进行中 / 实时速度</span>
          <Flex align="baseline" gap={8}>
            <span className="dm-kpi-value tabular-nums" style={{ color: counts.activeCount > 0 ? "var(--dm-accent)" : undefined }}>
              {counts.downloading}
            </span>
            {counts.activeCount > 0 ? (
              <span className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-accent)", fontWeight: 600 }}>
                {formatSpeed(counts.totalSpeed)}
              </span>
            ) : null}
          </Flex>
        </div>
        <div className="dm-kpi-card">
          <span className="dm-kpi-label">已完成</span>
          <span className="dm-kpi-value tabular-nums" style={{ color: counts.completed > 0 ? "var(--dm-success)" : undefined }}>
            {counts.completed}
          </span>
        </div>
        <div className="dm-kpi-card">
          <span className="dm-kpi-label">失败</span>
          <span className="dm-kpi-value tabular-nums" style={{ color: counts.failed > 0 ? "var(--dm-danger)" : undefined }}>
            {counts.failed}
          </span>
        </div>
      </div>

      {batchJobs.length > 0 ? (
        <Flex vertical gap={8}>
          {batchJobs.map((job) => {
            const pct = job.total > 0 ? Math.min(100, Math.round((job.done / job.total) * 100)) : 0;
            const failedCount = job.failedEpisodes.length;
            const isRunning = job.status === "running";
            const hasFailures = failedCount > 0;
            return (
              <div
                key={job.id}
                style={{
                  padding: "12px 14px",
                  borderRadius: 12,
                  background: "var(--dm-surface)",
                  border: `1px solid ${isRunning ? "var(--dm-accent)" : hasFailures ? "var(--dm-warning, #faad14)" : "var(--dm-border)"}`,
                }}
              >
                <Flex align="center" justify="space-between" gap={12} wrap>
                  <Flex align="center" gap={8} style={{ minWidth: 0, flex: 1 }}>
                    {isRunning ? (
                      <SyncOutlined spin style={{ color: "var(--dm-accent)" }} />
                    ) : hasFailures || job.status === "cancelled" ? (
                      <ExclamationCircleOutlined style={{ color: "var(--dm-warning, #faad14)" }} />
                    ) : (
                      <CheckCircleOutlined style={{ color: "var(--dm-success)" }} />
                    )}
                    <span
                      style={{
                        fontWeight: 600,
                        fontSize: 13.5,
                        color: "var(--dm-text)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {job.workTitle}
                    </span>
                    <span className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", flexShrink: 0 }}>
                      {isRunning
                        ? `后台解析入队 ${job.done} / ${job.total} 集`
                        : job.status === "cancelled"
                          ? `已暂停 · 已入队 ${job.succeeded} / ${job.total} 集`
                          : hasFailures
                            ? `已入队 ${job.succeeded} 集 · ${failedCount} 集失败`
                            : `全部 ${job.succeeded} 集已加入下载队列`}
                    </span>
                  </Flex>

                  <Flex align="center" gap={6} style={{ flexShrink: 0 }}>
                    {isRunning ? (
                      <Button
                        size="small"
                        icon={<StopOutlined />}
                        onClick={() => batchDownloadQueue.cancel(job.id)}
                      >
                        停止
                      </Button>
                    ) : (
                      <>
                        {hasFailures ? (
                          <Button
                            size="small"
                            type="primary"
                            ghost
                            icon={<ReloadOutlined />}
                            onClick={() => {
                              batchDownloadQueue.retryFailed(job.id);
                              message.info(`已重新提交失败的 ${failedCount} 集`);
                            }}
                          >
                            重试失败 ({failedCount} 集)
                          </Button>
                        ) : null}
                        <Button
                          size="small"
                          type="text"
                          icon={<CloseOutlined />}
                          onClick={() => batchDownloadQueue.dismiss(job.id)}
                        />
                      </>
                    )}
                  </Flex>
                </Flex>

                {isRunning ? (
                  <Progress
                    percent={pct}
                    size="small"
                    showInfo={false}
                    strokeColor="var(--dm-accent)"
                    style={{ marginTop: 6, marginBottom: 0 }}
                  />
                ) : null}

                {job.lastError && (hasFailures || job.status === "cancelled") ? (
                  <div
                    style={{
                      marginTop: 6,
                      fontSize: 12,
                      color: "var(--dm-text-muted)",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    最近异常：{job.lastError}
                  </div>
                ) : null}
              </div>
            );
          })}
        </Flex>
      ) : null}

      <Flex align="center" justify="space-between" gap={12} wrap>
        <Segmented
          value={filter}
          options={FILTERS.map((item) => ({ value: item.id, label: `${item.label} ${counts[item.id]}` }))}
          onChange={(value) => setFilter(value as Filter)}
        />
        <Segmented
          value={viewMode}
          onChange={(val) => setViewMode(val as ViewMode)}
          options={[
            { value: "grouped", label: "按剧分组", icon: <AppstoreOutlined /> },
            { value: "flat", label: "平铺列表", icon: <UnorderedListOutlined /> },
          ]}
        />
      </Flex>

      {lastMerged ? (
        <Alert
          type="success"
          showIcon
          closable
          onClose={() => setLastMerged(null)}
          title={`合并完成：${lastMerged.filename}（共 ${lastMerged.mergedCount} 集 · ${formatBytes(lastMerged.fileSize)}）`}
          action={
            <Flex gap={8}>
              <Button
                size="small"
                icon={<FileTextOutlined />}
                onClick={() =>
                  void transcribeQueue
                    .enqueue([
                      {
                        sourceType: "drama",
                        sourceRef: lastMerged.outputPath,
                        title: lastMerged.filename.replace(/\.[^.]+$/, ""),
                        filePath: lastMerged.outputPath,
                      },
                    ])
                    .then(() => {
                      message.success("已将合并视频加入转文本队列");
                      onNavigate("transcribe");
                    })
                    .catch((reason) => setError(errorText(reason)))
                }
              >
                转文本
              </Button>
              <Button size="small" type="primary" icon={<FolderOpenOutlined />} onClick={() => void act(() => revealPath(lastMerged.outputPath))}>
                打开位置
              </Button>
            </Flex>
          }
        />
      ) : null}

      {error ? <Alert type="error" showIcon title={error} /> : null}

      {visible.length === 0 ? (
        <div className="dm-card">
          <Empty description="当前筛选下没有下载任务" style={{ padding: "28px 0" }}>
            <Button type="primary" onClick={() => onNavigate("search")}>
              去全网搜剧
            </Button>
          </Empty>
        </div>
      ) : viewMode === "grouped" ? (
        <Flex vertical gap={14}>
          {groups.map((group) => (
            <DramaGroupCard
              key={group.key}
              group={group}
              isCollapsed={!!collapsed[group.key]}
              selectedIds={selectedByGroup[group.key] ?? []}
              speeds={speeds}
              deleteFile={deleteFile}
              onToggleCollapse={() => setCollapsed((prev) => ({ ...prev, [group.key]: !prev[group.key] }))}
              onToggleSelectRow={(rowId, shiftKey) => toggleRowSelection(group, rowId, shiftKey)}
              onToggleSelectAll={() => toggleGroupAllCompleted(group)}
              onOpenMerge={() => openMergeModal(group)}
              onTranscribeGroup={() => void handleTranscribeGroup(group)}
              onTranscribeRow={(row) => void handleTranscribeRow(row)}
              onPause={(id) => void act(() => pauseDownload(id))}
              onResume={(id) => void act(() => resumeDownload(id))}
              onReveal={(dest) => void act(() => revealPath(dest))}
              onRemove={(id) => void act(() => removeDownload(id, deleteFile))}
            />
          ))}
        </Flex>
      ) : (
        <div className="dm-download-list">
          {visible.map((row) => (
            <div key={row.id} className="dm-download-row">
              <div className={`dm-file-badge ${statusBadgeClass(row.status)}`} aria-hidden="true">
                {statusIcon(row.status)}
              </div>
              <DownloadRowMeta row={row} speed={speeds[row.id] ?? 0} />
              <DownloadRowActions
                row={row}
                deleteFile={deleteFile}
                onPause={(id) => void act(() => pauseDownload(id))}
                onResume={(id) => void act(() => resumeDownload(id))}
                onReveal={(dest) => void act(() => revealPath(dest))}
                onRemove={(id) => void act(() => removeDownload(id, deleteFile))}
                onTranscribe={(item) => void handleTranscribeRow(item)}
              />
            </div>
          ))}
        </div>
      )}

      <MergeModal
        mergeTarget={mergeTarget}
        outputName={outputName}
        deleteSources={deleteSourcesOnMerge}
        merging={merging}
        onChangeName={setOutputName}
        onChangeDeleteSources={setDeleteSourcesOnMerge}
        onCancel={() => {
          if (!merging) setMergeTarget(null);
        }}
        onConfirm={() => void confirmMerge()}
      />
    </Flex>
  );
}
