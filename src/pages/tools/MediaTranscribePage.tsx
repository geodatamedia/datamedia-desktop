import {
  AudioOutlined,
  CopyOutlined,
  LinkOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import { Alert, App, Button, Flex, Input, Progress, Segmented } from "antd";
import { useEffect, useRef, useState } from "react";

import {
  createGatewayUploadUrl,
  enqueueGatewayTranscribe,
  isAuthError,
  pickMediaFile,
  pollGatewayTask,
  prepareAudioForTranscribe,
  uploadFileToPresignedUrl,
  type MediaFileInfo,
} from "../../api";
import { errorText, formatBytes } from "../../format";

function extractTranscriptText(
  taskResult: Record<string, unknown> | undefined,
): string {
  if (!taskResult) return "";
  for (const key of ["text", "transcript", "content"]) {
    const val = taskResult[key];
    if (typeof val === "string" && val.trim()) {
      return val.trim();
    }
  }
  if (Array.isArray(taskResult.segments)) {
    return taskResult.segments
      .map((seg) => {
        if (seg && typeof seg === "object") {
          const text = (seg as { text?: unknown }).text;
          return typeof text === "string" ? text.trim() : "";
        }
        return "";
      })
      .filter(Boolean)
      .join("\n");
  }
  return JSON.stringify(taskResult, null, 2);
}

export default function MediaTranscribePage({
  authed,
  onRequireLogin,
}: {
  authed: boolean;
  onRequireLogin: (reason?: string, afterLogin?: () => void) => void;
}) {
  const { message } = App.useApp();
  const [mode, setMode] = useState<"local" | "link">("local");
  const [urlInput, setUrlInput] = useState("");
  const [pickedFile, setPickedFile] = useState<MediaFileInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [percent, setPercent] = useState(0);
  const [stageText, setStageText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [transcript, setTranscript] = useState("");
  const abortRef = useRef<AbortController | null>(null);

  useEffect(() => {
    return () => {
      abortRef.current?.abort();
    };
  }, []);

  async function handlePickFile() {
    setError(null);
    try {
      const picked = await pickMediaFile([
        "mp4",
        "mov",
        "mkv",
        "mp3",
        "m4a",
        "wav",
        "flac",
        "aac",
      ]);
      if (picked) {
        setPickedFile(picked);
        setTranscript("");
      }
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function handleRunLink() {
    const raw = urlInput.trim();
    if (!raw) {
      setError("请先粘贴音视频链接");
      return;
    }
    if (!authed) {
      onRequireLogin("登录后即可使用云端音视频转文本服务");
      return;
    }

    abortRef.current?.abort();
    const controller = new AbortController();
    abortRef.current = controller;

    setBusy(true);
    setError(null);
    setTranscript("");
    setPercent(15);
    setStageText("正在提交在线转写任务...");

    try {
      const { task_id } = await enqueueGatewayTranscribe({
        url: raw,
        source: "link",
        benefit_code: "video_to_text_link",
      });
      setStageText("正在识别语音并生成文字稿...");
      const task = await pollGatewayTask(task_id, {
        signal: controller.signal,
        onProgress: (info) => setPercent(Math.max(25, info.percent || 45)),
      });
      const text = extractTranscriptText(task.task_result);
      setTranscript(text || "已完成识别，但未检测到有效语音内容。");
      setPercent(100);
      setStageText("转写完成");
    } catch (reason) {
      if (isAuthError(reason)) {
        onRequireLogin("请先登录 DataMedia 账号后再转写");
      } else {
        setError(errorText(reason));
      }
    } finally {
      setBusy(false);
    }
  }

  async function handleRunLocal() {
    if (!pickedFile) {
      setError("请先选择本地视频或音频文件");
      return;
    }
    if (!authed) {
      onRequireLogin("登录后即可使用本地抽取音频 + 云端识别转文本");
      return;
    }

    abortRef.current?.abort();
    const controller = new AbortController();
    abortRef.current = controller;

    setBusy(true);
    setError(null);
    setTranscript("");
    setPercent(10);
    setStageText("第 1 步：使用原生 FFmpeg 极速抽取轻量语音轨道...");

    try {
      const prepared = await prepareAudioForTranscribe(pickedFile.path);
      setPercent(35);
      setStageText(
        `第 2 步：已压缩至 ${formatBytes(prepared.fileSize)}，正在上传音频...`,
      );

      const uploadKey = `temp/local-transcribe/${Date.now()}-${prepared.filename}`;
      const presign = await createGatewayUploadUrl(
        uploadKey,
        prepared.contentType,
      );
      await uploadFileToPresignedUrl(
        prepared.tempPath,
        presign.url,
        prepared.contentType,
        true,
      );

      setPercent(55);
      setStageText("第 3 步：正在云端 AI 语音识别...");
      const fileMB = Math.max(1, Math.ceil(prepared.fileSize / (1024 * 1024)));
      const { task_id } = await enqueueGatewayTranscribe({
        url: presign.public_url,
        source: "upload",
        benefit_code: "audio_to_text",
        file_mb: fileMB,
      });

      const task = await pollGatewayTask(task_id, {
        signal: controller.signal,
        onProgress: (info) => setPercent(Math.max(60, info.percent || 75)),
      });
      const text = extractTranscriptText(task.task_result);
      setTranscript(text || "已完成识别，但未检测到有效语音内容。");
      setPercent(100);
      setStageText("转写完成");
    } catch (reason) {
      if (isAuthError(reason)) {
        onRequireLogin("请先登录 DataMedia 账号后再转写");
      } else {
        setError(errorText(reason));
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">音视频转文本</h1>
          <p className="dm-page-subtitle">
            本地视频先用原生 FFmpeg 抽取轻量化单声道音频再上传识别，节省 90% 流量并大幅提速。
          </p>
        </div>
      </div>

      <div className="dm-card">
        <Flex vertical gap={16}>
          <Segmented
            value={mode}
            disabled={busy}
            onChange={(v) => {
              setMode(v as "local" | "link");
              setError(null);
            }}
            options={[
              { label: "本地视频/音频转文本（先抽音再传）", value: "local" },
              { label: "在线链接转文本", value: "link" },
            ]}
          />

          {mode === "local" ? (
            <Flex vertical gap={12}>
              <Flex
                align="center"
                justify="space-between"
                gap={12}
                wrap
                style={{
                  padding: "14px 16px",
                  borderRadius: 12,
                  background: "var(--dm-surface-elevated)",
                  border: "1px dashed var(--dm-border-strong)",
                }}
              >
                <Flex align="center" gap={10} style={{ minWidth: 0 }}>
                  <AudioOutlined style={{ fontSize: 20, color: "var(--dm-accent)" }} />
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: 13.5,
                        fontWeight: 600,
                        color: "var(--dm-text)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {pickedFile ? pickedFile.filename : "请选择本地视频或音频文件"}
                    </div>
                    <div style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                      {pickedFile
                        ? `原文件大小 ${formatBytes(pickedFile.fileSize)} · 识别前自动本地抽取 16kHz 语音`
                        : "支持 MP4 / MOV / MKV / MP3 / M4A / WAV"}
                    </div>
                  </div>
                </Flex>
                <Flex gap={8}>
                  <Button disabled={busy} onClick={() => void handlePickFile()}>
                    选择文件
                  </Button>
                  <Button
                    type="primary"
                    icon={<ThunderboltOutlined />}
                    disabled={!pickedFile}
                    loading={busy}
                    onClick={() => void handleRunLocal()}
                  >
                    抽音并转写
                  </Button>
                </Flex>
              </Flex>
            </Flex>
          ) : (
            <Flex gap={10} wrap="nowrap">
              <Input
                size="large"
                prefix={<LinkOutlined style={{ color: "var(--dm-text-muted)" }} />}
                placeholder="粘贴在线视频或音频链接"
                value={urlInput}
                disabled={busy}
                onChange={(e) => setUrlInput(e.target.value)}
                onPressEnter={() => void handleRunLink()}
              />
              <Button
                type="primary"
                size="large"
                loading={busy}
                onClick={() => void handleRunLink()}
                style={{ flexShrink: 0 }}
              >
                开始转写
              </Button>
            </Flex>
          )}

          {busy ? (
            <Flex vertical gap={6}>
              <Progress percent={percent} size="small" />
              <span style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                {stageText}
              </span>
            </Flex>
          ) : null}

          {error ? <Alert type="error" showIcon title={error} /> : null}
        </Flex>
      </div>

      {transcript ? (
        <div className="dm-card">
          <Flex vertical gap={12}>
            <Flex align="center" justify="space-between">
              <span style={{ fontSize: 14, fontWeight: 700, color: "var(--dm-text)" }}>
                识别文字稿
              </span>
              <Button
                size="small"
                icon={<CopyOutlined />}
                onClick={() => {
                  void navigator.clipboard.writeText(transcript);
                  message.success("文字稿已复制到剪贴板");
                }}
              >
                复制全文
              </Button>
            </Flex>
            <Input.TextArea
              value={transcript}
              autoSize={{ minRows: 8, maxRows: 20 }}
              readOnly
            />
          </Flex>
        </div>
      ) : null}
    </Flex>
  );
}
