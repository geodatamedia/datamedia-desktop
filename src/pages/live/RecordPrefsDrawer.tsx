import {
  BellOutlined,
  FolderOpenOutlined,
  HddOutlined,
  SafetyCertificateOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import { App as AntApp, Button, Drawer, Input, InputNumber, Select, Space, Switch, Tag } from "antd";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";

import {
  liveGetRecordPrefs,
  liveSaveRecordPrefs,
  pickDirectory,
  type LiveRecordPrefs,
} from "../../api";
import { errorText, formatBytes } from "../../format";

const DEFAULT_PREFS: LiveRecordPrefs = {
  saveDir: "",
  defaultQuality: "origin",
  defaultSegmentMinutes: 30,
  safeTsRemux: true,
  minFreeGb: 2,
  notifyDesktop: true,
  notifyWebhookUrl: "",
  notifyOnLive: true,
  notifyOnEnd: false,
};

const sectionCardStyle: CSSProperties = {
  background: "var(--dm-surface-solid)",
  border: "1px solid var(--dm-border)",
  borderRadius: 14,
  padding: "16px 18px",
  display: "flex",
  flexDirection: "column",
  gap: 14,
};

const rowDividerStyle: CSSProperties = {
  height: 1,
  background: "var(--dm-border)",
  margin: "0 -2px",
};

function SectionHeader({ icon, title }: { icon: ReactNode; title: string }) {
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
      <span
        style={{
          width: 24,
          height: 24,
          borderRadius: 7,
          background: "var(--dm-accent-soft)",
          color: "var(--dm-accent)",
          display: "inline-flex",
          alignItems: "center",
          justifyContent: "center",
          fontSize: 13,
          flexShrink: 0,
        }}
      >
        {icon}
      </span>
      <span style={{ fontSize: 13.5, fontWeight: 600, color: "var(--dm-text)" }}>{title}</span>
    </div>
  );
}

function SettingRow({
  title,
  badge,
  desc,
  control,
}: {
  title: string;
  badge?: ReactNode;
  desc: string;
  control: ReactNode;
}) {
  return (
    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16 }}>
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 13, fontWeight: 500, color: "var(--dm-text)" }}>{title}</span>
          {badge}
        </div>
        <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 2, lineHeight: 1.45 }}>
          {desc}
        </div>
      </div>
      <div style={{ flexShrink: 0 }}>{control}</div>
    </div>
  );
}

