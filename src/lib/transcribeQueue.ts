/**
 * 本地持久化转文本后台队列：
 * - 统一承接「短剧剧集」「直播录制 / 实时切片」「本地音视频文件」；
 * - 最多 2 路并发，每步进度实时写回本地 SQLite，切页面不中断；
 * - 通过 TRANSCRIBE_PROVIDERS 策略适配器按当前引擎分发执行，方便扩展更多转写引擎。
 */

import {
  isDesktop,
  onLiveRecordReady,
  onTranscribeLiveUpdated,
  onWhisperTranscribeProgress,
  transcribeClearCompleted,
  transcribeEnqueueTasks,
  transcribeListTasks,
  transcribeRemoveTask,
  transcribeUpdateTask,
  whisperGetStatus,
  type EnqueueTranscribeItem,
  type TranscribeTaskRow,
} from "../api";
import { errorText } from "../format";
import {
  resolveTranscribeProvider,
  type TranscribeProgressPatch,
} from "./transcribe/providers";

const MAX_CONCURRENCY = 2;

type Listener = (tasks: TranscribeTaskRow[]) => void;

class LocalTranscribeQueue {
  private tasks: TranscribeTaskRow[] = [];
  private listeners = new Set<Listener>();
  private running = new Set<string>();
  private initialized = false;

  async init() {
    if (this.initialized || !isDesktop) return;
    this.initialized = true;
    await this.refresh();

    // 重启后把中断在中间态的普通文件任务恢复为排队中（实时流式任务若无文件路径则标记已完成）
    const interrupted = this.tasks.filter((t) =>
      ["preparing", "uploading", "transcribing"].includes(t.status),
    );
    for (const item of interrupted) {
      if (!item.filePath && item.sourceType === "live") {
        await transcribeUpdateTask({
          id: item.id,
          status: item.transcript.trim() ? "completed" : "failed",
          percent: item.transcript.trim() ? 100 : 0,
          error: item.transcript.trim() ? null : "应用重启导致实时字幕会话中断",
        });
      } else {
        await transcribeUpdateTask({
          id: item.id,
          status: "queued",
          percent: 0,
          error: null,
        });
      }
    }
    if (interrupted.length > 0) {
      await this.refresh();
    }

    // 自动承接直播间的「下播自动转」和「边播边转（每分钟切片）」事件
    void onLiveRecordReady((payload) => {
      void this.enqueue([
        {
          sourceType: "live",
          sourceRef: payload.roomKey,
          title: payload.title || `${payload.anchorName} 直播口播`,
          filePath: payload.filePath,
        },
      ]);
    });

    // 监听 TinyASR 直播实时字幕落盘事件，同步刷新任务列表
    void onTranscribeLiveUpdated(() => {
      void this.refresh();
    });

    // 监听本地 Whisper / TinyASR 离线转写进度
    void onWhisperTranscribeProgress((payload) => {
      if (!this.running.has(payload.taskId)) return;
      const pct = Math.min(95, Math.max(15, payload.percent || 25));
      void this.patchTask(payload.taskId, {
        status: pct < 25 ? "preparing" : "transcribing",
        percent: pct,
        error: null,
      });
    });

    this.pump();
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    listener(this.tasks);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit() {
    for (const fn of this.listeners) {
      fn(this.tasks);
    }
  }

  async refresh(): Promise<TranscribeTaskRow[]> {
    if (!isDesktop) return [];
    this.tasks = await transcribeListTasks();
    this.emit();
    return this.tasks;
  }

  async enqueue(items: EnqueueTranscribeItem[]): Promise<TranscribeTaskRow[]> {
    if (!isDesktop || items.length === 0) return [];
    const created = await transcribeEnqueueTasks(items);
    await this.refresh();
    this.pump();
    return created;
  }

  async retry(id: string): Promise<void> {
    if (!isDesktop) return;
    await transcribeUpdateTask({ id, status: "queued", percent: 0, error: null });
    await this.refresh();
    this.pump();
  }

  async remove(id: string): Promise<void> {
    if (!isDesktop) return;
    await transcribeRemoveTask(id);
    await this.refresh();
  }

  async clearCompleted(): Promise<number> {
    if (!isDesktop) return 0;
    const n = await transcribeClearCompleted();
    await this.refresh();
    return n;
  }

  private pump() {
    if (!isDesktop) return;
    while (this.running.size < MAX_CONCURRENCY) {
      const next = this.tasks.find(
        (t) => t.status === "queued" && !this.running.has(t.id),
      );
      if (!next) break;
      this.running.add(next.id);
      void this.runOne(next).finally(() => {
        this.running.delete(next.id);
        this.pump();
      });
    }
  }

  private async patchTask(id: string, patch: TranscribeProgressPatch) {
    const updated = await transcribeUpdateTask({ id, ...patch });
    if (updated) {
      this.tasks = this.tasks.map((t) => (t.id === id ? updated : t));
      this.emit();
    }
  }

  private async runOne(task: TranscribeTaskRow) {
    const whisperStatus = await whisperGetStatus().catch(() => null);
    const provider = resolveTranscribeProvider(whisperStatus?.config.provider);

    try {
      const output = await provider.run(task, {
        onProgress: (patch) => this.patchTask(task.id, patch),
      });
      await this.patchTask(task.id, {
        status: "completed",
        percent: 100,
        durationSec: output.durationSec ?? null,
        transcript: output.transcript,
        segmentsJson: output.segmentsJson,
        error: null,
      });
    } catch (reason) {
      const friendly = provider.formatError ? provider.formatError(reason) : errorText(reason);
      await this.patchTask(task.id, {
        status: "failed",
        percent: 0,
        error: friendly,
      });
    }
  }
}

export const transcribeQueue = new LocalTranscribeQueue();
