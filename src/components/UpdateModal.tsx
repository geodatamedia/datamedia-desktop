import { Alert, Modal, Progress } from "antd";

import { formatBytes, versionLabel } from "../format";
import type { AvailableUpdate } from "../updater";

function publishedLabel(value: string | null): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleDateString("zh-CN", { year: "numeric", month: "long", day: "numeric" });
}

export default function UpdateModal({
  open,
  available,
  installing,
  downloaded,
  total,
  installError,
  onInstall,
  onDismiss,
}: {
  open: boolean;
  available: AvailableUpdate | null;
  installing: boolean;
  downloaded: number;
  total: number;
  installError: string | null;
  onInstall: () => void;
  onDismiss: () => void;
}) {
  const when = available ? publishedLabel(available.publishedAt) : null;
  const percent = total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : null;

  return (
    <Modal
      title={available ? `发现新版本 ${versionLabel(available.version)}` : "软件更新"}
      open={open}
      onOk={onInstall}
      onCancel={onDismiss}
      okText={installing ? "正在更新" : "立即更新"}
      cancelText="稍后提醒"
      confirmLoading={installing}
      okButtonProps={{ disabled: !available }}
      cancelButtonProps={{ disabled: installing }}
      closable={!installing}
      maskClosable={!installing}
      keyboard={!installing}
      width={480}
    >
      {available ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 14, paddingTop: 4 }}>
          <div style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>
            <span className="tabular-nums">
              {versionLabel(available.currentVersion)} → {versionLabel(available.version)}
            </span>
            {when ? ` · ${when} 发布` : ""}
          </div>
          <div>
            <div style={{ marginBottom: 8, fontSize: 13, fontWeight: 600, color: "var(--dm-text)" }}>更新日志</div>
            <div className="dm-update-notes">{available.notes || "这个版本没有附带更新说明。"}</div>
          </div>
          {installing ? (
            <div aria-live="polite">
              {percent !== null ? <Progress percent={percent} status="active" /> : null}
              <div className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-secondary)" }}>
                {total > 0
                  ? `正在下载 ${formatBytes(downloaded)} / ${formatBytes(total)}，完成后会重新打开`
                  : `正在下载 ${formatBytes(downloaded)}，完成后会重新打开`}
              </div>
            </div>
          ) : null}
          {installError ? <Alert type="error" showIcon title={installError} /> : null}
        </div>
      ) : null}
    </Modal>
  );
}
