import {
  DeleteOutlined,
  DownloadOutlined,
  FolderOpenOutlined,
  ImportOutlined,
} from "@ant-design/icons";
import { Button, Popconfirm, Progress, Select, Space, Tag, Tooltip } from "antd";

import type { WhisperDownloadProgress, WhisperModelInfo, WhisperStatus } from "../../api";
import { formatBytes } from "../../format";
import { setupCardStyle, StepBadge } from "./ProviderSelectorCard";

export default function WhisperModelsCard({
  status,
  downloadingModelId,
  progressMap,
  onChangeLanguage,
  onChangeMirror,
  onImportModel,
  onOpenModelsDir,
  onDownloadModel,
  onCancelDownload,
  onSelectActiveModel,
  onDeleteModel,
}: {
  status: WhisperStatus;
  downloadingModelId: string | null;
  progressMap: Record<string, WhisperDownloadProgress>;
  onChangeLanguage: (lang: string) => void;
  onChangeMirror: (mirror: string) => void;
  onImportModel: () => void;
  onOpenModelsDir: () => void;
  onDownloadModel: (model: WhisperModelInfo) => void;
  onCancelDownload: (target: string) => void;
  onSelectActiveModel: (filename: string) => void;
  onDeleteModel: (filename: string) => void;
}) {
  const hasAnyModel = status.models.some((m) => m.installed);

  return (
    <div style={setupCardStyle}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <StepBadge num={2} done={hasAnyModel} />
          <div>
            <div style={{ fontSize: 14, fontWeight: 700, color: "var(--dm-text)" }}>
              下载语音识别模型
            </div>
            <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 2 }}>
              推荐先下载 Medium（中文主力）或 Small（轻量快速），下载后即可离线转文本
            </div>
          </div>
        </div>

        <Space wrap size={8}>
          <Select
            size="small"
            value={status.config.language}
            onChange={onChangeLanguage}
            style={{ width: 128 }}
            options={[
              { value: "zh", label: "中文（简体）" },
              { value: "auto", label: "自动识别语言" },
              { value: "en", label: "英文" },
            ]}
          />
          <Select
            size="small"
            value={status.config.mirror}
            onChange={onChangeMirror}
            style={{ width: 158 }}
            options={[
              { value: "hf-mirror", label: "国内镜像（推荐）" },
              { value: "huggingface", label: "HuggingFace 官方" },
            ]}
          />
          <Button size="small" icon={<ImportOutlined />} onClick={onImportModel}>
            导入 .bin
          </Button>
          <Tooltip title="打开模型存储目录">
            <Button size="small" icon={<FolderOpenOutlined />} onClick={onOpenModelsDir} />
          </Tooltip>
        </Space>
      </div>

      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        {status.models.map((m) => {
          const isActive = status.config.activeModel === m.filename && m.installed;
          const prog = progressMap[m.id];
          const isDownloading = downloadingModelId === m.id || prog?.status === "downloading";

          return (
            <div
              key={m.filename}
              style={{
                padding: "12px 14px",
                borderRadius: 12,
                border: isActive
                  ? "1.5px solid var(--dm-accent)"
                  : "1px solid var(--dm-border)",
                background: isActive ? "var(--dm-accent-soft)" : "var(--dm-surface)",
                display: "flex",
                flexDirection: "column",
                gap: 8,
              }}
            >
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <span style={{ fontWeight: 600, fontSize: 13.5, color: "var(--dm-text)" }}>
                      {m.name}
                    </span>
                    <Tag style={{ margin: 0, fontSize: 11 }}>
                      {m.installed && m.fileSize > 0 ? formatBytes(m.fileSize) : m.sizeLabel}
                    </Tag>
                    {m.recommended ? (
                      <Tag color="purple" style={{ margin: 0, fontSize: 11 }}>
                        推荐
                      </Tag>
                    ) : null}
                    {isActive ? (
                      <Tag color="green" style={{ margin: 0, fontSize: 11 }}>
                        当前使用
                      </Tag>
                    ) : null}
                  </div>
                  <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 3 }}>
                    {m.desc}
                  </div>
                </div>

                <Space size={6}>
                  {m.installed ? (
                    <>
                      {!isActive ? (
                        <Button size="small" type="primary" onClick={() => onSelectActiveModel(m.filename)}>
                          设为默认
                        </Button>
                      ) : null}
                      <Popconfirm
                        title={`删除本地模型 ${m.filename}？`}
                        description="删除后可随时重新下载"
                        okText="删除"
                        cancelText="取消"
                        onConfirm={() => onDeleteModel(m.filename)}
                      >
                        <Button size="small" danger icon={<DeleteOutlined />} />
                      </Popconfirm>
                    </>
                  ) : isDownloading ? (
                    <Button size="small" danger onClick={() => onCancelDownload(m.id)}>
                      取消下载
                    </Button>
                  ) : (
                    <Button
                      size="small"
                      type="primary"
                      icon={<DownloadOutlined />}
                      disabled={Boolean(downloadingModelId)}
                      onClick={() => onDownloadModel(m)}
                    >
                      一键下载
                    </Button>
                  )}
                </Space>
              </div>

              {prog && prog.status === "downloading" ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
                  <div
                    className="tabular-nums"
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      fontSize: 11.5,
                      color: "var(--dm-text-secondary)",
                    }}
                  >
                    <span>{prog.message}</span>
                    <span>
                      {formatBytes(prog.downloadedBytes)}
                      {prog.totalBytes > 0 ? ` / ${formatBytes(prog.totalBytes)}` : ""} ({prog.percent}%)
                    </span>
                  </div>
                  <Progress percent={prog.percent} showInfo={false} size="small" status="active" />
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}
