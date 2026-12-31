import { CheckCircleFilled, CloudOutlined } from "@ant-design/icons";
import { Alert, App as AntApp, Button, Space, Tag } from "antd";
import { useCallback, useEffect, useState } from "react";

import {
  isDesktop,
  onTinyAsrDownloadProgress,
  onWhisperDownloadProgress,
  revealPath,
  tinyasrCancelDownload,
  tinyasrDeleteModel,
  tinyasrDownloadModel,
  tinyasrGetStatus,
  tinyasrImportModel,
  tinyasrSaveConfig,
  whisperCancelDownload,
  whisperDeleteModel,
  whisperDownloadModel,
  whisperGetStatus,
  whisperImportModel,
  whisperInstallEngine,
  whisperPickBinary,
  whisperSaveConfig,
  type TinyAsrDownloadProgress,
  type TinyAsrModelInfo,
  type TinyAsrStatus,
  type TranscribeProvider,
  type WhisperDownloadProgress,
  type WhisperModelInfo,
  type WhisperStatus,
} from "../../api";
import { errorText } from "../../format";
import ProviderSelectorCard, { setupCardStyle } from "./ProviderSelectorCard";
import TinyAsrModelsCard from "./TinyAsrModelsCard";
import WhisperEngineCard from "./WhisperEngineCard";
import WhisperModelsCard from "./WhisperModelsCard";

