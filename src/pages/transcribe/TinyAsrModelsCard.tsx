import {
  CheckCircleFilled,
  DeleteOutlined,
  DownloadOutlined,
  FolderOpenOutlined,
  ImportOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import { Button, Popconfirm, Progress, Select, Space, Tag, Tooltip } from "antd";

import type {
  TinyAsrDownloadProgress,
  TinyAsrModelInfo,
  TinyAsrStatus,
} from "../../api";
import { formatBytes } from "../../format";
import { setupCardStyle } from "./ProviderSelectorCard";

const LANG_LABELS: Record<string, string> = {
  "zh-Hans": "简体中文",
  "zh-Hant": "繁体中文",
  yue: "粤语",
  en: "English",
  ru: "Русский",
  uk: "Українська",
  ja: "日本語",
  ko: "한국어",
};

export default function TinyAsrModelsCard({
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
  status: TinyAsrStatus;
  downloadingModelId: string | null;
  progressMap: Record<string, TinyAsrDownloadProgress>;
  onChangeLanguage: (lang: string) => void;
  onChangeMirror: (mirror: string) => void;
  onImportModel: () => void;
  onOpenModelsDir: () => void;
  onDownloadModel: (model: TinyAsrModelInfo) => void;
  onCancelDownload: (target: string) => void;
  onSelectActiveModel: (model: TinyAsrModelInfo) => void;
  onDeleteModel: (filename: string) => void;
}) {
  const activeModelObj = status.models.find(
    (m) => m.filename === status.config.activeModel && m.installed,
  );
  const langCodes =
    activeModelObj && activeModelObj.langs.length > 0
      ? activeModelObj.langs
      : ["zh-Hans", "zh-Hant", "yue", "en", "ja", "ko"];

  const langOptions = langCodes.map((code) => ({
    value: code,
    label: LANG_LABELS[code] || code,
  }));

  return (
    <div style={setupCardStyle}>
      {/* 内置引擎就绪横幅 */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          flexWrap: "wrap",
          gap: 10,
          padding: "10px 14px",
          borderRadius: 12,
          background: "var(--dm-success-soft, rgba(16, 185, 129, 0.1))",
          border: "1px solid rgba(16, 185, 129, 0.25)",
        }}
      >
        <Space size={10} wrap>
          <ThunderboltOutlined style={{ fontSize: 16, color: "var(--dm-success)" }} />
          <div>
            <Space size={6} wrap>
              <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--dm-text)" }}>
                TinyASR 引擎已内置
              </span>
              <Tag icon={<CheckCircleFilled />} color="success" style={{ margin: 0, fontSize: 11 }}>
                无需安装 · 开箱即用
              </Tag>
              <Tag color="purple" style={{ margin: 0, fontSize: 11 }}>
                支持直播秒级实时字幕
              </Tag>
            </Space>
            <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 2 }}>
              {status.hardwareHint} · 下载约 35 MB 量化模型后即可离线极速转写与直播「边播边转」
            </div>
          </div>
        </Space>
        <Tag color={status.vadInstalled ? "green" : "default"} style={{ margin: 0, fontSize: 11 }}>
          Silero VAD：{status.vadInstalled ? "已就绪" : "下载模型时自动补齐"}
        </Tag>
      </div>

      {/* 顶部工具栏 */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          flexWrap: "wrap",
          gap: 10,
        }}
      >
        <div>
          <div style={{ fontSize: 14, fontWeight: 700, color: "var(--dm-text)" }}>
            选择并下载轻量模型（INT4 量化）
          </div>
          <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 2 }}>
            单个模型仅约 33–38 MB，内存占用低，自动附带标点与词级时间戳
          </div>
        </div>

        <Space wrap size={8}>
          <Select
            size="small"
            value={
              langCodes.includes(status.config.language)
                ? status.config.language
                : langCodes[0]
            }
            onChange={onChangeLanguage}
            style={{ width: 124 }}
            options={langOptions}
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
            导入 .tzf
          </Button>
          <Tooltip title="打开 TinyASR 模型目录">
            <Button size="small" icon={<FolderOpenOutlined />} onClick={onOpenModelsDir} />
          </Tooltip>
        </Space>
      </div>

      {/* 模型列表 */}
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        {status.models.map((m) => {
          const isActive = status.config.activeModel === m.filename && m.installed;
          const prog = progressMap[m.id];
          const isDownloading =
            downloadingModelId === m.id ||
            prog?.status === "downloading" ||
            prog?.status === "extracting";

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
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 12,
                  flexWrap: "wrap",
                }}
              >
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
                        <Button
                          size="small"
                          type="primary"
                          onClick={() => onSelectActiveModel(m)}
                        >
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

              {prog && (prog.status === "downloading" || prog.status === "extracting") ? (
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
