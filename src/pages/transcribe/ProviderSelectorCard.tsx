import {
  CheckCircleFilled,
  CloudOutlined,
  DesktopOutlined,
  ReloadOutlined,
} from "@ant-design/icons";
import { Button, Space, Tag } from "antd";
import type { CSSProperties } from "react";

import type { TranscribeProvider, WhisperStatus } from "../../api";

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
  refreshing,
  transcribeRate = 1,
  onRefresh,
  onSelectProvider,
}: {
  status: WhisperStatus;
  refreshing: boolean;
  transcribeRate?: number;
  onRefresh: () => void;
  onSelectProvider: (provider: TranscribeProvider) => void;
}) {
  const isLocal = status.config.provider === "local";

  return (
    <div style={setupCardStyle}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
        <div>
          <div style={{ fontSize: 15, fontWeight: 700, color: "var(--dm-text)" }}>选择转录方式</div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", marginTop: 2 }}>
            所有短剧、直播与本地音视频转文本任务将默认使用所选引擎
          </div>
        </div>
        {isLocal ? (
          <Button size="small" icon={<ReloadOutlined />} loading={refreshing} onClick={onRefresh}>
            重新检测
          </Button>
        ) : null}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: 12 }}>
        <button
          type="button"
          className={`dm-preset-card${!isLocal ? " is-active" : ""}`}
          style={{ padding: "16px 18px", display: "flex", flexDirection: "column", gap: 8 }}
          onClick={() => onSelectProvider("cloud")}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
            <Space size={8} wrap>
              <CloudOutlined style={{ fontSize: 16, color: "var(--dm-accent)" }} />
              <span style={{ fontWeight: 700, fontSize: 14 }}>云端转录</span>
              <Tag color="purple" style={{ margin: 0, fontSize: 11 }}>DataMedia 官方</Tag>
              <Tag className="tabular-nums" style={{ margin: 0, fontSize: 11 }}>
                {transcribeRate} 积分/分钟
              </Tag>
            </Space>
            {!isLocal ? <CheckCircleFilled style={{ color: "var(--dm-accent)", fontSize: 16 }} /> : null}
          </div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", lineHeight: 1.55 }}>
            无需下载模型、不占本机 CPU/显卡，云端高速识别，适合快速批量处理
          </div>
        </button>

        <button
          type="button"
          className={`dm-preset-card${isLocal ? " is-active" : ""}`}
          style={{ padding: "16px 18px", display: "flex", flexDirection: "column", gap: 8 }}
          onClick={() => onSelectProvider("local")}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
            <Space size={8}>
              <DesktopOutlined style={{ fontSize: 16, color: "var(--dm-success)" }} />
              <span style={{ fontWeight: 700, fontSize: 14 }}>本地转录</span>
              <Tag color={status.ready ? "green" : "orange"} style={{ margin: 0, fontSize: 11 }}>
                {status.ready ? "已就绪" : "待安装"}
              </Tag>
            </Space>
            {isLocal ? <CheckCircleFilled style={{ color: "var(--dm-accent)", fontSize: 16 }} /> : null}
          </div>
          <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", lineHeight: 1.55 }}>
            基于开源 Whisper 本地离线运行，免费无限时长、数据不出本机
          </div>
        </button>
      </div>
    </div>
  );
}
