/**
 * 可扩展转写引擎适配器：
 * 后续新增第三方 API / SenseVoice / FunASR 等引擎时，只需实现
 * TranscribeProviderAdapter 并注册到 TRANSCRIBE_PROVIDERS 即可。
 */

import {
  createGatewayUploadUrl,
  enqueueGatewayTranscribe,
  isAuthError,
  pollGatewayTask,
  prepareAudioForTranscribe,
  transcribeLocalTinyAsr,
  transcribeLocalWhisper,
  uploadFileToPresignedUrl,
  type TranscribeProvider,
  type TranscribeTaskRow,
} from "../../api";
import { errorText } from "../../format";

export interface TranscribeProgressPatch {
  status: string;
  percent: number;
  durationSec?: number | null;
  transcript?: string | null;
  segmentsJson?: string | null;
  error?: string | null;
}

export interface TranscribeProviderContext {
  onProgress: (patch: TranscribeProgressPatch) => Promise<void>;
}

export interface TranscribeProviderOutput {
  transcript: string;
  segmentsJson: string;
  durationSec?: number | null;
}

export interface TranscribeProviderAdapter {
  id: TranscribeProvider;
  run: (task: TranscribeTaskRow, ctx: TranscribeProviderContext) => Promise<TranscribeProviderOutput>;
  formatError?: (reason: unknown) => string;
}

function extractGatewayTranscript(result: Record<string, unknown> | undefined): {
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
  return { text, segmentsJson: JSON.stringify(segments) };
}

const cloudProvider: TranscribeProviderAdapter = {
  id: "cloud",
  async run(task, ctx) {
    await ctx.onProgress({ status: "preparing", percent: 15, error: null });
    const prepared = await prepareAudioForTranscribe(task.filePath);

    await ctx.onProgress({ status: "uploading", percent: 35, error: null });
    const uploadTicket = await createGatewayUploadUrl(prepared.filename, prepared.contentType);
    await uploadFileToPresignedUrl(prepared.tempPath, uploadTicket.url, prepared.contentType, true);

    await ctx.onProgress({ status: "transcribing", percent: 55, error: null });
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
        void ctx.onProgress({ status: "transcribing", percent: pct, error: null });
      },
    });

    const { text, segmentsJson } = extractGatewayTranscript(done.task_result);
    return {
      transcript: text || "已完成识别，未检测到有效语音内容。",
      segmentsJson,
    };
  },
  formatError(reason) {
    const friendly = errorText(reason);
    if (isAuthError(reason)) {
      return "请先登录左下角账号后再重试云端转文本，或切换为「本地 Whisper」免费离线转写";
    }
    if (friendly.includes("404")) {
      return "云端转写服务尚未开启，可切换为「本地 Whisper」离线转写或稍后重试";
    }
    return friendly;
  },
};

const localWhisperProvider: TranscribeProviderAdapter = {
  id: "local",
  async run(task, ctx) {
    await ctx.onProgress({ status: "preparing", percent: 12, error: null });
    const result = await transcribeLocalWhisper(task.id, task.filePath);
    return {
      transcript: result.text || "已完成本地识别，未检测到有效语音内容。",
      segmentsJson: result.segmentsJson || "[]",
      durationSec: result.durationSec || null,
    };
  },
};

const localTinyAsrProvider: TranscribeProviderAdapter = {
  id: "tinyasr",
  async run(task, ctx) {
    await ctx.onProgress({ status: "preparing", percent: 12, error: null });
    const result = await transcribeLocalTinyAsr(task.id, task.filePath);
    return {
      transcript: result.text || "已完成 TinyASR 识别，未检测到有效语音内容。",
      segmentsJson: result.segmentsJson || "[]",
      durationSec: result.durationSec || null,
    };
  },
};

export const TRANSCRIBE_PROVIDERS: Record<TranscribeProvider, TranscribeProviderAdapter> = {
  cloud: cloudProvider,
  tinyasr: localTinyAsrProvider,
  local: localWhisperProvider,
};

export function resolveTranscribeProvider(id: string | undefined): TranscribeProviderAdapter {
  if (id === "tinyasr") return TRANSCRIBE_PROVIDERS.tinyasr;
  if (id === "local") return TRANSCRIBE_PROVIDERS.local;
  return TRANSCRIBE_PROVIDERS.cloud;
}
