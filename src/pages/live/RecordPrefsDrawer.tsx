import { BellOutlined, FolderOpenOutlined, SafetyCertificateOutlined } from "@ant-design/icons";
import { App as AntApp, Button, Divider, Drawer, Input, InputNumber, Select, Space, Switch } from "antd";
import { useEffect, useState } from "react";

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
      message.success("录制偏好设置已保存");
      onSaved(saved);
      onClose();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Drawer
      title="直播录制与通知设置"
      open={open}
      onClose={onClose}
      width={460}
      extra={
        <Space>
          <Button onClick={onClose}>取消</Button>
          <Button type="primary" loading={saving} onClick={() => void handleSave()}>
            保存设置
          </Button>
        </Space>
      }
    >
      <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        <div>
          <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}>录制保存目录</div>
          <Space.Compact style={{ width: "100%" }}>
            <Input
              value={prefs.saveDir}
              placeholder="留空则保存在默认下载目录的「直播录制」文件夹"
              onChange={(e) => setPrefs((p) => ({ ...p, saveDir: e.target.value }))}
            />
            <Button icon={<FolderOpenOutlined />} onClick={() => void handlePickDir()}>
              选择
            </Button>
          </Space.Compact>
          <div style={{ fontSize: 12, opacity: 0.6, marginTop: 4 }}>
            自动按主播建子文件夹归档 · 当前磁盘剩余：
            <strong style={{ color: diskFreeBytes > 0 && diskFreeBytes < prefs.minFreeGb * 1024 ** 3 ? "#dc2626" : undefined }}>
              {diskFreeBytes > 0 ? formatBytes(diskFreeBytes) : "检测中"}
            </strong>
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div>
            <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}>默认录制画质</div>
            <Select
              value={prefs.defaultQuality}
              onChange={(v) => setPrefs((p) => ({ ...p, defaultQuality: v }))}
              style={{ width: "100%" }}
              options={[
                { value: "origin", label: "原画（最高清）" },
                { value: "hd", label: "高清（均衡）" },
                { value: "sd", label: "标清（省空间）" },
                { value: "ld", label: "流畅（最省空间）" },
              ]}
            />
          </div>
          <div>
            <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}>自动分段时长</div>
            <Select
              value={prefs.defaultSegmentMinutes}
              onChange={(v) => setPrefs((p) => ({ ...p, defaultSegmentMinutes: v }))}
              style={{ width: "100%" }}
              options={[
                { value: 0, label: "不分段（整场单文件）" },
                { value: 30, label: "每 30 分钟自动分段（推荐）" },
                { value: 60, label: "每 60 分钟自动分段" },
              ]}
            />
          </div>
        </div>

        <div
          style={{
            padding: "12px 14px",
            borderRadius: 10,
            border: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
            display: "flex",
            flexDirection: "column",
            gap: 12,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
            <div>
              <div style={{ fontSize: 13, fontWeight: 600 }}>
                <SafetyCertificateOutlined style={{ marginRight: 6, color: "#16a34a" }} />
                防断电坏片保护（推荐开启）
              </div>
              <div style={{ fontSize: 12, opacity: 0.65 }}>
                录制时采用高容错流式封装，分段或下播后自动秒转为通用 MP4，断网强退也不坏片
              </div>
            </div>
            <Switch
              checked={prefs.safeTsRemux}
              onChange={(v) => setPrefs((p) => ({ ...p, safeTsRemux: v }))}
            />
          </div>

          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
            <div>
              <div style={{ fontSize: 13, fontWeight: 600 }}>硬盘剩余空间保护</div>
              <div style={{ fontSize: 12, opacity: 0.65 }}>低于设定值自动停止新录制，防止写满磁盘</div>
            </div>
            <Space size={6}>
              <InputNumber
                min={0}
                max={200}
                value={prefs.minFreeGb}
                onChange={(v) => setPrefs((p) => ({ ...p, minFreeGb: Number(v || 0) }))}
                style={{ width: 78 }}
              />
              <span style={{ fontSize: 12, opacity: 0.7 }}>GB</span>
            </Space>
          </div>
        </div>

        <Divider style={{ margin: "4px 0" }} />

        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ fontSize: 14, fontWeight: 700 }}>
            <BellOutlined style={{ marginRight: 6 }} />
            开播 / 下播消息通知
          </div>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <span style={{ fontSize: 13 }}>主播开播时发送提醒</span>
            <Switch
              checked={prefs.notifyOnLive}
              onChange={(v) => setPrefs((p) => ({ ...p, notifyOnLive: v }))}
            />
          </div>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <span style={{ fontSize: 13 }}>主播下播录完时发送提醒</span>
            <Switch
              checked={prefs.notifyOnEnd}
              onChange={(v) => setPrefs((p) => ({ ...p, notifyOnEnd: v }))}
            />
          </div>
          <div>
            <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 4 }}>
              群机器人通知地址（可选，支持飞书 / 企业微信 / 钉钉）
            </div>
            <Input
              value={prefs.notifyWebhookUrl}
              onChange={(e) => setPrefs((p) => ({ ...p, notifyWebhookUrl: e.target.value }))}
              placeholder="粘贴群机器人 Webhook 地址，留空则仅客户端内提醒"
            />
          </div>
        </div>
      </div>
    </Drawer>
  );
}
