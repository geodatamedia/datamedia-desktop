import {
  AudioOutlined,
  DeleteOutlined,
  EyeOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  SettingOutlined,
  StopOutlined,
  ThunderboltOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import { Button, Popconfirm, Space, Tag, Tooltip } from "antd";
import { memo } from "react";

import type { LiveAsrCaptionEvent, LiveRoomSnapshot } from "../../api";
import { formatBytes } from "../../format";
import { formatLiveDuration, PLATFORM_META, QUALITY_META, STATUS_META } from "./constants";

interface RoomCardProps {
  room: LiveRoomSnapshot;
  liveCaption?: LiveAsrCaptionEvent;
  onStart: (id: string) => void;
  onStop: (id: string) => void;
  onToggleRec: (room: LiveRoomSnapshot) => void;
  onFocus: (id: string) => void;
  onOpenCaption: (id: string) => void;
  onRevealRecord: (path: string) => void;
  onTranscribeRecord: (room: LiveRoomSnapshot) => void;
  onEdit: (room: LiveRoomSnapshot) => void;
  onRemove: (id: string) => void;
}

function RoomCard({
  room: r,
  liveCaption,
  onStart,
  onStop,
  onToggleRec,
  onFocus,
  onOpenCaption,
  onRevealRecord,
  onTranscribeRecord,
  onEdit,
  onRemove,
}: RoomCardProps) {
  const running = r.status !== "idle";
  const isLive = r.status === "live";
  const meta = STATUS_META[r.status] || { label: r.status, color: "default" };
  const plat = r.platform || "douyin";
  const platMeta = PLATFORM_META[plat] || { label: plat, color: "default" };
  const supportsDanmaku = plat === "douyin" || plat === "bilibili";
  const giftUnitLabel = plat === "bilibili" ? "累计电池" : "累计抖币";

  return (
    <div className={`dm-live-card${r.recording ? " is-recording" : ""}`}>
      <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 8 }}>
        <div style={{ minWidth: 0, flex: 1 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
            <Tag color={platMeta.color} style={{ margin: 0, fontWeight: 600 }}>
              {platMeta.label}
            </Tag>
            <span style={{ fontWeight: 700, fontSize: 15 }}>
              {r.anchorName || (r.webRid ? `直播间 ${r.webRid}` : r.sourceUrl)}
            </span>
            {r.tag ? <Tag color="geekblue" style={{ margin: 0 }}>{r.tag}</Tag> : null}
          </div>
          <div
            style={{
              fontSize: 12,
              opacity: 0.72,
              marginTop: 2,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
            title={isLive && r.title ? r.title : `房间号: ${r.webRid || "识别中"}`}
          >
            {isLive && r.title ? r.title : `房间号: ${r.webRid || "识别中"}`}
          </div>
        </div>
        <Tooltip title={r.error || undefined}>
          <Tag color={meta.color} style={{ margin: 0 }}>
            {meta.label}
          </Tag>
        </Tooltip>
      </div>

      {/* 实时录制遥测条或录制配置标签 */}
      {r.recording ? (
        <div
          className="tabular-nums"
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "7px 10px",
            borderRadius: 8,
            background: "rgba(225, 29, 72, 0.1)",
            color: "#e11d48",
            fontSize: 12,
            fontWeight: 600,
          }}
        >
          <Space size={6}>
            <span className="dm-rec-dot" />
            <span>
              {r.recordMode === "audio"
                ? "正在录音频"
                : `正在录视频 (${QUALITY_META[r.recordQuality] || "原画"})`}
            </span>
          </Space>
          <span>
            {formatLiveDuration(r.recordDurationSec)} · {formatBytes(r.recordBytes)}
          </span>
        </div>
      ) : (
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
          {r.recordMode === "video" ? (
            <Tag icon={<VideoCameraOutlined />} style={{ margin: 0 }}>
              开播录视频 · {QUALITY_META[r.recordQuality] || "原画"}
              {r.segmentMinutes > 0 ? ` · ${r.segmentMinutes}分分段` : ""}
            </Tag>
          ) : r.recordMode === "audio" ? (
            <Tag icon={<AudioOutlined />} style={{ margin: 0 }}>
              开播录音频
            </Tag>
          ) : null}
          {r.transcribeMode === "realtime" ? (
            <Tag color="purple" icon={<FileTextOutlined />} style={{ margin: 0 }}>
              边播边转
            </Tag>
          ) : r.transcribeMode === "after_live" ? (
            <Tag color="cyan" icon={<FileTextOutlined />} style={{ margin: 0 }}>
              下播转文本
            </Tag>
          ) : null}
        </div>
      )}

      {/* 紧凑单行实时字幕条（点击直达实时口播） */}
      {liveCaption && (liveCaption.active || liveCaption.committedSegments.length > 0) ? (
        <button
          type="button"
          onClick={() => onOpenCaption(r.id)}
          style={{
            width: "100%",
            textAlign: "left",
            padding: "6px 10px",
            borderRadius: 8,
            border: "1px solid rgba(124, 58, 237, 0.2)",
            background: "rgba(124, 58, 237, 0.05)",
            cursor: "pointer",
            display: "flex",
            alignItems: "center",
            gap: 6,
            minWidth: 0,
          }}
          title="点击查看完整实时口播字幕"
        >
          <ThunderboltOutlined style={{ color: "#7c3aed", fontSize: 12, flexShrink: 0 }} />
          <span
            style={{
              fontSize: 12,
              color: "var(--dm-text)",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
              flex: 1,
            }}
          >
            {liveCaption.partialText ||
              liveCaption.committedSegments[liveCaption.committedSegments.length - 1]?.text ||
              "实时字幕聆听中..."}
          </span>
        </button>
      ) : null}

      {/* 实时数据指标 */}
      <div
        className="tabular-nums"
        style={{
          display: "grid",
          gridTemplateColumns: supportsDanmaku ? "1fr 1fr 1fr" : "1fr 1fr",
          gap: 8,
          padding: "8px 10px",
          borderRadius: 8,
          background: "rgba(148, 163, 184, 0.08)",
          fontSize: 12,
        }}
      >
        <div>
          <div style={{ opacity: 0.6, fontSize: 11 }}>在线人数</div>
          <div style={{ fontWeight: 700 }}>{r.viewerCount.toLocaleString()}</div>
        </div>
        {supportsDanmaku ? (
          <>
            <div>
              <div style={{ opacity: 0.6, fontSize: 11 }}>累计弹幕</div>
              <div style={{ fontWeight: 700 }}>{r.chatCount.toLocaleString()}</div>
            </div>
            <div>
              <div style={{ opacity: 0.6, fontSize: 11 }}>{giftUnitLabel}</div>
              <div style={{ fontWeight: 700, color: "#d97706" }}>
                {r.diamondTotal.toLocaleString()}
              </div>
            </div>
          </>
        ) : (
          <div>
            <div style={{ opacity: 0.6, fontSize: 11 }}>值守模式</div>
            <div style={{ fontWeight: 600 }}>开播自动录制</div>
          </div>
        )}
      </div>

      {/* 独立操作按钮 */}
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6, flexWrap: "wrap" }}>
        <Space size={6}>
          <Button
            size="small"
            type={running ? "default" : "primary"}
            icon={running ? <PauseCircleOutlined /> : <PlayCircleOutlined />}
            onClick={() => (running ? onStop(r.id) : onStart(r.id))}
          >
            {running ? "停止" : "启动"}
          </Button>
          {isLive ? (
            <Button
              size="small"
              danger={r.recording}
              icon={r.recording ? <StopOutlined /> : <VideoCameraOutlined />}
              onClick={() => onToggleRec(r)}
            >
              {r.recording ? "停录" : "开录"}
            </Button>
          ) : null}
          {supportsDanmaku ? (
            <Button size="small" icon={<EyeOutlined />} onClick={() => onFocus(r.id)}>
              动态
            </Button>
          ) : r.transcribeMode === "realtime" ||
            (liveCaption && (liveCaption.active || liveCaption.committedSegments.length > 0)) ? (
            <Button size="small" icon={<ThunderboltOutlined />} onClick={() => onOpenCaption(r.id)}>
              字幕
            </Button>
          ) : null}
        </Space>
        <Space size={4}>
          {r.recordPath ? (
            <>
              <Tooltip title="打开最新录制文件位置">
                <Button
                  size="small"
                  icon={<FolderOpenOutlined />}
                  onClick={() => onRevealRecord(r.recordPath!)}
                />
              </Tooltip>
              <Tooltip title="最新录制一键转文本">
                <Button
                  size="small"
                  icon={<FileTextOutlined />}
                  onClick={() => onTranscribeRecord(r)}
                />
              </Tooltip>
            </>
          ) : null}
          <Tooltip title="房间设置">
            <Button size="small" icon={<SettingOutlined />} onClick={() => onEdit(r)} />
          </Tooltip>
          <Popconfirm
            title="移除该直播间及其历史记录？"
            okText="移除"
            cancelText="取消"
            onConfirm={() => onRemove(r.id)}
          >
            <Button size="small" danger icon={<DeleteOutlined />} />
          </Popconfirm>
        </Space>
      </div>
    </div>
  );
}

export default memo(RoomCard);
