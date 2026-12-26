/**
 * 本地持久化转文本后台队列：
 * - 统一承接「短剧剧集」「直播录制 / 实时切片」「本地音视频文件」；
 * - 最多 2 路并发，每步进度实时写回本地 SQLite，切页面不中断；
 * - 复用内置轻量音频提取 + 云端转写接口，若未登录或云端接口暂未开通会给出清晰提示并支持一键重试。
 */

import {
  createGatewayUploadUrl,
  enqueueGatewayTranscribe,
  isAuthError,
  isDesktop,
  onLiveRecordReady,
  pollGatewayTask,
  prepareAudioForTranscribe,
  transcribeClearCompleted,
  transcribeEnqueueTasks,
  transcribeListTasks,
  transcribeRemoveTask,
  transcribeUpdateTask,
  uploadFileToPresignedUrl,
  type EnqueueTranscribeItem,
  type TranscribeTaskRow,
} from "../api";
import { errorText } from "../format";

const MAX_CONCURRENCY = 2;

type Listener = (tasks: TranscribeTaskRow[]) => void;

function extractTranscript(result: Record<string, unknown> | undefined): {
  text: string;
  segmentsJson: string;
} {
  if (!result) return { text: "", segmentsJson: "[]" };
  const segments = Array.isArray(result.segments) ? result.segments : [];
  let text = "";
  for (const key of ["text", "transcript", "content"]) {
    const val = result[key];
    if (typeof val === "string" && val.trim()) {
      text = val.trim();
      break;
    }
  }
  if (!text && segments.length > 0) {
    text = segments
      .map((seg) =>
        seg && typeof seg === "object" && typeof (seg as { text?: unknown }).text === "string"
          ? ((seg as { text: string }).text || "").trim()
          : "",
      )
      .filter(Boolean)
      .join("\n");
  }
  return {
    text,
    segmentsJson: JSON.stringify(segments),
  };
}

class LocalTranscribeQueue {
  private tasks: TranscribeTaskRow[] = [];
  private listeners = new Set<Listener>();
  private running = new Set<string>();
  private initialized = false;

  async init() {
    if (this.initialized || !isDesktop) return;
    this.initialized = true;
    await this.refresh();

    // 重启后把中断在中间态的任务恢复为排队中
    const interrupted = this.tasks.filter((t) =>
      ["preparing", "uploading", "transcribing"].includes(t.status),
    );
    for (const item of interrupted) {
      await transcribeUpdateTask({
        id: item.id,
        status: "queued",
        percent: 0,
        error: null,
      });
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
    await transcribeUpdateTask({
      id,
      status: "queued",
      percent: 0,
      error: null,
    });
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

  private async patchTask(
    id: string,
    patch: {
      status: string;
      percent: number;
      durationSec?: number | null;
      transcript?: string | null;
      segmentsJson?: string | null;
      error?: string | null;
    },
  ) {
    const updated = await transcribeUpdateTask({ id, ...patch });
    if (updated) {
      this.tasks = this.tasks.map((t) => (t.id === id ? updated : t));
      this.emit();
    }
  }

  private async runOne(task: TranscribeTaskRow) {
    try {
      await this.patchTask(task.id, { status: "preparing", percent: 15, error: null });
      const prepared = await prepareAudioForTranscribe(task.filePath);

      await this.patchTask(task.id, { status: "uploading", percent: 35, error: null });
      const uploadTicket = await createGatewayUploadUrl(
        prepared.filename,
        prepared.contentType,
      );
      await uploadFileToPresignedUrl(
        prepared.tempPath,
        uploadTicket.url,
        prepared.contentType,
        true,
      );

      await this.patchTask(task.id, { status: "transcribing", percent: 55, error: null });
      const fileMb = Number((prepared.fileSize / (1024 * 1024)).toFixed(2));
      const { task_id } = await enqueueGatewayTranscribe({
        url: uploadTicket.public_url,
        source: "upload",
        benefit_code: "audio_to_text",
        file_mb: fileMb,
      });

      const done = await pollGatewayTask(task_id, {
        onProgress: (info) => {
          const pct = Math.min(95, Math.max(55, info.percent || 70));
          void this.patchTask(task.id, { status: "transcribing", percent: pct, error: null });
        },
      });

      const { text, segmentsJson } = extractTranscript(done.task_result);
      await this.patchTask(task.id, {
        status: "completed",
        percent: 100,
        transcript: text || "已完成识别，未检测到有效语音内容。",
        segmentsJson,
        error: null,
      });
    } catch (reason) {
      let friendly = errorText(reason);
      if (isAuthError(reason)) {
        friendly = "请先登录左下角账号后再重试转文本";
      } else if (friendly.includes("404")) {
        friendly = "云端转写服务尚未开启，开通后点击「重试」即可继续";
      }
      await this.patchTask(task.id, {
        status: "failed",
        percent: 0,
        error: friendly,
      });
    }
  }
}

export const transcribeQueue = new LocalTranscribeQueue();
