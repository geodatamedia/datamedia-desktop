import {
  CaretRightOutlined,
  CheckCircleOutlined,
  CloudDownloadOutlined,
  DeleteOutlined,
  ExclamationCircleOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  PauseCircleOutlined,
  PauseOutlined,
} from "@ant-design/icons";
import { Button, Popconfirm, Progress, Space, Tag, Typography, Flex } from "antd";

import type { DownloadRow } from "../../api";
import { formatBytes, formatSpeed } from "../../format";

const STATUS_TAG: Record<string, { color: string; label: string }> = {
  downloading: { color: "processing", label: "下载中" },
  paused: { color: "warning", label: "已暂停" },
  completed: { color: "success", label: "已完成" },
  failed: { color: "error", label: "失败" },
};

function progressStatus(row: DownloadRow): "exception" | "success" | "active" | "normal" {
  if (row.status === "failed") return "exception";
  if (row.status === "completed") return "success";
  if (row.status === "downloading") return "active";
  return "normal";
}

export function statusBadgeClass(status: string): string {
  if (status === "downloading") return "is-downloading";
  if (status === "completed") return "is-completed";
  if (status === "paused") return "is-paused";
  if (status === "failed") return "is-failed";
  return "";
}

export function statusIcon(status: string) {
  if (status === "completed") return <CheckCircleOutlined />;
  if (status === "paused") return <PauseCircleOutlined />;
  if (status === "failed") return <ExclamationCircleOutlined />;
  return <CloudDownloadOutlined />;
}

export function DownloadRowMeta({
  row,
  speed,
  compact = false,
}: {
  row: DownloadRow;
  speed: number;
  compact?: boolean;
}) {
  const ratio =
    row.totalBytes > 0
      ? Math.min(1, row.completedBytes / row.totalBytes)
      : row.status === "completed"
        ? 1
        : 0;
  const percent = Math.round(ratio * 100);
  const tag = STATUS_TAG[row.status];

  return (
    <Flex vertical gap={compact ? 4 : 6} style={{ flex: 1, minWidth: 0 }}>
      <Flex align="center" gap={10} wrap>
        <Typography.Text
          ellipsis={{ tooltip: row.filename }}
          style={{ fontWeight: 600, fontSize: compact ? 13.5 : 14, maxWidth: "100%" }}
        >
          {row.filename}
        </Typography.Text>
        <Tag color={tag?.color} style={{ margin: 0 }}>
          {tag?.label ?? row.status}
        </Tag>
      </Flex>

      <Progress
        percent={percent}
        size="small"
        showInfo={false}
        status={progressStatus(row)}
        strokeColor={row.status === "downloading" ? "var(--dm-accent)" : undefined}
        style={{ margin: 0 }}
      />

      <Flex align="center" justify="space-between" gap={12} wrap>
        <span className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-secondary)" }}>
          {formatBytes(row.completedBytes)} / {formatBytes(row.totalBytes)} · {percent}%
          {row.status === "downloading" ? ` · ${formatSpeed(speed)}` : ""}
        </span>
        {row.error ? (
          <Typography.Text type="danger" style={{ fontSize: 12 }}>
            {row.error}
          </Typography.Text>
        ) : null}
      </Flex>
    </Flex>
  );
}

export function DownloadRowActions({
  row,
  deleteFile,
  onPause,
  onResume,
  onReveal,
  onRemove,
  onTranscribe,
}: {
  row: DownloadRow;
  deleteFile: boolean;
  onPause: (id: string) => void;
  onResume: (id: string) => void;
  onReveal: (dest: string) => void;
  onRemove: (id: string) => void;
  onTranscribe?: (row: DownloadRow) => void;
}) {
  return (
    <Space size={4} style={{ flexShrink: 0 }}>
      {row.status === "downloading" ? (
        <Button size="small" icon={<PauseOutlined />} onClick={() => onPause(row.id)}>
          暂停
        </Button>
      ) : null}
      {row.status === "paused" || row.status === "failed" ? (
        <Button size="small" type="primary" ghost icon={<CaretRightOutlined />} onClick={() => onResume(row.id)}>
          继续
        </Button>
      ) : null}
      {row.status === "completed" && onTranscribe ? (
        <Button size="small" icon={<FileTextOutlined />} onClick={() => onTranscribe(row)}>
          转文本
        </Button>
      ) : null}
      <Button size="small" icon={<FolderOpenOutlined />} onClick={() => onReveal(row.dest)}>
        打开位置
      </Button>
      <Popconfirm
        title="删除这个任务？"
        description={deleteFile ? "将同时删除磁盘上已下载的文件。" : "仅移除任务记录，保留本地文件。"}
        okText="删除"
        cancelText="取消"
        okButtonProps={{ danger: true }}
        onConfirm={() => onRemove(row.id)}
      >
        <Button size="small" danger icon={<DeleteOutlined />} aria-label="删除任务" />
      </Popconfirm>
    </Space>
  );
}