export default function WhisperSetupView({
  status,
  loadError,
  transcribeRate = 1,
  onStatusChange,
  onRetryLoad,
}: {
  status: WhisperStatus | null;
  loadError?: string | null;
  transcribeRate?: number;
  onStatusChange: (next: WhisperStatus) => void;
  onRetryLoad?: () => void;
}) {
  const { message } = AntApp.useApp();
  const [refreshing, setRefreshing] = useState(false);
  const [installingEngine, setInstallingEngine] = useState(false);
  const [downloadingModelId, setDownloadingModelId] = useState<string | null>(null);
  const [progressMap, setProgressMap] = useState<Record<string, WhisperDownloadProgress>>({});

  const [tinyasrStatus, setTinyasrStatus] = useState<TinyAsrStatus | null>(null);
  const [tinyasrError, setTinyasrError] = useState<string | null>(null);
  const [downloadingTinyId, setDownloadingTinyId] = useState<string | null>(null);
  const [tinyProgressMap, setTinyProgressMap] = useState<Record<string, TinyAsrDownloadProgress>>({});

  const loadTinyAsr = useCallback(async () => {
    if (!isDesktop) return;
    setTinyasrError(null);
    try {
      setTinyasrStatus(await tinyasrGetStatus());
    } catch (e) {
      setTinyasrError(errorText(e));
    }
  }, []);

  useEffect(() => {
    void loadTinyAsr();
  }, [loadTinyAsr]);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    setTinyasrError(null);
    try {
      const w = await whisperGetStatus();
      onStatusChange(w);
      try {
        setTinyasrStatus(await tinyasrGetStatus());
      } catch (te) {
        setTinyasrError(errorText(te));
      }
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setRefreshing(false);
    }
  }, [message, onStatusChange]);

  useEffect(() => {
    let unlistenWhisper: (() => void) | undefined;
    let unlistenTiny: (() => void) | undefined;
    let cancelled = false;

    void onWhisperDownloadProgress((ev) => {
      if (cancelled) return;
      setProgressMap((prev) => ({ ...prev, [ev.target]: ev }));
      if (ev.status === "completed" || ev.status === "cancelled" || ev.status === "failed") {
        setTimeout(() => {
          setProgressMap((prev) => {
            const copy = { ...prev };
            delete copy[ev.target];
            return copy;
          });
        }, 1200);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenWhisper = fn;
    });

    void onTinyAsrDownloadProgress((ev) => {
      if (cancelled) return;
      setTinyProgressMap((prev) => ({ ...prev, [ev.target]: ev }));
      if (ev.status === "completed" || ev.status === "cancelled" || ev.status === "failed") {
        setTimeout(() => {
          setTinyProgressMap((prev) => {
            const copy = { ...prev };
            delete copy[ev.target];
            return copy;
          });
        }, 1200);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenTiny = fn;
    });

    return () => {
      cancelled = true;
      unlistenWhisper?.();
      unlistenTiny?.();
    };
  }, []);

  const updateConfig = async (patch: Partial<WhisperStatus["config"]>) => {
    if (!status) return null;
    try {
      const next = await whisperSaveConfig({ ...status.config, ...patch });
      onStatusChange(next);
      return next;
    } catch (e) {
      message.error(errorText(e));
      return null;
    }
  };

  const updateTinyConfig = async (patch: Partial<TinyAsrStatus["config"]>) => {
    if (!tinyasrStatus) return null;
    try {
      const next = await tinyasrSaveConfig({ ...tinyasrStatus.config, ...patch });
      setTinyasrStatus(next);
      return next;
    } catch (e) {
      message.error(errorText(e));
      return null;
    }
  };

  const handleSelectProvider = async (provider: TranscribeProvider) => {
    const next = await updateConfig({ provider });
    if (!next) return;
    if (provider === "cloud") {
      message.success("已切换为 DataMedia 官方云端转录");
    } else if (provider === "tinyasr") {
      if (tinyasrStatus?.ready) {
        message.success("已切换为内置 TinyASR 极速本地转录（支持直播实时字幕）");
      } else {
        message.info("已选择 TinyASR 极速本地引擎，请下载下方约 35 MB 中文模型后即可使用");
      }
    } else if (next.ready) {
      message.success("已切换为本地 Whisper 高精度离线转录");
    } else {
      message.info("已选择本地 Whisper，请完成下方引擎与模型安装后即可使用");
    }
  };

  // ─── Whisper handlers ────────────────────────────────────────────────────

  const handleInstallEngine = async () => {
    setInstallingEngine(true);
    try {
      onStatusChange(await whisperInstallEngine());
      message.success("本地 Whisper 引擎已就绪");
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setInstallingEngine(false);
    }
  };

  const handlePickBinary = async () => {
    try {
      const next = await whisperPickBinary();
      if (next) {
        onStatusChange(next);
        message.success("已关联本地 whisper-cli");
      }
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleDownloadModel = async (model: WhisperModelInfo) => {
    setDownloadingModelId(model.id);
    try {
      onStatusChange(await whisperDownloadModel(model.id, status?.config.mirror));
      message.success(`${model.name} 下载完成`);
    } catch (e) {
      const text = errorText(e);
      if (!text.includes("取消")) message.error(text);
    } finally {
      setDownloadingModelId((cur) => (cur === model.id ? null : cur));
    }
  };

  const handleCancelDownload = async (target: string) => {
    await whisperCancelDownload(target);
    message.info("正在取消下载...");
  };

  const handleDeleteModel = async (filename: string) => {
    try {
      onStatusChange(await whisperDeleteModel(filename));
      message.success("已删除本地模型");
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleImportModel = async () => {
    try {
      const next = await whisperImportModel();
      if (next) {
        onStatusChange(next);
        message.success("模型导入成功并已设为默认");
      }
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleCopyBrew = async () => {
    try {
      await navigator.clipboard.writeText("brew install whisper-cpp");
      message.success("已复制安装命令");
    } catch {
      message.error("复制失败");
    }
  };

  // ─── TinyASR handlers ────────────────────────────────────────────────────

  const handleDownloadTinyModel = async (model: TinyAsrModelInfo) => {
    setDownloadingTinyId(model.id);
    try {
      const next = await tinyasrDownloadModel(model.id, tinyasrStatus?.config.mirror);
      setTinyasrStatus(next);
      message.success(`${model.name} 已下载并就绪`);
    } catch (e) {
      const text = errorText(e);
      if (!text.includes("取消")) message.error(text);
    } finally {
      setDownloadingTinyId((cur) => (cur === model.id ? null : cur));
    }
  };

  const handleCancelTinyDownload = async (target: string) => {
    await tinyasrCancelDownload(target);
    message.info("正在取消下载...");
  };

  const handleSelectTinyModel = async (model: TinyAsrModelInfo) => {
    const nextLang =
      model.langs.length > 0 && !model.langs.includes(tinyasrStatus?.config.language || "")
        ? model.defaultLang
        : tinyasrStatus?.config.language || model.defaultLang;
    const next = await updateTinyConfig({ activeModel: model.filename, language: nextLang });
    if (next) message.success(`已切换为 ${model.name}`);
  };

  const handleDeleteTinyModel = async (filename: string) => {
    try {
      setTinyasrStatus(await tinyasrDeleteModel(filename));
      message.success("已删除 TinyASR 模型");
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleImportTinyModel = async () => {
    try {
      const next = await tinyasrImportModel();
      if (next) {
        setTinyasrStatus(next);
        message.success("TinyASR 模型导入成功");
      }
    } catch (e) {
      message.error(errorText(e));
    }
  };

  if (!status) {
    if (loadError) {
      return (
        <div style={setupCardStyle}>
          <Alert
            type="warning"
            showIcon
            title="无法读取本地转录引擎状态"
            description={loadError}
            action={
              <Button size="small" onClick={() => (onRetryLoad ? onRetryLoad() : void refresh())}>
                重新检测
              </Button>
            }
          />
        </div>
      );
    }
    return (
      <div style={{ ...setupCardStyle, alignItems: "center", padding: "36px 20px", opacity: 0.65 }}>
        正在检测本地转录引擎环境...
      </div>
    );
  }

  const provider = status.config.provider;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <ProviderSelectorCard
        status={status}
        tinyasrStatus={tinyasrStatus}
        refreshing={refreshing}
        transcribeRate={transcribeRate}
        onRefresh={() => void refresh()}
        onSelectProvider={(p) => void handleSelectProvider(p)}
      />

      {provider === "tinyasr" ? (
        tinyasrStatus ? (
          <TinyAsrModelsCard
            status={tinyasrStatus}
            downloadingModelId={downloadingTinyId}
            progressMap={tinyProgressMap}
            onChangeLanguage={(language) => void updateTinyConfig({ language })}
            onChangeMirror={(mirror) => void updateTinyConfig({ mirror })}
            onImportModel={() => void handleImportTinyModel()}
            onOpenModelsDir={() => void revealPath(tinyasrStatus.modelsDir)}
            onDownloadModel={(m) => void handleDownloadTinyModel(m)}
            onCancelDownload={(t) => void handleCancelTinyDownload(t)}
            onSelectActiveModel={(m) => void handleSelectTinyModel(m)}
            onDeleteModel={(f) => void handleDeleteTinyModel(f)}
          />
        ) : tinyasrError ? (
          <div style={setupCardStyle}>
            <Alert
              type="warning"
              showIcon
              title="无法加载 TinyASR 模型列表"
              description={tinyasrError}
              action={
                <Button size="small" onClick={() => void loadTinyAsr()}>
                  重试
                </Button>
              }
            />
          </div>
        ) : (
          <div style={{ ...setupCardStyle, alignItems: "center", padding: "28px 20px", opacity: 0.65 }}>
            正在加载 TinyASR 模型列表...
          </div>
        )
      ) : provider === "local" ? (
        <>
          <WhisperEngineCard
            status={status}
            installing={installingEngine}
            progress={progressMap["engine"]}
            onInstall={() => void handleInstallEngine()}
            onPickBinary={() => void handlePickBinary()}
            onCopyBrew={() => void handleCopyBrew()}
          />

          <WhisperModelsCard
            status={status}
            downloadingModelId={downloadingModelId}
            progressMap={progressMap}
            onChangeLanguage={(language) => void updateConfig({ language })}
            onChangeMirror={(mirror) => void updateConfig({ mirror })}
            onImportModel={() => void handleImportModel()}
            onOpenModelsDir={() => void revealPath(status.modelsDir)}
            onDownloadModel={(m) => void handleDownloadModel(m)}
            onCancelDownload={(t) => void handleCancelDownload(t)}
            onSelectActiveModel={(activeModel) => void updateConfig({ activeModel })}
            onDeleteModel={(f) => void handleDeleteModel(f)}
          />
        </>
      ) : (
        <div style={setupCardStyle}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <span
                style={{
                  width: 32,
                  height: 32,
                  borderRadius: 10,
                  background: "var(--dm-accent-soft)",
                  color: "var(--dm-accent)",
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  fontSize: 16,
                  flexShrink: 0,
                }}
              >
                <CloudOutlined />
              </span>
              <div>
                <Space size={8}>
                  <span style={{ fontSize: 14, fontWeight: 700, color: "var(--dm-text)" }}>
                    DataMedia 官方云端转录
                  </span>
                  <Tag icon={<CheckCircleFilled />} color="success" style={{ margin: 0, fontSize: 11 }}>
                    开箱即用
                  </Tag>
                  <Tag color="purple" className="tabular-nums" style={{ margin: 0, fontSize: 11 }}>
                    {transcribeRate} 积分 / 分钟
                  </Tag>
                </Space>
                <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", marginTop: 3 }}>
                  无需安装本地引擎或下载模型，登录账号后即可直接对短剧、直播录制与本地音视频发起高速云端转文本。
                </div>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
