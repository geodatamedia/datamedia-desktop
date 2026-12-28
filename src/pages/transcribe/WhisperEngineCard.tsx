import {
  CopyOutlined,
  DownloadOutlined,
  SettingOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import { Alert, Button, Progress, Space, Tag, Tooltip } from "antd";

import type { WhisperDownloadProgress, WhisperStatus } from "../../api";
import { setupCardStyle, StepBadge } from "./ProviderSelectorCard";

export default function WhisperEngineCard({
  status,
  installing,
  progress,
  onInstall,
  onPickBinary,
  onCopyBrew,
}: {
  status: WhisperStatus;
  installing: boolean;
  progress?: WhisperDownloadProgress;
  onInstall: () => void;
  onPickBinary: () => void;
  onCopyBrew: () => void;
}) {
  return (
    <div style={setupCardStyle}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <StepBadge num={1} done={status.engineInstalled} />
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <span style={{ fontSize: 14, fontWeight: 700, color: "var(--dm-text)" }}>
                安装 Whisper 引擎核心
              </span>
              <Tag icon={<ThunderboltOutlined />} style={{ margin: 0, fontSize: 11 }}>
                {status.hardwareHint}
              </Tag>
            </div>
            <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 2 }}>
              {status.engineInstalled
                ? `已就绪（${status.engineSource}）：${status.enginePath}`
                : status.platform === "linux"
                  ? "零 Python 依赖，一键自动编译安装本机原生 whisper-cli 推理引擎"
                  : status.platform === "windows"
                    ? "零 Python 依赖，一键下载解压 Windows 原生 whisper-cli.exe 推理引擎"
                    : "零 Python 依赖，一键安装原生 whisper.cpp 推理引擎"}
            </div>
          </div>
        </div>

        <Space wrap size={8}>
          {!status.engineInstalled ? (
            <Button
              type="primary"
              icon={<DownloadOutlined />}
              loading={installing}
              onClick={onInstall}
            >
              {installing ? "正在安装..." : "一键安装引擎"}
            </Button>
          ) : (
            <Tag color="success" style={{ margin: 0, padding: "2px 10px" }}>
              已安装
            </Tag>
          )}
          <Tooltip title="如果本机已有 whisper-cli 可执行文件，可直接手动指定">
            <Button icon={<SettingOutlined />} onClick={onPickBinary}>
              手动选择
            </Button>
          </Tooltip>
        </Space>
      </div>

      {progress ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, color: "var(--dm-text-secondary)" }}>
            <span>{progress.message}</span>
            <span className="tabular-nums">{progress.percent}%</span>
          </div>
          <Progress percent={progress.percent} showInfo={false} size="small" status="active" />
        </div>
      ) : null}

      {!status.engineInstalled && status.platform === "macos" && !status.hasHomebrew ? (
        <Alert
          type="info"
          showIcon
          title="macOS 提示：未检测到 Homebrew"
          description={
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap", marginTop: 4 }}>
              <span style={{ fontSize: 12 }}>
                可先安装 Homebrew 后执行命令，或直接点击右上角「手动选择」导入已编译的 whisper-cli：
              </span>
              <code
                style={{
                  padding: "2px 8px",
                  borderRadius: 6,
                  background: "var(--dm-surface-elevated)",
                  fontSize: 12,
                }}
              >
                brew install whisper-cpp
              </code>
              <Button size="small" icon={<CopyOutlined />} onClick={onCopyBrew}>
                复制
              </Button>
            </div>
          }
        />
      ) : null}
    </div>
  );
}
