import {
  ClockCircleOutlined,
  CopyOutlined,
  DownloadOutlined,
  FileTextOutlined,
  SearchOutlined,
} from "@ant-design/icons";
import { Button, Input, Modal, Space, Switch, Tag } from "antd";
import { useEffect, useMemo, useState } from "react";

import type { TranscribeTaskRow } from "../../api";
import {
  formatSegmentTimestamp,
  formatTranscriptForCopy,
  highlightMatch,
  parseSegments,
} from "./transcriptUtils";

export default function TranscriptDetailModal({
  task,
  initialShowTimestamps,
  onClose,
  onCopy,
  onExport,
}: {
  task: TranscribeTaskRow | null;
  initialShowTimestamps: boolean;
  onClose: () => void;
  onCopy: (text: string) => void;
  onExport: (task: TranscribeTaskRow, ext: "txt" | "srt", withTimestamps?: boolean) => void;
}) {
  const [showTimestamps, setShowTimestamps] = useState(initialShowTimestamps);
  const [search, setSearch] = useState("");

  useEffect(() => {
    setShowTimestamps(initialShowTimestamps);
    setSearch("");
  }, [task?.id, initialShowTimestamps]);

  const segments = useMemo(() => (task ? parseSegments(task) : []), [task]);

  return (
    <Modal
      open={Boolean(task)}
      onCancel={onClose}
      width={760}
      title={
        task ? (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              flexWrap: "wrap",
              gap: 10,
              paddingRight: 28,
            }}
          >
            <Space size={8}>
              <FileTextOutlined />
              <span>{task.title}</span>
              <Tag style={{ margin: 0 }}>{task.transcript.length} 字</Tag>
            </Space>
            {segments.length > 0 ? (
              <Space size={6}>
                <ClockCircleOutlined style={{ opacity: 0.55 }} />
                <span style={{ fontSize: 13, fontWeight: 400, opacity: 0.7 }}>显示时间轴</span>
                <Switch size="small" checked={showTimestamps} onChange={setShowTimestamps} />
              </Space>
            ) : null}
          </div>
        ) : (
          "内容详情"
        )
      }
      footer={
        task ? (
          <Space wrap>
            <Button
              icon={<CopyOutlined />}
              onClick={() => onCopy(formatTranscriptForCopy(task, segments, showTimestamps))}
            >
              {showTimestamps && segments.length > 0 ? "复制带时间轴" : "复制全文"}
            </Button>
            <Button icon={<DownloadOutlined />} onClick={() => onExport(task, "txt", showTimestamps)}>
              导出文稿
            </Button>
            <Button onClick={() => onExport(task, "srt")}>导出字幕</Button>
            <Button type="primary" onClick={onClose}>
              关闭
            </Button>
          </Space>
        ) : null
      }
    >
      {task ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 12, paddingTop: 4 }}>
          <Input
            prefix={<SearchOutlined />}
            placeholder="在文稿内搜索关键词高亮定位..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            allowClear
          />
          <div
            style={{
              maxHeight: "62vh",
              minHeight: 220,
              overflowY: "auto",
              padding: "12px 14px",
              borderRadius: 10,
              border: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
              background: "var(--dm-surface, rgba(255,255,255,0.03))",
              lineHeight: 1.85,
              fontSize: 14,
              userSelect: "text",
            }}
          >
            {showTimestamps && segments.length > 0 ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                {segments.map((seg, idx) => (
                  <div key={idx} style={{ display: "flex", gap: 10, alignItems: "flex-start" }}>
                    <span
                      style={{
                        flexShrink: 0,
                        whiteSpace: "nowrap",
                        fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
                        fontSize: 13,
                        color: "#e11d48",
                        paddingTop: 1,
                      }}
                    >
                      [{formatSegmentTimestamp(seg)}]
                    </span>
                    <span style={{ wordBreak: "break-word" }}>
                      {highlightMatch(String(seg.text || ""), search)}
                    </span>
                  </div>
                ))}
              </div>
            ) : (
              <div style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}>
                {highlightMatch(task.transcript, search)}
              </div>
            )}
          </div>
        </div>
      ) : null}
    </Modal>
  );
}
