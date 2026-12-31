import {
  CheckCircleFilled,
  CloudOutlined,
  DesktopOutlined,
  ReloadOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import { Button, Space, Tag } from "antd";
import type { CSSProperties } from "react";

import type { TinyAsrStatus, TranscribeProvider, WhisperStatus } from "../../api";

export const setupCardStyle: CSSProperties = {
  background: "var(--dm-surface-solid)",
  border: "1px solid var(--dm-border)",
  borderRadius: 16,
  padding: "18px 20px",
  display: "flex",
  flexDirection: "column",
  gap: 14,
};

export function StepBadge({ num, done }: { num: number; done: boolean }) {
  return (
    <span
      style={{
        width: 24,
        height: 24,
        borderRadius: 999,
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        fontSize: 12,
        fontWeight: 700,
        flexShrink: 0,
        background: done ? "var(--dm-success-soft)" : "var(--dm-accent-soft)",
        color: done ? "var(--dm-success)" : "var(--dm-accent)",
      }}
    >
      {done ? <CheckCircleFilled /> : num}
    </span>
  );
}

export default function ProviderSelectorCard({
  status,
  tinyasrStatus,
  refreshing,
  transcribeRate = 1,
  onRefresh,
  onSelectProvider,
}: {
  status: WhisperStatus;
  tinyasrStatus: TinyAsrStatus | null;
  refreshing: boolean;
  transcribeRate?: number;
  onRefresh: () => void;
  onSelectProvider: (provider: TranscribeProvider) => void;
}) {
  const provider = status.config.provider;
  const isTinyAsr = provider === "tinyasr";
  const isWhisper = provider === "local";
  const isCloud = !isTinyAsr && !isWhisper;
  const tinyReady = Boolean(tinyasrStatus?.ready);

  return (
    <div style={setupCardStyle}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          flexWrap: "wrap",
          gap: 8,
        }}
      >
        <div>
          <div style={{ fontSize: 15, fontWeight: 700, color: "var(--dm-text)" }}>选择转录引擎</div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", marginTop: 2 }}>
            所有短剧、直播与本地音视频转文本任务将默认使用所选引擎
          </div>
        </div>
        {!isCloud ? (
          <Button size="small" icon={<ReloadOutlined />} loading={refreshing} onClick={onRefresh}>
            重新检测
          </Button>
        ) : null}
      </div>

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(230px, 1fr))",
          gap: 12,
        }}
      >
        {/* 1. 内置 TinyASR 极速本地 */}
        <button
          type="button"
          className={`dm-preset-card${isTinyAsr ? " is-active" : ""}`}
          style={{ padding: "16px 18px", display: "flex", flexDirection: "column", gap: 8 }}
          onClick={() => onSelectProvider("tinyasr")}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              width: "100%",
              gap: 6,
            }}
          >
            <Space size={6} wrap>
              <ThunderboltOutlined style={{ fontSize: 16, color: "var(--dm-success)" }} />
              <span style={{ fontWeight: 700, fontSize: 14 }}>TinyASR 极速</span>
              <Tag color={tinyReady ? "green" : "orange"} style={{ margin: 0, fontSize: 11 }}>
                {tinyReady ? "已就绪" : "待下载模型"}
              </Tag>
              <Tag color="purple" style={{ margin: 0, fontSize: 11 }}>
                实时字幕
              </Tag>
            </Space>
            {isTinyAsr ? (
              <CheckCircleFilled style={{ color: "var(--dm-accent)", fontSize: 16, flexShrink: 0 }} />
            ) : null}
          </div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", lineHeight: 1.55 }}>
            内置 Rust 引擎免安装，仅需 35 MB 轻量模型；免费离线转写，支持直播「边播边转」秒级字幕
          </div>
        </button>

        {/* 2. 本地 Whisper.cpp 高精度 */}
        <button
          type="button"
          className={`dm-preset-card${isWhisper ? " is-active" : ""}`}
          style={{ padding: "16px 18px", display: "flex", flexDirection: "column", gap: 8 }}
          onClick={() => onSelectProvider("local")}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              width: "100%",
              gap: 6,
            }}
          >
            <Space size={6} wrap>
              <DesktopOutlined style={{ fontSize: 16, color: "#0284c7" }} />
              <span style={{ fontWeight: 700, fontSize: 14 }}>Whisper 高精度</span>
              <Tag color={status.ready ? "green" : "orange"} style={{ margin: 0, fontSize: 11 }}>
                {status.ready ? "已就绪" : "待安装"}
              </Tag>
            </Space>
            {isWhisper ? (
              <CheckCircleFilled style={{ color: "var(--dm-accent)", fontSize: 16, flexShrink: 0 }} />
            ) : null}
          </div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", lineHeight: 1.55 }}>
            基于开源 whisper.cpp 离线运行，支持 Medium / Large 大模型与 Metal GPU 加速
          </div>
        </button>

        {/* 3. 官方云端 */}
        <button
          type="button"
          className={`dm-preset-card${isCloud ? " is-active" : ""}`}
          style={{ padding: "16px 18px", display: "flex", flexDirection: "column", gap: 8 }}
          onClick={() => onSelectProvider("cloud")}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              width: "100%",
              gap: 6,
            }}
          >
            <Space size={6} wrap>
              <CloudOutlined style={{ fontSize: 16, color: "var(--dm-accent)" }} />
              <span style={{ fontWeight: 700, fontSize: 14 }}>官方云端</span>
              <Tag className="tabular-nums" color="purple" style={{ margin: 0, fontSize: 11 }}>
                {transcribeRate} 积分/分钟
              </Tag>
            </Space>
            {isCloud ? (
              <CheckCircleFilled style={{ color: "var(--dm-accent)", fontSize: 16, flexShrink: 0 }} />
            ) : null}
          </div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", lineHeight: 1.55 }}>
            无需下载模型、不占本机 CPU/显卡，云端高速识别，适合快速批量处理
          </div>
        </button>
      </div>
    </div>
  );
}
