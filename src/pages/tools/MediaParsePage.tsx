import {
  CloudDownloadOutlined,
  LinkOutlined,
} from "@ant-design/icons";
import { Alert, App, Button, Flex, Input, Progress } from "antd";
import { useEffect, useRef, useState } from "react";

import {
  enqueueGatewayParse,
  isAuthError,
  pollGatewayTask,
  startDownload,
  type DownloadRow,
  type Page,
} from "../../api";
import { errorText } from "../../format";

interface ParsedMediaView {
  title: string;
  coverUrl: string;
  videoUrl: string;
  images: string[];
}

function normalizeGatewayParseResult(
  taskResult: Record<string, unknown> | undefined,
): ParsedMediaView {
  const result = taskResult ?? {};
  const nestedVideo =
    result.video && typeof result.video === "object"
      ? (result.video as Record<string, unknown>)
      : null;

  const streamsRaw = (nestedVideo?.streams ?? result.streams) as unknown;
  const streams = Array.isArray(streamsRaw)
    ? (streamsRaw as Array<{ url?: string; type?: string }>)
    : [];
  const stream = streams.find(
    (item) => (item.type || "video") !== "audio" && item.url,
  );

  const rawVideoUrl =
    (typeof nestedVideo?.play_url === "string" ? nestedVideo.play_url : "") ||
    (typeof result.play_url === "string" ? result.play_url : "") ||
    stream?.url ||
    "";

  const images: string[] = [];
  if (Array.isArray(result.images)) {
    for (const u of result.images) {
      if (typeof u === "string" && u) images.push(u);
    }
  } else if (Array.isArray(result.proxy_images)) {
    for (const item of result.proxy_images) {
      if (!item || typeof item !== "object") continue;
      const obj = item as { url?: unknown };
      if (typeof obj.url === "string" && obj.url) images.push(obj.url);
    }
  }

  return {
    title:
      (typeof result.title === "string" && result.title.trim()) ||
      "解析视频结果",
    coverUrl:
      (typeof result.cover_url === "string" ? result.cover_url : "") ||
      (typeof result.cover === "string" ? result.cover : ""),
    videoUrl: rawVideoUrl,
    images,
  };
}

function safeFileName(title: string, ext: string): string {
  const cleaned = title.replace(/[\\/:*?"<>|]+/g, "_").trim() || "video";
  return `${cleaned.slice(0, 60)}.${ext}`;
}

export default function MediaParsePage({
  authed,
  onNavigate,
  onStarted,
  onRequireLogin,
}: {
  authed: boolean;
  authRevision: number;
  onNavigate: (page: Page) => void;
  onStarted: (row: DownloadRow) => void;
  onRequireLogin: (reason?: string, afterLogin?: () => void) => void;
}) {
  const { message } = App.useApp();
  const [urlInput, setUrlInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [percent, setPercent] = useState(0);
  const [statusText, setStatusText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [parsed, setParsed] = useState<ParsedMediaView | null>(null);
  const abortRef = useRef<AbortController | null>(null);

  useEffect(() => {
    return () => {
      abortRef.current?.abort();
    };
  }, []);

  async function handleParse() {
    const raw = urlInput.trim();
    if (!raw) {
      setError("请先粘贴需要解析的视频或图集分享链接");
      return;
    }
    if (!authed) {
      onRequireLogin("登录后即可解析视频链接并高速下载");
      return;
    }
    abortRef.current?.abort();
    const controller = new AbortController();
    abortRef.current = controller;

    setBusy(true);
    setError(null);
    setParsed(null);
    setPercent(10);
    setStatusText("正在提交云端解析任务...");

    try {
      const { task_id } = await enqueueGatewayParse(raw);
      setStatusText("正在解析视频地址...");
      const finalTask = await pollGatewayTask(task_id, {
        signal: controller.signal,
        onProgress: (info) => {
          setPercent(Math.max(15, info.percent || 30));
        },
      });
      const view = normalizeGatewayParseResult(finalTask.task_result);
      if (!view.videoUrl && view.images.length === 0) {
        throw new Error("未提取到可下载的视频或图片资源");
      }
      setParsed(view);
      setPercent(100);
      setStatusText("解析完成");
    } catch (reason) {
      if (isAuthError(reason)) {
        onRequireLogin("请先登录 DataMedia 账号后再解析视频");
      } else {
        setError(errorText(reason));
      }
    } finally {
      setBusy(false);
    }
  }

  async function enqueueDownload(targetUrl: string, filename: string) {
    setDownloading(true);
    setError(null);
    try {
      const row = await startDownload(targetUrl, filename, [], null);
      onStarted(row);
      message.success("已加入本地下载队列");
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setDownloading(false);
    }
  }

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">视频解析下载</h1>
        </div>
      </div>

      <div className="dm-card">
        <Flex vertical gap={14}>
          <Flex gap={10} wrap="nowrap">
            <Input
              size="large"
              prefix={<LinkOutlined style={{ color: "var(--dm-text-muted)" }} />}
              placeholder="粘贴支持的视频或图集分享链接"
              value={urlInput}
              disabled={busy}
              onChange={(e) => setUrlInput(e.target.value)}
              onPressEnter={() => void handleParse()}
            />
            <Button
              type="primary"
              size="large"
              loading={busy}
              onClick={() => void handleParse()}
              style={{ flexShrink: 0 }}
            >
              立即解析
            </Button>
          </Flex>

          {busy ? (
            <Flex vertical gap={6}>
              <Progress percent={percent} size="small" />
              <span style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                {statusText}
              </span>
            </Flex>
          ) : null}

          {error ? <Alert type="error" showIcon title={error} /> : null}
        </Flex>
      </div>

      {parsed ? (
        <div className="dm-card">
          <Flex gap={16} align="flex-start" wrap>
            {parsed.coverUrl ? (
              <img
                src={parsed.coverUrl}
                alt={parsed.title}
                style={{
                  width: 112,
                  height: 150,
                  objectFit: "cover",
                  borderRadius: 12,
                  flexShrink: 0,
                  border: "1px solid var(--dm-border)",
                }}
              />
            ) : null}
            <Flex vertical gap={12} style={{ flex: 1, minWidth: 260 }}>
              <div style={{ fontSize: 16, fontWeight: 700, color: "var(--dm-text)" }}>
                {parsed.title}
              </div>

              <Flex gap={10} wrap>
                {parsed.videoUrl ? (
                  <Button
                    type="primary"
                    icon={<CloudDownloadOutlined />}
                    loading={downloading}
                    onClick={() =>
                      void enqueueDownload(
                        parsed.videoUrl,
                        safeFileName(parsed.title, "mp4"),
                      )
                    }
                  >
                    下载视频
                  </Button>
                ) : null}

                {parsed.images.length > 0 ? (
                  <Button
                    icon={<CloudDownloadOutlined />}
                    loading={downloading}
                    onClick={async () => {
                      for (let i = 0; i < parsed.images.length; i += 1) {
                        await enqueueDownload(
                          parsed.images[i],
                          safeFileName(`${parsed.title}-${i + 1}`, "jpg"),
                        );
                      }
                    }}
                  >
                    批量下载图集 ({parsed.images.length} 张)
                  </Button>
                ) : null}

                <Button onClick={() => onNavigate("list")}>查看下载列表</Button>
              </Flex>
            </Flex>
          </Flex>
        </div>
      ) : null}
    </Flex>
  );
}