export default function RecordPrefsDrawer({
  open,
  diskFreeBytes,
  onClose,
  onSaved,
}: {
  open: boolean;
  diskFreeBytes: number;
  onClose: () => void;
  onSaved: (prefs: LiveRecordPrefs) => void;
}) {
  const { message } = AntApp.useApp();
  const [prefs, setPrefs] = useState<LiveRecordPrefs>(DEFAULT_PREFS);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    void liveGetRecordPrefs()
      .then((res) => setPrefs(res))
      .catch(() => undefined);
  }, [open]);

  const handlePickDir = async () => {
    try {
      const dir = await pickDirectory();
      if (dir) setPrefs((p) => ({ ...p, saveDir: dir }));
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const saved = await liveSaveRecordPrefs(prefs);
      message.success("录制设置已保存");
      onSaved(saved);
      onClose();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  const isLowDisk = diskFreeBytes > 0 && diskFreeBytes < prefs.minFreeGb * 1024 ** 3;

  return (
    <Drawer
      title="录制设置"
      open={open}
      onClose={onClose}
      width={460}
      styles={{
        body: {
          padding: "16px 20px",
          background: "var(--dm-bg)",
        },
        footer: {
          padding: "12px 20px",
          display: "flex",
          justifyContent: "flex-end",
        },
      }}
      footer={
        <Space size={10}>
          <Button onClick={onClose}>取消</Button>
          <Button type="primary" loading={saving} onClick={() => void handleSave()}>
            保存设置
          </Button>
        </Space>
      }
    >
      <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {/* 存储与画质 */}
        <div style={sectionCardStyle}>
          <SectionHeader icon={<VideoCameraOutlined />} title="存储与画质" />

          <div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: 6 }}>
              <span style={{ fontSize: 12.5, fontWeight: 500, color: "var(--dm-text)" }}>保存目录</span>
              <span
                className="tabular-nums"
                style={{
                  fontSize: 11.5,
                  color: isLowDisk ? "var(--dm-danger)" : "var(--dm-text-secondary)",
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 4,
                }}
              >
                <HddOutlined />
                剩余 {diskFreeBytes > 0 ? formatBytes(diskFreeBytes) : "检测中"}
              </span>
            </div>
            <Space.Compact style={{ width: "100%" }}>
              <Input
                value={prefs.saveDir}
                placeholder="默认保存至「下载/直播录制」"
                onChange={(e) => setPrefs((p) => ({ ...p, saveDir: e.target.value }))}
              />
              <Button icon={<FolderOpenOutlined />} onClick={() => void handlePickDir()}>
                选择
              </Button>
            </Space.Compact>
            <div style={{ fontSize: 11.5, color: "var(--dm-text-muted)", marginTop: 5 }}>
              录制文件将自动按主播分文件夹归档
            </div>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <div style={{ fontSize: 12.5, fontWeight: 500, color: "var(--dm-text)", marginBottom: 6 }}>
                默认画质
              </div>
              <Select
                value={prefs.defaultQuality}
                onChange={(v) => setPrefs((p) => ({ ...p, defaultQuality: v }))}
                style={{ width: "100%" }}
                options={[
                  { value: "origin", label: "原画（推荐）" },
                  { value: "hd", label: "高清" },
                  { value: "sd", label: "标清" },
                  { value: "ld", label: "流畅" },
                ]}
              />
            </div>
            <div>
              <div style={{ fontSize: 12.5, fontWeight: 500, color: "var(--dm-text)", marginBottom: 6 }}>
                自动分段
              </div>
              <Select
                value={prefs.defaultSegmentMinutes}
                onChange={(v) => setPrefs((p) => ({ ...p, defaultSegmentMinutes: v }))}
                style={{ width: "100%" }}
                options={[
                  { value: 0, label: "不分段" },
                  { value: 30, label: "每 30 分钟（推荐）" },
                  { value: 60, label: "每 60 分钟" },
                ]}
              />
            </div>
          </div>
        </div>

        {/* 录制保护 */}
        <div style={sectionCardStyle}>
          <SectionHeader icon={<SafetyCertificateOutlined />} title="录制保护" />

          <SettingRow
            title="防损坏保护"
            badge={
              <Tag color="green" style={{ margin: 0, fontSize: 11, lineHeight: "18px", padding: "0 6px" }}>
                推荐
              </Tag>
            }
            desc="异常中断时保留已录内容，结束后自动转为 MP4"
            control={
              <Switch
                checked={prefs.safeTsRemux}
                onChange={(v) => setPrefs((p) => ({ ...p, safeTsRemux: v }))}
              />
            }
          />

          <div style={rowDividerStyle} />

          <SettingRow
            title="磁盘空间保护"
            desc="剩余空间低于设定值时暂停新录制"
            control={
              <InputNumber
                min={0}
                max={200}
                value={prefs.minFreeGb}
                onChange={(v) => setPrefs((p) => ({ ...p, minFreeGb: Number(v || 0) }))}
                suffix="GB"
                style={{ width: 92 }}
              />
            }
          />
        </div>

        {/* 消息通知 */}
        <div style={sectionCardStyle}>
          <SectionHeader icon={<BellOutlined />} title="消息通知" />

          <SettingRow
            title="开播提醒"
            desc="监控的主播开播时推送通知"
            control={
              <Switch
                checked={prefs.notifyOnLive}
                onChange={(v) => setPrefs((p) => ({ ...p, notifyOnLive: v }))}
              />
            }
          />

          <div style={rowDividerStyle} />

          <SettingRow
            title="录制完成提醒"
            desc="主播下播且视频保存完成后推送通知"
            control={
              <Switch
                checked={prefs.notifyOnEnd}
                onChange={(v) => setPrefs((p) => ({ ...p, notifyOnEnd: v }))}
              />
            }
          />

          <div style={rowDividerStyle} />

          <div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: 6 }}>
              <span style={{ fontSize: 12.5, fontWeight: 500, color: "var(--dm-text)" }}>Webhook 推送</span>
              <span style={{ fontSize: 11.5, color: "var(--dm-text-muted)" }}>可选 · 飞书 / 企微 / 钉钉</span>
            </div>
            <Input
              value={prefs.notifyWebhookUrl}
              onChange={(e) => setPrefs((p) => ({ ...p, notifyWebhookUrl: e.target.value }))}
              placeholder="粘贴群机器人地址，留空仅应用内提醒"
              allowClear
            />
          </div>
        </div>
      </div>
    </Drawer>
  );
}
