import { CloudDownloadOutlined } from "@ant-design/icons";
import { Alert, App, Button, Drawer, Flex, Select, Spin, Typography } from "antd";
import { useEffect, useMemo, useRef, useState } from "react";

import {
  episodeDownloadName,
  getCapabilities,
  getSettings,
  isAuthError,
  onAuthChange,
  pickVariant,
  resolveMedia,
  resolveMediaBatch,
  resolvePlanDownloadSources,
  startDownload,
  variantKey,
  variantLabel,
  type Capabilities,
  type DownloadRow,
  type Episode,
  type MediaVariant,
  type Page,
  type WorkDetail,
} from "../api";
import { errorText } from "../format";
import Poster from "../Poster";
import { trackEvent } from "../telemetry";
import EpisodeGrid from "./work/EpisodeGrid";
import EpisodeToolbar from "./work/EpisodeToolbar";
import {
  buildEpisodeChunks,
  buildStatusByFilename,
  EPISODE_CHUNK_SIZE,
  isNumericEpisodeGrid,
} from "./work/episodeUtils";

export default function WorkDrawer({
  open,
  work,
  loading,
  error,
  rows,
  onClose,
  onStarted,
  onNavigate,
}: {
  open: boolean;
  work: WorkDetail | null;
  loading: boolean;
  error: string | null;
  rows: DownloadRow[];
  onClose: () => void;
  onStarted: (row: DownloadRow) => void;
  onNavigate: (page: Page) => void;
}) {
  const { message } = App.useApp();
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [chunkIndex, setChunkIndex] = useState(0);
  const [rangeStart, setRangeStart] = useState<number | null>(1);
  const [rangeEnd, setRangeEnd] = useState<number | null>(20);
  const [quickBusyId, setQuickBusyId] = useState<string | null>(null);
  const [qualities, setQualities] = useState<MediaVariant[]>([]);
  const [qualityKey, setQualityKey] = useState("");
  const [caps, setCaps] = useState<Capabilities | null>(null);
  const [authTick, setAuthTick] = useState(0);
  const [batchProgress, setBatchProgress] = useState<{ done: number; total: number } | null>(null);
  const [batchError, setBatchError] = useState<string | null>(null);
  const lastClickedIndexRef = useRef<number | null>(null);
  const cancelBatchRef = useRef(false);

  const episodes = work?.episodes ?? [];
  const maxIndex = episodes.length ? episodes[episodes.length - 1].index : 1;

  useEffect(() => {
    setSelectedIds(new Set());
    setChunkIndex(0);
    setBatchError(null);
    setQuickBusyId(null);
    setQualities([]);
    setQualityKey("");
    setBatchProgress(null);
    lastClickedIndexRef.current = null;
    cancelBatchRef.current = false;
    if (work && work.episodes.length > 0) {
      setRangeStart(work.episodes[0].index);
      setRangeEnd(work.episodes[Math.min(19, work.episodes.length - 1)].index);
    } else {
      setRangeStart(1);
      setRangeEnd(20);
    }
  }, [work?.platform, work?.id]);

  function rememberQualities(plan: { url: string; variants?: MediaVariant[] }) {
    const list = plan.variants ?? [];
    if (list.length < 2) return;
    setQualities(list);
    setQualityKey((current) => {
      if (current && list.some((item) => variantKey(item) === current)) return current;
      const preferred = list.find((item) => item.url === plan.url) ?? list[0];
      return preferred ? variantKey(preferred) : "";
    });
  }

  useEffect(() => {
    return onAuthChange(() => setAuthTick((n) => n + 1));
  }, []);

  useEffect(() => {
    if (!open || !work) return;
    const episode = work.episodes.find((item) => !item.locked);
    let cancelled = false;
    getSettings()
      .then((settings) => {
        if (cancelled) return;
        if (!settings.accessToken) {
          setCaps(null);
          setQualities([]);
          return;
        }
        return getCapabilities().then((loadedCaps) => {
          if (cancelled) return;
          setCaps(loadedCaps);
          // 仅会员预取多清晰度，避免打开抽屉消耗免费用户每日单集体验次数。
          if (!loadedCaps.is_vip || !episode) {
            setQualities([]);
            return;
          }
          return resolveMedia(work.platform, work.id, episode.id).then((plan) => {
            if (!cancelled) rememberQualities(plan);
          });
        });
      })
      .catch(() => {
        if (!cancelled) {
          setCaps(null);
          setQualities([]);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [open, work, authTick]);

  const statusByFilename = useMemo(() => buildStatusByFilename(rows), [rows]);
  const workQueueCount = useMemo(() => {
    if (!work) return 0;
    const prefix = `${work.title}-第`;
    return rows.filter((row) => row.filename.startsWith(prefix)).length;
  }, [rows, work]);

  const chunks = useMemo(() => buildEpisodeChunks(episodes), [episodes]);
  const safeChunkIndex = Math.min(chunkIndex, Math.max(0, chunks.length - 1));
  const visibleEpisodes = chunks[safeChunkIndex]?.episodes ?? episodes;
  const unlockedAll = useMemo(() => episodes.filter((ep) => !ep.locked), [episodes]);
  const unlockedVisible = useMemo(() => visibleEpisodes.filter((ep) => !ep.locked), [visibleEpisodes]);
  const numericGrid = useMemo(() => isNumericEpisodeGrid(episodes), [episodes]);

  const isQueueing = batchProgress !== null;
  const allVisibleSelected = unlockedVisible.length > 0 && unlockedVisible.every((ep) => selectedIds.has(ep.id));
  const allEpisodesSelected = unlockedAll.length > 0 && unlockedAll.every((ep) => selectedIds.has(ep.id));

  const episodeNote = work
    ? work.episodes.length < work.episodeCount
      ? `已获取 ${work.episodes.length} / ${work.episodeCount} 集`
      : `共 ${work.episodes.length} 集`
    : null;

  function toggleEpisode(ep: Episode, shiftKey: boolean) {
    if (ep.locked || isQueueing) return;
    const globalIdx = episodes.findIndex((item) => item.id === ep.id);
    if (globalIdx === -1) return;

    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (shiftKey && lastClickedIndexRef.current !== null) {
        const start = Math.min(lastClickedIndexRef.current, globalIdx);
        const end = Math.max(lastClickedIndexRef.current, globalIdx);
        const shouldSelect = !prev.has(ep.id);
        for (let i = start; i <= end; i += 1) {
          const item = episodes[i];
          if (item && !item.locked) {
            if (shouldSelect) next.add(item.id);
            else next.delete(item.id);
          }
        }
      } else if (next.has(ep.id)) {
        next.delete(ep.id);
      } else {
        next.add(ep.id);
      }
      return next;
    });
    lastClickedIndexRef.current = globalIdx;
  }

  function applyRange() {
    if (isQueueing || rangeStart === null || rangeEnd === null) return;
    const low = Math.min(rangeStart, rangeEnd);
    const high = Math.max(rangeStart, rangeEnd);
    const matched = unlockedAll.filter((ep) => ep.index >= low && ep.index <= high);
    if (!matched.length) return message.warning("该区间内没有可下载分集");

    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const ep of matched) next.add(ep.id);
      return next;
    });
    const firstMatchChunk = Math.floor(episodes.findIndex((ep) => ep.id === matched[0].id) / EPISODE_CHUNK_SIZE);
    if (firstMatchChunk >= 0) setChunkIndex(firstMatchChunk);
  }

  async function quickDownloadOne(ep: Episode) {
    if (!work || ep.locked || quickBusyId !== null || isQueueing) return;
    setBatchError(null);
    setQuickBusyId(ep.id);
    try {
      const plan = await resolveMedia(work.platform, work.id, ep.id);
      rememberQualities(plan);
      const chosen = pickVariant(plan, qualityKey);
      const target = resolvePlanDownloadSources(plan, chosen);
      const row = await startDownload(
        target.url,
        episodeDownloadName(work.title, ep.index, chosen.definition),
        target.headers,
        chosen.contentKey,
        target.fallbacks,
      );
      onStarted(row);
      trackEvent("episode_download", {
        eventType: "action",
        target: "work.quick_download",
        label: `${work.title} ${ep.title}`,
        props: {
          platform: work.platform,
          workId: work.id,
          title: work.title,
          episodeIndex: ep.index,
          count: 1,
          mode: "single",
        },
      });
      message.success(`「${ep.title}」已开始下载`);
    } catch (reason) {
      if (!isAuthError(reason)) {
        setBatchError(errorText(reason));
      }
    } finally {
      setQuickBusyId(null);
    }
  }

  async function runBatchDownload() {
    if (!work || selectedIds.size === 0 || isQueueing || quickBusyId !== null) return;
    const targets = episodes.filter((ep) => !ep.locked && selectedIds.has(ep.id)).sort((a, b) => a.index - b.index);
    if (!targets.length) return;

    if (targets.length === 1) {
      await quickDownloadOne(targets[0]);
      setSelectedIds(new Set());
      return;
    }

    const settings = await getSettings().catch(() => null);
    if (!settings?.accessToken) {
      void getCapabilities().catch(() => undefined);
      return;
    }

    if (!caps?.features.includes("batch.select")) {
      const freeQuota = caps?.free_daily_resolves ?? 0;
      setBatchError(
        freeQuota > 0
          ? `多集批量下载为会员专属权益，单集可点击分集按钮免费体验（每日 ${freeQuota} 集）。`
          : "多集批量下载为会员专属权益，请先开通会员后使用。",
      );
      return;
    }

    cancelBatchRef.current = false;
    setBatchError(null);
    setBatchProgress({ done: 0, total: targets.length });

    const chunkSize = Math.max(1, Math.min(caps.max_batch_select || 20, 50));
    let succeeded = 0;
    let firstFailure: string | null = null;
    let failedCount = 0;
    let processed = 0;

    for (let offset = 0; offset < targets.length; offset += chunkSize) {
      if (cancelBatchRef.current) break;
      const slice = targets.slice(offset, offset + chunkSize);
      const byId = new Map(slice.map((ep) => [ep.id, ep]));
      try {
        const res = await resolveMediaBatch(
          work.platform,
          work.id,
          slice.map((ep) => ep.id),
        );
        for (const item of res.items) {
          const ep = byId.get(item.episode_id);
          if (!ep) continue;
          if (!item.ok || !item.plan) {
            failedCount += 1;
            if (!firstFailure) firstFailure = `${ep.title}：${item.error || "解析失败"}`;
            continue;
          }
          rememberQualities(item.plan);
          const chosen = pickVariant(item.plan, qualityKey);
          const target = resolvePlanDownloadSources(item.plan, chosen);
          try {
            const row = await startDownload(
              target.url,
              episodeDownloadName(work.title, ep.index, chosen.definition),
              target.headers,
              chosen.contentKey,
              target.fallbacks,
            );
            onStarted(row);
            succeeded += 1;
            setSelectedIds((prev) => {
              const next = new Set(prev);
              next.delete(ep.id);
              return next;
            });
          } catch (dlErr) {
            failedCount += 1;
            if (!firstFailure) firstFailure = `${ep.title}：${errorText(dlErr)}`;
          }
        }
      } catch (reason) {
        failedCount += slice.length;
        if (!firstFailure) firstFailure = errorText(reason);
      }
      processed += slice.length;
      setBatchProgress({ done: processed, total: targets.length });
    }

    const cancelled = cancelBatchRef.current;
    setBatchProgress(null);

    trackEvent("episode_download", {
      eventType: "action",
      target: "work.batch_download",
      label: work.title,
      props: {
        platform: work.platform,
        workId: work.id,
        title: work.title,
        requested: targets.length,
        succeeded,
        failed: failedCount,
        cancelled,
        mode: "batch",
      },
    });

    if (cancelled) {
      if (succeeded > 0) message.info(`已暂停批量入队，已成功加入 ${succeeded} 集`);
    } else if (failedCount === 0) {
      message.success(`已将 ${succeeded} 集加入下载队列`);
    } else {
      setBatchError(`已入队 ${succeeded} 集，${failedCount} 集失败${firstFailure ? `（${firstFailure}）` : ""}`);
    }
  }

  function handleClose() {
    cancelBatchRef.current = true;
    onClose();
  }

  return (
    <Drawer
      title={work?.title ?? "作品详情"}
      open={open}
      onClose={handleClose}
      size={540}
      destroyOnHidden
      footer={
        work ? (
          <Flex align="center" justify="space-between" gap={12} wrap>
            <Flex align="center" gap={10}>
              {isQueueing ? (
                <>
                  <span className="tabular-nums" style={{ fontSize: 13, fontWeight: 600, color: "var(--dm-accent)" }}>
                    正在入队 {batchProgress.done} / {batchProgress.total}
                  </span>
                  <Button size="small" onClick={() => (cancelBatchRef.current = true)}>
                    停止
                  </Button>
                </>
              ) : (
                <>
                  <span className="tabular-nums" style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                    已选 <strong style={{ color: "var(--dm-text)" }}>{selectedIds.size}</strong> 集
                  </span>
                  {workQueueCount > 0 ? (
                    <Button
                      type="link"
                      size="small"
                      style={{ paddingInline: 4 }}
                      onClick={() => {
                        handleClose();
                        onNavigate("list");
                      }}
                    >
                      去下载列表 ({workQueueCount})
                    </Button>
                  ) : null}
                </>
              )}
            </Flex>

            <Flex gap={8}>
              <Button onClick={handleClose}>关闭</Button>
              <Button
                type="primary"
                icon={<CloudDownloadOutlined />}
                loading={isQueueing}
                disabled={selectedIds.size === 0 || quickBusyId !== null}
                onClick={() => void runBatchDownload()}
              >
                {selectedIds.size > 0 ? `批量下载 (${selectedIds.size})` : "批量下载"}
              </Button>
            </Flex>
          </Flex>
        ) : null
      }
    >
      <Flex vertical gap={16}>
        {error ? <Alert type="error" showIcon title={error} /> : null}
        {batchError ? <Alert type="warning" showIcon title={batchError} /> : null}

        {loading ? (
          <Flex vertical align="center" justify="center" gap={12} style={{ padding: "64px 16px" }}>
            <Spin size="large" />
            <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>正在读取作品与分集...</span>
          </Flex>
        ) : null}

        {work ? (
          <>
            <div
              style={{
                display: "flex",
                gap: 14,
                padding: 14,
                borderRadius: 14,
                background: "var(--dm-surface-elevated)",
                border: "1px solid var(--dm-border)",
              }}
            >
              <Poster src={work.cover} alt={work.title} width={78} height={110} shadow radius={10} />
              <Flex vertical gap={7} style={{ flex: 1, minWidth: 0 }}>
                <div style={{ fontFamily: "var(--dm-font-caption)", fontSize: 15.5, fontWeight: 700, color: "var(--dm-text)", lineHeight: 1.35 }}>
                  {work.title}
                </div>
                <div className="dm-badge-row">
                  {episodeNote ? <span className="dm-chip is-accent tabular-nums">{episodeNote}</span> : null}
                  {workQueueCount > 0 ? <span className="dm-chip tabular-nums">已在队列 {workQueueCount} 集</span> : null}
                </div>
                {qualities.length > 1 ? (
                  <Flex align="center" gap={8}>
                    <span style={{ fontSize: 12, color: "var(--dm-text-muted)" }}>清晰度</span>
                    <Select
                      size="small"
                      value={qualityKey}
                      disabled={isQueueing || quickBusyId !== null}
                      style={{ minWidth: 220 }}
                      options={qualities.map((item) => ({ value: variantKey(item), label: variantLabel(item) }))}
                      onChange={setQualityKey}
                    />
                  </Flex>
                ) : null}
                {work.description ? (
                  <Typography.Paragraph
                    type="secondary"
                    ellipsis={{ rows: 2, expandable: true, symbol: "展开" }}
                    style={{ margin: 0, fontSize: 12.5, lineHeight: 1.55 }}
                  >
                    {work.description}
                  </Typography.Paragraph>
                ) : null}
              </Flex>
            </div>

            <EpisodeToolbar
              chunks={chunks}
              safeChunkIndex={safeChunkIndex}
              selectedIds={selectedIds}
              unlockedCount={unlockedAll.length}
              allVisibleSelected={allVisibleSelected}
              allEpisodesSelected={allEpisodesSelected}
              isQueueing={isQueueing}
              rangeStart={rangeStart}
              rangeEnd={rangeEnd}
              maxIndex={maxIndex}
              onToggleVisibleChunk={() => {
                if (isQueueing) return;
                setSelectedIds((prev) => {
                  const next = new Set(prev);
                  for (const ep of unlockedVisible) {
                    if (allVisibleSelected) next.delete(ep.id);
                    else next.add(ep.id);
                  }
                  return next;
                });
              }}
              onToggleAll={() => {
                if (isQueueing) return;
                setSelectedIds(allEpisodesSelected ? new Set() : new Set(unlockedAll.map((ep) => ep.id)));
              }}
              onClearSelection={() => setSelectedIds(new Set())}
              onChangeRangeStart={setRangeStart}
              onChangeRangeEnd={setRangeEnd}
              onApplyRange={applyRange}
              onSelectChunk={setChunkIndex}
            />

            <EpisodeGrid
              episodes={visibleEpisodes}
              dramaTitle={work.title}
              numericGrid={numericGrid}
              selectedIds={selectedIds}
              statusByFilename={statusByFilename}
              isQueueing={isQueueing}
              quickBusyId={quickBusyId}
              onToggleEpisode={toggleEpisode}
              onQuickDownload={(ep) => void quickDownloadOne(ep)}
            />
          </>
        ) : null}
      </Flex>
    </Drawer>
  );
}
