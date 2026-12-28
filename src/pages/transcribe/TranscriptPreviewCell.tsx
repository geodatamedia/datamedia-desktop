import { CopyOutlined, EyeOutlined } from "@ant-design/icons";
import { Button, Popover, Space, Switch, Typography } from "antd";
import { useMemo, useState } from "react";

import type { TranscribeTaskRow } from "../../api";
import {
  formatSegmentTimestamp,
  formatTranscriptForCopy,
  parseSegments,
} from "./transcriptUtils";

/** 表格内联文稿预览单元格：2 行省略 + 悬浮/点击快捷预览 + 时间轴切换 + 全屏详情 */
export default function TranscriptPreviewCell({
  task,
  onOpenFull,
  onCopy,
}: {
  task: TranscribeTaskRow;
  onOpenFull: (task: TranscribeTaskRow, showTimestamps: boolean) => void;
  onCopy: (text: string) => void;
}) {
  const [popoverOpen, setPopoverOpen] = useState(false);
  const [showTimestamps, setShowTimestamps] = useState(true);
  const segments = useMemo(() => parseSegments(task), [task]);

  if (!task.transcript) {
    if (task.error) {
      return <span style={{ fontSize: 12, color: "#dc2626" }}>{task.error}</span>;
    }
    return <span style={{ opacity: 0.4 }}>—</span>;
  }

  const popoverContent = (
    <div style={{ width: 480, maxWidth: "min(480px, 76vw)" }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          paddingBottom: 8,
          marginBottom: 8,
          borderBottom: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
        }}
      >
        <Space size={10}>
          <span style={{ fontWeight: 700, fontSize: 13 }}>内容详情</span>
          {segments.length > 0 ? (
            <Space size={4}>
              <span style={{ fontSize: 12, opacity: 0.6 }}>时间轴</span>
              <Switch size="small" checked={showTimestamps} onChange={setShowTimestamps} />
            </Space>
          ) : null}
        </Space>
        <Space size={4}>
          <Button
            size="small"
            type="text"
            icon={<CopyOutlined />}
            onClick={() => onCopy(formatTranscriptForCopy(task, segments, showTimestamps))}
          >
            复制
          </Button>
          <Button
            size="small"
            type="text"
            icon={<EyeOutlined />}
            onClick={() => {
              setPopoverOpen(false);
              onOpenFull(task, showTimestamps);
            }}
          >
            全屏
          </Button>
        </Space>
      </div>

      <div
        style={{
          maxHeight: 360,
          minHeight: 100,
          overflowY: "auto",
          lineHeight: 1.75,
          fontSize: 13,
          userSelect: "text",
        }}
      >
        {showTimestamps && segments.length > 0 ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {segments.map((seg, idx) => (
              <div key={idx} style={{ display: "flex", gap: 8, alignItems: "flex-start" }}>
                <span
                  style={{
                    flexShrink: 0,
                    whiteSpace: "nowrap",
                    fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
                    fontSize: 12,
                    color: "#e11d48",
                    paddingTop: 1,
                  }}
                >
                  [{formatSegmentTimestamp(seg)}]
                </span>
                <span style={{ wordBreak: "break-word" }}>{seg.text}</span>
              </div>
            ))}
          </div>
        ) : (
          <div style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}>{task.transcript}</div>
        )}
      </div>
    </div>
  );

  return (
    <Popover
      content={popoverContent}
      trigger={["hover", "click"]}
      placement="topLeft"
      open={popoverOpen}
      onOpenChange={setPopoverOpen}
      mouseLeaveDelay={0.35}
    >
      <div style={{ cursor: "pointer" }}>
        <Typography.Paragraph
          ellipsis={{ rows: 2 }}
          style={{ marginBottom: 0, fontSize: 13, opacity: 0.85 }}
        >
          {task.transcript}
        </Typography.Paragraph>
      </div>
    </Popover>
  );
}
