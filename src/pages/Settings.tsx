import { CloudDownloadOutlined, CopyOutlined, FolderOpenOutlined, SaveOutlined, SettingOutlined, SoundOutlined, SyncOutlined } from "@ant-design/icons";
import { Alert, App, Button, Flex, Form, Input, Radio, Segmented, Space, Spin, Tag } from "antd";
import { useCallback, useEffect, useState } from "react";

import {
  fetchTranscribeCreditRate,
  getSettings,
  isDesktop,
  logoutAccount,
  pickDirectory,
  saveSettings,
  whisperGetStatus,
  type Settings as SettingsModel,
  type UserProfile,
  type WhisperStatus,
} from "../api";
import { errorText, versionLabel } from "../format";
import { trackEvent } from "../telemetry";
import type { AvailableUpdate } from "../updater";
import WhisperSetupView from "./transcribe/WhisperSetupView";

export type SettingsTab = "general" | "transcribe";

export default function Settings({
  version,
  available,
  checked,
  checking,
  installing,
  checkError,
  authRevision,
  profile,
  activeTab,
  onTabChange,
  onCheck,
  onOpenUpdate,
  onOpenLogin,
  onOpenCreditHistory,
}: {
  version: string;
  available: AvailableUpdate | null;
  checked: boolean;
  checking: boolean;
  installing: boolean;
  checkError: string | null;
  authRevision: number;
  profile: UserProfile | null;
  activeTab: SettingsTab;
  onTabChange: (tab: SettingsTab) => void;
  onCheck: () => void;
  onOpenUpdate: () => void;
  onOpenLogin: () => void;
  onOpenCreditHistory: () => void;
}) {
  const { message } = App.useApp();
  const [form, setForm] = useState<SettingsModel | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [whisperStatus, setWhisperStatus] = useState<WhisperStatus | null>(null);
  const [whisperError, setWhisperError] = useState<string | null>(null);
  const [transcribeRate, setTranscribeRate] = useState<number>(1);

  const loadWhisperStatus = useCallback(async () => {
    if (!isDesktop) {
      setWhisperError("本地 Whisper 仅支持桌面端使用");
      return;
    }
    setWhisperError(null);
    try {
      setWhisperStatus(await whisperGetStatus());
    } catch (reason) {
      setWhisperError(errorText(reason));
    }
  }, []);

  useEffect(() => {
    void getSettings()
      .then((loaded) => setForm(loaded))
      .catch((reason) => setError(errorText(reason)));
    void fetchTranscribeCreditRate().then(setTranscribeRate);
  }, [authRevision]);

  useEffect(() => {
    if (activeTab === "transcribe") {
      void loadWhisperStatus();
    }
  }, [activeTab, loadWhisperStatus]);

  if (!form) {
    return (
      <Flex vertical gap={20}>
        <div className="dm-page-header">
          <div>
            <h1 className="dm-page-title">设置</h1>
            <p className="dm-page-subtitle">管理本地存储目录、代理配置与软件更新。</p>
          </div>
        </div>
        {error ? (
          <Alert type="error" showIcon title={error} />
        ) : (
          <div className="dm-card">
            <Flex vertical align="center" gap={12} style={{ padding: "48px 16px" }}>
              <Spin size="large" />
              <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>正在读取设置...</span>
            </Flex>
          </div>
        )}
      </Flex>
    );
  }
  const current = form;

  function patch(partial: Partial<SettingsModel>) {
    setForm((value) => (value ? { ...value, ...partial } : value));
  }

  async function browse() {
    setError(null);
    try {
      const picked = await pickDirectory();
      if (picked) patch({ downloadDir: picked });
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function save() {
    setBusy(true);
    setError(null);
    try {
      const next = await saveSettings({
        downloadDir: current.downloadDir,
        proxyMode: current.proxyMode,
        proxyType: current.proxyType,
        proxyHost: current.proxyHost,
        proxyPort: current.proxyPort,
        proxyUsername: current.proxyUsername,
        proxyPassword: current.proxyPassword,
        maxConnections: Number(current.maxConnections),
        apiBase: current.apiBase,
        account: current.account,
        accessToken: current.accessToken,
        refreshToken: current.refreshToken,
        useCloudRelay: current.useCloudRelay,
      });
      setForm(next);
      trackEvent("settings_save", {
        eventType: "action",
        page: "settings",
        target: "settings.save",
        props: {
          proxyMode: current.proxyMode,
          maxConnections: Number(current.maxConnections),
        },
      });
      message.success("设置已保存");
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Form layout="vertical" onFinish={() => void save()} requiredMark={false} className="dm-settings-form">
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">设置</h1>
          <p className="dm-page-subtitle">管理本地存储目录、转录引擎、代理配置与软件更新。</p>
        </div>
        {activeTab === "general" ? (
          <Button type="primary" size="large" icon={<SaveOutlined />} htmlType="submit" loading={busy}>
            保存设置
          </Button>
        ) : null}
      </div>

      <div>
        <Segmented
          value={activeTab}
          onChange={(v) => onTabChange(v as SettingsTab)}
          options={[
            {
              value: "general",
              label: (
                <Space size={6}>
                  <SettingOutlined />
                  <span>常规设置</span>
                </Space>
              ),
            },
            {
              value: "transcribe",
              label: (
                <Space size={6}>
                  <SoundOutlined />
                  <span>转录引擎</span>
                </Space>
              ),
            },
          ]}
        />
      </div>

      {activeTab === "transcribe" ? (
        <WhisperSetupView
          status={whisperStatus}
          loadError={whisperError}
          transcribeRate={transcribeRate}
          onStatusChange={setWhisperStatus}
          onRetryLoad={() => void loadWhisperStatus()}
        />
      ) : (
        <>
          {error ? <Alert type="error" showIcon title={error} /> : null}

          <div className="dm-settings-grid">
        <div className="dm-settings-col">
          <section className="dm-card">
            <h2 className="dm-settings-card-title">存储位置</h2>
            <p className="dm-settings-card-desc">选择视频下载后的默认保存目录，数据目录用于存放任务数据库与配置。</p>

            <Form.Item label="下载目录" style={{ marginBottom: 14 }}>
              <Space.Compact block>
                <Input
                  value={form.downloadDir}
                  spellCheck={false}
                  onChange={(event) => patch({ downloadDir: event.target.value })}
                />
                <Button icon={<FolderOpenOutlined />} onClick={() => void browse()}>
                  浏览
                </Button>
              </Space.Compact>
            </Form.Item>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                padding: "10px 12px",
                borderRadius: 10,
                background: "var(--dm-surface-elevated)",
                border: "1px solid var(--dm-border)",
                fontSize: 12.5,
              }}
            >
              <span style={{ color: "var(--dm-text-secondary)", flexShrink: 0 }}>数据目录</span>
              <span
                style={{
                  color: "var(--dm-text)",
                  fontFamily: "var(--dm-font-mono)",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
                title={form.dataDir}
              >
                {form.dataDir}
              </span>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                marginTop: 10,
                padding: "8px 12px",
                borderRadius: 10,
                background: "var(--dm-surface-elevated)",
                border: "1px solid var(--dm-border)",
                fontSize: 12.5,
              }}
            >
              <span style={{ color: "var(--dm-text-secondary)", flexShrink: 0 }}>设备 ID</span>
              <Flex align="center" gap={6} style={{ minWidth: 0 }}>
                <span
                  style={{
                    color: "var(--dm-text)",
                    fontFamily: "var(--dm-font-mono)",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                  title={form.deviceId}
                >
                  {form.deviceId || "—"}
                </span>
                {form.deviceId ? (
                  <Button
                    type="text"
                    size="small"
                    data-track="settings.copy_device_id"
                    icon={<CopyOutlined />}
                    onClick={() => {
                      void navigator.clipboard
                        .writeText(form.deviceId)
                        .then(() => message.success("已复制设备 ID"))
                        .catch(() => message.error("复制失败"));
                    }}
                  />
                ) : null}
              </Flex>
            </div>
          </section>

          <section className="dm-card">
            <Flex align="flex-start" justify="space-between" gap={12} wrap>
              <div>
                <h2 className="dm-settings-card-title">网络代理</h2>
                <p className="dm-settings-card-desc">配置片源请求与下载所使用的代理方式。</p>
              </div>
              <Tag color={form.effectiveProxy ? "processing" : "default"} style={{ margin: 0 }}>
                当前生效：{form.effectiveProxy || "直连"}
              </Tag>
            </Flex>

            <Form.Item label="代理模式" style={{ marginBottom: form.proxyMode === "manual" ? 16 : 0 }}>
              <Radio.Group
                optionType="button"
                value={form.proxyMode}
                onChange={(event) => {
                  const value = event.target.value;
                  if (value === "none" || value === "system" || value === "manual") patch({ proxyMode: value });
                }}
              >
                <Radio value="none">直连</Radio>
                <Radio value="system">跟随系统代理</Radio>
                <Radio value="manual">手动配置</Radio>
              </Radio.Group>
            </Form.Item>

            {form.proxyMode === "manual" ? (
              <div
                style={{
                  padding: 16,
                  borderRadius: 12,
                  background: "var(--dm-surface-elevated)",
                  border: "1px solid var(--dm-border)",
                }}
              >
                <Form.Item label="协议">
                  <Radio.Group
                    optionType="button"
                    value={form.proxyType}
                    onChange={(event) => patch({ proxyType: event.target.value === "socks5" ? "socks5" : "http" })}
                  >
                    <Radio value="http">HTTP</Radio>
                    <Radio value="socks5">SOCKS5</Radio>
                  </Radio.Group>
                </Form.Item>

                <div className="dm-two-col">
                  <Form.Item label="主机地址">
                    <Input
                      value={form.proxyHost}
                      placeholder="127.0.0.1"
                      onChange={(event) => patch({ proxyHost: event.target.value })}
                    />
                  </Form.Item>
                  <Form.Item label="端口">
                    <Input
                      value={form.proxyPort}
                      placeholder="7890"
                      inputMode="numeric"
                      onChange={(event) => patch({ proxyPort: event.target.value })}
                    />
                  </Form.Item>
                </div>

                <div className="dm-two-col">
                  <Form.Item label="用户名（可选）" style={{ marginBottom: 0 }}>
                    <Input
                      value={form.proxyUsername}
                      onChange={(event) => patch({ proxyUsername: event.target.value })}
                    />
                  </Form.Item>
                  <Form.Item label="密码（可选）" style={{ marginBottom: 0 }}>
                    <Input.Password
                      value={form.proxyPassword}
                      onChange={(event) => patch({ proxyPassword: event.target.value })}
                    />
                  </Form.Item>
                </div>
              </div>
            ) : null}
          </section>
        </div>

        <div className="dm-settings-col">
          <section className="dm-card">
            <Flex align="center" justify="space-between" gap={8} wrap>
              <div>
                <h2 className="dm-settings-card-title">账号登录</h2>
                <p className="dm-settings-card-desc">
                  登录官方账号即可解析短剧分集与使用下载服务。
                </p>
              </div>
            </Flex>
            <Flex justify="space-between" align="center" gap={12} wrap style={{ marginTop: 12 }}>
              <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
                {form.accessToken ? `已登录（${form.account || "当前账号"}）` : "未登录"}
              </span>
              <Space size={8}>
                {form.accessToken ? (
                  <>
                    <Button onClick={onOpenLogin}>切换账号</Button>
                    <Button
                      danger
                      disabled={busy}
                      onClick={() => {
                        setBusy(true);
                        setError(null);
                        trackEvent("logout", {
                          eventType: "action",
                          page: "settings",
                          target: "auth.logout",
                          immediate: true,
                        });
                        void logoutAccount()
                          .then((next) => {
                            setForm(next);
                            message.success("已退出登录");
                          })
                          .catch((reason) => setError(errorText(reason)))
                          .finally(() => setBusy(false));
                      }}
                    >
                      退出登录
                    </Button>
                  </>
                ) : (
                  <Button type="primary" onClick={onOpenLogin}>
                    立即登录 / 注册
                  </Button>
                )}
              </Space>
            </Flex>

            <div
              style={{
                marginTop: 14,
                padding: "11px 14px",
                borderRadius: 12,
                background: "var(--dm-surface-elevated)",
                border: "1px solid var(--dm-border)",
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                flexWrap: "wrap",
              }}
            >
              <div>
                <div style={{ fontSize: 12.5, fontWeight: 600, color: "var(--dm-text)" }}>
                  云端转录计费标准
                </div>
                <div style={{ fontSize: 11.5, color: "var(--dm-text-secondary)", marginTop: 2 }}>
                  按分钟计费，不足 1 分钟按 1 分钟计 · 可在「转录引擎」切换本地 Whisper 免费离线转录
                </div>
              </div>
              <Space size={10} wrap>
                {typeof profile?.credits === "number" ? (
                  <span className="tabular-nums" style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                    余额 <strong style={{ color: "var(--dm-text)" }}>{profile.credits.toLocaleString("zh-CN")}</strong> 积分
                  </span>
                ) : null}
                <Tag color="purple" className="tabular-nums" style={{ margin: 0, fontWeight: 600 }}>
                  {transcribeRate} 积分 / 分钟
                </Tag>
                {form.accessToken ? (
                  <Button size="small" onClick={onOpenCreditHistory}>
                    积分流水
                  </Button>
                ) : null}
              </Space>
            </div>
          </section>

          <section className="dm-card">
            <h2 className="dm-settings-card-title">软件更新</h2>
            <p className="dm-settings-card-desc">
              启动后会自动检查新版本。发现更新时弹出说明；同一版本点过「稍后提醒」后，下次启动不再打扰。
            </p>
            <Flex align="center" justify="space-between" gap={12} wrap>
              <Flex align="baseline" gap={8} wrap style={{ fontSize: 13, color: "var(--dm-text)" }}>
                <span>
                  当前版本 <span className="tabular-nums">{versionLabel(version)}</span>
                </span>
                <span style={{ color: available ? "var(--dm-accent)" : "var(--dm-text-secondary)" }}>
                  {checking
                    ? "正在检查…"
                    : available
                      ? `可更新到 ${versionLabel(available.version)}`
                      : checked
                        ? "当前已是最新版本"
                        : "尚未检查"}
                </span>
              </Flex>
              <Space>
                <Button icon={<SyncOutlined />} onClick={onCheck} loading={checking} disabled={installing}>
                  检查更新
                </Button>
                {available ? (
                  <Button type="primary" icon={<CloudDownloadOutlined />} onClick={onOpenUpdate} disabled={installing}>
                    查看更新
                  </Button>
                ) : null}
              </Space>
            </Flex>
            {available ? (
              <div style={{ marginTop: 14 }}>
                <div style={{ marginBottom: 8, fontSize: 13, fontWeight: 600, color: "var(--dm-text)" }}>更新日志</div>
                <div className="dm-update-notes">{available.notes || "这个版本没有附带更新说明。"}</div>
              </div>
            ) : null}
            {checkError ? <Alert style={{ marginTop: 14 }} type="error" showIcon title={checkError} /> : null}
          </section>
        </div>
      </div>
        </>
      )}
    </Form>
  );
}
