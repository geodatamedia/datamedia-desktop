/**
 * 全局后台批量解析入队管理器：
 * - 点击「批量下载」后立刻释放剧集抽屉，不再阻塞用户界面；
 * - 后台以 2 路温和并发 + 自动退避重试解析每集播放地址并提交原生下载器；
 * - 支持取消、失败集一键重试，并在「下载列表」顶部实时展示后台入队进度。
 */

import {
  episodeDownloadName,
  isAuthError,
  notifyAuthRequired,
  pickVariant,
  resolveMedia,
  resolvePlanDownloadSources,
  startDownload,
  type DownloadRow,
  type Episode,
  type MediaPlan,
} from "../api";
import { errorText } from "../format";
import { trackEvent } from "../telemetry";

const RESOLVE_CONCURRENCY = 2;
const PACING_MS = 180;

export interface BatchDownloadJob {
  id: string;
  platform: string;
  workId: string;
  workTitle: string;
  qualityKey: string;
  total: number;
  done: number;
  succeeded: number;
  failedEpisodes: Episode[];
  status: "running" | "completed" | "cancelled";
  lastError: string | null;
  createdAt: number;
}

export interface EnqueueBatchParams {
  platform: string;
  workId: string;
  workTitle: string;
  qualityKey: string;
  episodes: Episode[];
  prefetchedFirstPlan?: MediaPlan | null;
}

type Listener = (jobs: BatchDownloadJob[]) => void;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

class BatchDownloadQueue {
  private jobs: BatchDownloadJob[] = [];
  private listeners = new Set<Listener>();
  private cancelledIds = new Set<string>();
  private onRowStarted: ((row: DownloadRow) => void) | null = null;

  setOnRowStarted(cb: (row: DownloadRow) => void) {
    this.onRowStarted = cb;
  }

  getJobs(): BatchDownloadJob[] {
    return this.jobs;
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    listener(this.jobs);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit() {
    const snap = this.jobs.slice();
    for (const fn of this.listeners) {
      fn(snap);
    }
  }

  private patchJob(id: string, updater: (job: BatchDownloadJob) => BatchDownloadJob) {
    this.jobs = this.jobs.map((j) => (j.id === id ? updater(j) : j));
    this.emit();
  }

  enqueue(params: EnqueueBatchParams): string {
    const id = `batch-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const job: BatchDownloadJob = {
      id,
      platform: params.platform,
      workId: params.workId,
      workTitle: params.workTitle,
      qualityKey: params.qualityKey,
      total: params.episodes.length,
      done: 0,
      succeeded: 0,
      failedEpisodes: [],
      status: "running",
      lastError: null,
      createdAt: Date.now(),
    };
    this.jobs = [job, ...this.jobs].slice(0, 12);
    this.emit();
    void this.runJob(id, params);
    return id;
  }

  cancel(id: string) {
    this.cancelledIds.add(id);
    this.patchJob(id, (j) =>
      j.status === "running" ? { ...j, status: "cancelled" } : j,
    );
  }

  dismiss(id: string) {
    this.cancelledIds.delete(id);
    this.jobs = this.jobs.filter((j) => j.id !== id);
    this.emit();
  }

  retryFailed(id: string): string | null {
    const existing = this.jobs.find((j) => j.id === id);
    if (!existing || existing.failedEpisodes.length === 0) return null;
    const episodes = existing.failedEpisodes.slice();
    this.dismiss(id);
    return this.enqueue({
      platform: existing.platform,
      workId: existing.workId,
      workTitle: existing.workTitle,
      qualityKey: existing.qualityKey,
      episodes,
    });
  }

  private async resolveWithRetry(
    jobId: string,
    platform: string,
    workId: string,
    episodeId: string,
  ): Promise<MediaPlan> {
    let lastErr: unknown;
    for (let attempt = 0; attempt < 3; attempt += 1) {
      if (this.cancelledIds.has(jobId)) {
        throw new Error("已取消");
      }
      if (attempt > 0) {
        await sleep(attempt === 1 ? 650 : 1500);
      }
      try {
        return await resolveMedia(platform, workId, episodeId);
      } catch (err) {
        if (isAuthError(err)) throw err;
        lastErr = err;
      }
    }
    throw lastErr;
  }

  private async runJob(jobId: string, params: EnqueueBatchParams) {
    const { platform, workId, workTitle, qualityKey, episodes, prefetchedFirstPlan } = params;
    let cursor = 0;
    let authAborted = false;

    const worker = async (workerIdx: number) => {
      if (workerIdx > 0) {
        await sleep(PACING_MS);
      }
      while (!this.cancelledIds.has(jobId) && !authAborted) {
        const idx = cursor;
        cursor += 1;
        if (idx >= episodes.length) break;
        const ep = episodes[idx];

        if (idx > 0) {
          await sleep(PACING_MS);
        }

        try {
          const plan =
            idx === 0 && prefetchedFirstPlan
              ? prefetchedFirstPlan
              : await this.resolveWithRetry(jobId, platform, workId, ep.id);
          if (this.cancelledIds.has(jobId)) break;

          const chosen = pickVariant(plan, qualityKey);
          const target = resolvePlanDownloadSources(plan, chosen);
          const row = await startDownload(
            target.url,
            episodeDownloadName(workTitle, ep.index, chosen.definition),
            target.headers,
            chosen.contentKey,
            target.fallbacks,
          );
          this.onRowStarted?.(row);
          this.patchJob(jobId, (j) => ({
            ...j,
            done: j.done + 1,
            succeeded: j.succeeded + 1,
          }));
        } catch (reason) {
          if (this.cancelledIds.has(jobId)) break;
          if (isAuthError(reason)) {
            authAborted = true;
            this.cancelledIds.add(jobId);
            notifyAuthRequired("登录已过期，请重新登录后继续批量下载");
            this.patchJob(jobId, (j) => ({
              ...j,
              status: "cancelled",
              lastError: "登录已过期",
            }));
            break;
          }
          const errMsg = `${ep.title}：${errorText(reason)}`;
          this.patchJob(jobId, (j) => ({
            ...j,
            done: j.done + 1,
            failedEpisodes: [...j.failedEpisodes, ep],
            lastError: j.lastError || errMsg,
          }));
        }
      }
    };

    const workers = Array.from(
      { length: Math.min(RESOLVE_CONCURRENCY, Math.max(1, episodes.length)) },
      (_, i) => worker(i),
    );
    await Promise.all(workers);

    const cancelled = this.cancelledIds.has(jobId);
    this.cancelledIds.delete(jobId);

    const finalJob = this.jobs.find((j) => j.id === jobId);
    if (finalJob) {
      this.patchJob(jobId, (j) => ({
        ...j,
        status: cancelled ? "cancelled" : "completed",
      }));
      trackEvent("episode_download", {
        eventType: "action",
        target: "work.batch_download",
        label: workTitle,
        props: {
          platform,
          workId,
          title: workTitle,
          requested: episodes.length,
          succeeded: finalJob.succeeded,
          failed: finalJob.failedEpisodes.length,
          cancelled,
          mode: "batch_background",
        },
      });
    }
  }
}

export const batchDownloadQueue = new BatchDownloadQueue();
