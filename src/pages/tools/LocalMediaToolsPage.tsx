import {
  FileAddOutlined,
  FolderOpenOutlined,
  ScissorOutlined,
  SoundOutlined,
} from "@ant-design/icons";
import {
  Alert,
  App,
  Button,
  Flex,
  InputNumber,
  Radio,
  Segmented,
  Tag,
} from "antd";
import { useState } from "react";

import {
  extractAudioLocal,
  pickMediaFile,
  revealPath,
  videoToGifLocal,
  type LocalConvertResult,
  type MediaFileInfo,
} from "../../api";
import { errorText, formatBytes } from "../../format";

export default function LocalMediaToolsPage() {
  const { message } = App.useApp();
  const [tool, setTool] = useState<"audio" | "gif">("audio");
  const [pickedFile, setPickedFile] = useState<MediaFileInfo | null>(null);
  const [audioFormat, setAudioFormat] = useState<"mp3" | "m4a" | "wav">("mp3");
  const [startSec, setStartSec] = useState(0);
  const [durationSec, setDurationSec] = useState(10);
  const [fps, setFps] = useState(12);
  const [width, setWidth] = useState(480);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<LocalConvertResult | null>(null);

  async function handlePick() {
    setError(null);
    try {
      const file = await pickMediaFile(["mp4", "mov", "mkv", "avi", "webm"]);
      if (file) {
        setPickedFile(file);
        setResult(null);
      }
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function handleConvert() {
    if (!pickedFile) {
      setError("请先选择本地视频文件");
      return;
    }
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      const res =
        tool === "audio"
          ? await extractAudioLocal(pickedFile.path, audioFormat)
          : await videoToGifLocal(
              pickedFile.path,
              startSec,
              durationSec,
              fps,
              width,
            );
      setResult(res);
      message.success(`处理完成：${res.filename}`);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <Flex align="center" gap={10}>
            <h1 className="dm-page-title">本地视频转音频 / GIF</h1>
            <Tag color="green" style={{ margin: 0 }}>
              免登录 · 原生 FFmpeg 纯免费
            </Tag>
          </Flex>
          <p className="dm-page-subtitle">
            全部处理均通过内置原生 FFmpeg 在本地磁盘完成，不上传原视频、不受浏览器内存限制。
          </p>
        </div>
      </div>

      <div className="dm-card">
        <Flex vertical gap={16}>
          <Segmented
            value={tool}
            disabled={busy}
            onChange={(v) => {
              setTool(v as "audio" | "gif");
              setResult(null);
              setError(null);
            }}
            options={[
              {
                label: "视频提取音频（MP3 / M4A / WAV）",
                value: "audio",
                icon: <SoundOutlined />,
              },
              {
                label: "视频转 GIF 动图",
                value: "gif",
                icon: <ScissorOutlined />,
              },
            ]}
          />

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
              <FileAddOutlined style={{ fontSize: 20, color: "var(--dm-accent)" }} />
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
                  {pickedFile ? pickedFile.filename : "请选择本地视频文件"}
                </div>
                <div style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                  {pickedFile
                    ? `文件大小 ${formatBytes(pickedFile.fileSize)} · 成品将保存到下载目录`
                    : "支持 MP4 / MOV / MKV / AVI / WEBM"}
                </div>
              </div>
            </Flex>
            <Button disabled={busy} onClick={() => void handlePick()}>
              选择视频
            </Button>
          </Flex>

          {tool === "audio" ? (
            <Flex align="center" gap={12} wrap>
              <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                输出格式
              </span>
              <Radio.Group
                optionType="button"
                value={audioFormat}
                disabled={busy}
                onChange={(e) =>
                  setAudioFormat(e.target.value as "mp3" | "m4a" | "wav")
                }
              >
                <Radio value="mp3">MP3（通用高音质）</Radio>
                <Radio value="m4a">M4A（AAC）</Radio>
                <Radio value="wav">WAV（无损波形）</Radio>
              </Radio.Group>
            </Flex>
          ) : (
            <div className="dm-two-col">
              <Flex align="center" justify="space-between" gap={8}>
                <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                  起始时间（秒）
                </span>
                <InputNumber
                  min={0}
                  step={0.5}
                  value={startSec}
                  disabled={busy}
                  onChange={(v) => setStartSec(typeof v === "number" ? v : 0)}
                />
              </Flex>
              <Flex align="center" justify="space-between" gap={8}>
                <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                  截取时长（秒，最长 60s）
                </span>
                <InputNumber
                  min={1}
                  max={60}
                  value={durationSec}
                  disabled={busy}
                  onChange={(v) =>
                    setDurationSec(typeof v === "number" ? v : 10)
                  }
                />
              </Flex>
              <Flex align="center" justify="space-between" gap={8}>
                <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                  帧率（FPS：5~24）
                </span>
                <InputNumber
                  min={5}
                  max={24}
                  value={fps}
                  disabled={busy}
                  onChange={(v) => setFps(typeof v === "number" ? v : 12)}
                />
              </Flex>
              <Flex align="center" justify="space-between" gap={8}>
                <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                  输出宽度（px：240~960）
                </span>
                <InputNumber
                  min={240}
                  max={960}
                  step={40}
                  value={width}
                  disabled={busy}
                  onChange={(v) => setWidth(typeof v === "number" ? v : 480)}
                />
              </Flex>
            </div>
          )}

          {error ? <Alert type="error" showIcon title={error} /> : null}

          <Flex justify="flex-end">
            <Button
              type="primary"
              size="large"
              disabled={!pickedFile}
              loading={busy}
              onClick={() => void handleConvert()}
            >
              {tool === "audio" ? "立即提取音频" : "立即生成 GIF"}
            </Button>
          </Flex>
        </Flex>
      </div>

      {result ? (
        <div className="dm-card">
          <Flex align="center" justify="space-between" gap={12} wrap>
            <div>
              <div style={{ fontSize: 14, fontWeight: 700, color: "var(--dm-text)" }}>
                已导出：{result.filename}
              </div>
              <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 2 }}>
                大小 {formatBytes(result.fileSize)} · 路径 {result.outputPath}
              </div>
            </div>
            <Button
              icon={<FolderOpenOutlined />}
              onClick={() => void revealPath(result.outputPath)}
            >
              打开所在目录
            </Button>
          </Flex>
        </div>
      ) : null}
    </Flex>
  );
}
