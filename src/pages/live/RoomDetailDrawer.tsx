import {
  AlertOutlined,
  ArrowDownOutlined,
  CopyOutlined,
  DeleteOutlined,
  DownloadOutlined,
  FileTextOutlined,
  SearchOutlined,
  SettingOutlined,
  StopOutlined,
  ThunderboltOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import {
  Alert,
  App as AntApp,
  Badge,
  Button,
  Drawer,
  Empty,
  Input,
  Popconfirm,
  Segmented,
  Space,
  Tag,
  Tooltip,
} from "antd";
import { memo, useEffect, useMemo, useRef, useState } from "react";

import {
  liveClearEvents,
  liveUpdateRoomRules,
  transcribeExportText,
  type LiveAsrCaptionEvent,
  type LiveAsrSegment,
  type LiveEventRow,
  type LiveRoomSnapshot,
} from "../../api";
import { errorText, formatBytes } from "../../format";
import { highlightMatch } from "../transcribe/transcriptUtils";
import { formatLiveDuration, formatTime, PLATFORM_META, STATUS_META } from "./constants";

interface RoomDetailDrawerProps {
  room: LiveRoomSnapshot | null;
  events: LiveEventRow[];
  loadingEvents: boolean;
  eventTab: string;
  onEventTabChange: (tab: string) => void;
  liveCaption?: LiveAsrCaptionEvent;
  asrProvider: string;
  tinyasrReady: boolean;
  onClose: () => void;
  onToggleRec: (room: LiveRoomSnapshot) => void;
  onEditRoom: (room: LiveRoomSnapshot) => void;
  onExportCsv: (roomId: string) => void;
  onClearedEvents: () => void;
  onRefreshDashboard: () => Promise<void>;
  onOpenEngineSettings: () => void;
  onOpenTranscribeCenter: () => void;
}

function fmtCaptionTs(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const mm = String(Math.floor(s / 60)).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return `${mm}:${ss}`;
}

function fmtSrtTs(sec: number): string {
  const ms = Math.max(0, Math.round(sec * 1000));
  const h = String(Math.floor(ms / 3600000)).padStart(2, "0");
  const m = String(Math.floor((ms % 3600000) / 60000)).padStart(2, "0");
  const s = String(Math.floor((ms % 60000) / 1000)).padStart(2, "0");
  const rem = String(ms % 1000).padStart(3, "0");
  return `${h}:${m}:${s},${rem}`;
}

function RoomDetailDrawer({
  room,
  events,
  loadingEvents,
  eventTab,
  onEventTabChange,
  liveCaption,
  asrProvider,
  tinyasrReady,
  onClose,
  onToggleRec,
  onEditRoom,
  onExportCsv,
  onClearedEvents,
  onRefreshDashboard,
  onOpenEngineSettings,
  onOpenTranscribeCenter,
}: RoomDetailDrawerProps) {
  const { message } = AntApp.useApp();
  const [captionKeyword, setCaptionKeyword] = useState("");
  const [eventKeyword, setEventKeyword] = useState("");
  const [togglingRealtime, setTogglingRealtime] = useState(false);
  const [pinnedToBottom, setPinnedToBottom] = useState(true);
  const [visibleEventCount, setVisibleEventCount] = useState(80);
  const captionScrollRef = useRef<HTMLDivElement | null>(null);

  // 切换房间时重置搜索与滚动锁定
  useEffect(() => {
    setCaptionKeyword("");
    setEventKeyword("");
    setPinnedToBottom(true);
    setVisibleEventCount(80);
  }, [room?.id]);

  // 仅当用户处于底部附近且未在搜索时自动滚底，避免阅读历史时抢滚动条
  useEffect(() => {
    if (!pinnedToBottom || captionKeyword.trim()) return;
    const el = captionScrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [liveCaption, pinnedToBottom, captionKeyword]);

  const plat = room?.platform || "douyin";
  const platMeta = PLATFORM_META[plat] || { label: plat, color: "default" };
  const statusMeta = room ? STATUS_META[room.status] || { label: room.status, color: "default" } : null;
  const supportsDanmaku = plat === "douyin" || plat === "bilibili";
  const giftUnit = plat === "bilibili" ? "电池" : "抖币";

  const segs: LiveAsrSegment[] = useMemo(
    () => liveCaption?.committedSegments ?? [],
    [liveCaption?.committedSegments],
  );

  const filteredSegs = useMemo(() => {
    const kw = captionKeyword.trim().toLowerCase();
    if (!kw) return segs;
    return segs.filter((s) => s.text.toLowerCase().includes(kw));
  }, [segs, captionKeyword]);

  const filteredEvents = useMemo(() => {
    const kw = eventKeyword.trim().toLowerCase();
    if (!kw) return events;
    return events.filter((ev) =>
      [ev.userName, ev.content, ev.giftName].join(" ").toLowerCase().includes(kw),
    );
  }, [events, eventKeyword]);

  const totalChars =
    segs.reduce((acc, s) => acc + s.text.length, 0) + (liveCaption?.partialText?.length ?? 0);

  const tinyEnabledAndReady = asrProvider === "tinyasr" && tinyasrReady;
  const roomRealtimeOn = room?.transcribeMode === "realtime";
  const roomIsLive = room?.status === "live";

  const handleToggleRealtime = async () => {
    if (!room) return;
    if (!roomRealtimeOn && !tinyEnabledAndReady) {
      onClose();
      onOpenEngineSettings();
      return;
    }
    setTogglingRealtime(true);
    try {
      const nextMode = roomRealtimeOn ? "none" : "realtime";
      await liveUpdateRoomRules({
        id: room.id,
        tag: room.tag,
        keywords: room.keywords,
        minGiftDiamond: room.minGiftDiamond,
        accountId: room.accountId,
        recordMode: (room.recordMode as "none" | "video" | "audio") || "none",
        transcribeMode: nextMode,
        recordQuality: (room.recordQuality as "origin" | "hd" | "sd" | "ld") || "origin",
        segmentMinutes: room.segmentMinutes,
      });
      await onRefreshDashboard();
      message.success(
        nextMode === "realtime"
          ? "已开启本房间「边播边转」，正在接入实时字幕..."
          : "已关闭本房间实时字幕",
      );
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setTogglingRealtime(false);
    }
  };

  const copyText = (text: string, okMsg = "已复制到剪贴板") => {
    if (!text.trim()) return;
    void navigator.clipboard
      .writeText(text)
      .then(() => message.success(okMsg))
      .catch(() => message.error("复制失败"));
  };

  const handleCopyAllCaptions = () => {
    const text = [...segs.map((s) => s.text), liveCaption?.partialText || ""]
      .filter(Boolean)
      .join("\n");
    copyText(text, "已复制实时口播全文");
  };

  const handleExportSrt = () => {
    if (!segs.length) return;
    const srt = segs
      .map(
        (seg, i) =>
          `${i + 1}\n${fmtSrtTs(seg.start)} --> ${fmtSrtTs(Math.max(seg.end, seg.start + 0.5))}\n${seg.text}`,
      )
      .join("\n\n");
    void transcribeExportText(`${room?.anchorName || "直播实时口播"}.srt`, srt, "srt")
      .then((saved) => {
        if (saved) message.success(`已导出 SRT 字幕至 ${saved}`);
      })
      .catch((e) => message.error(errorText(e)));
  };

  const handleCaptionScroll = () => {
    const el = captionScrollRef.current;
    if (!el) return;
    const nearBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 64;
    setPinnedToBottom(nearBottom);
  };

  const scrollToBottom = () => {
    const el = captionScrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
      setPinnedToBottom(true);
    }
  };

  return (
    <Drawer
      open={Boolean(room)}
      onClose={onClose}
      destroyOnHidden
      width={supportsDanmaku ? "min(1080px, 92vw)" : "min(740px, 88vw)"}
      styles={{ body: { padding: "14px 18px", display: "flex", flexDirection: "column", gap: 12 } }}
      title={
        room ? (
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <Tag color={platMeta.color} style={{ margin: 0, fontWeight: 600 }}>
              {platMeta.label}
            </Tag>
            <span style={{ fontWeight: 700 }}>
              {room.anchorName || `直播间 ${room.webRid}`}
            </span>
            {statusMeta ? (
              <Tag color={statusMeta.color} style={{ margin: 0 }}>
                {statusMeta.label}
              </Tag>
            ) : null}
            <span className="tabular-nums" style={{ fontSize: 12, opacity: 0.65, fontWeight: 400 }}>
              在线 {room.viewerCount.toLocaleString()}
              {supportsDanmaku
                ? ` · 弹幕 ${room.chatCount.toLocaleString()} · ${giftUnit} ${room.diamondTotal.toLocaleString()}`
                : ""}
            </span>
            {room.recording ? (
              <Tag color="red" className="tabular-nums" style={{ margin: 0, fontSize: 11.5 }}>
                录制中 {formatLiveDuration(room.recordDurationSec)} · {formatBytes(room.recordBytes)}
              </Tag>
            ) : null}
          </div>
        ) : (
          "直播间工作台"
        )
      }
      extra={
        room ? (
          <Space size={6} wrap>
            {roomIsLive ? (
              <Button
                size="small"
                danger={room.recording}
                icon={room.recording ? <StopOutlined /> : <VideoCameraOutlined />}
                onClick={() => onToggleRec(room)}
              >
                {room.recording ? "停录" : "开录"}
              </Button>
            ) : null}
            <Tooltip
              title={
                roomRealtimeOn
                  ? "点击关闭本房间实时字幕"
                  : tinyEnabledAndReady
                    ? "点击立即开启本房间 TinyASR 秒级实时字幕"
                    : "需先在「语音模型」下载 TinyASR 模型"
              }
            >
              <Button
                size="small"
                type={roomRealtimeOn ? "primary" : "default"}
                icon={<ThunderboltOutlined />}
                loading={togglingRealtime}
                onClick={() => void handleToggleRealtime()}
              >
                {roomRealtimeOn ? "实时字幕：开" : "开启实时字幕"}
              </Button>
            </Tooltip>
            <Button
              size="small"
              icon={<SettingOutlined />}
              onClick={() => onEditRoom(room)}
            >
              房间设置
            </Button>
          </Space>
        ) : null
      }
    >
      {room ? (
        <div
          style={{
            flex: 1,
            minHeight: 0,
            display: "grid",
            gridTemplateColumns: supportsDanmaku
              ? "minmax(0, 1.15fr) minmax(0, 0.85fr)"
              : "minmax(0, 1fr)",
            gap: 14,
          }}
        >
          {/* 左栏：TinyASR 实时口播 */}
          <section
            style={{
              display: "flex",
              flexDirection: "column",
              minHeight: 0,
              borderRadius: 12,
              border: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
              background: "var(--dm-surface-solid, transparent)",
              overflow: "hidden",
            }}
          >
            {/* 口播头部工具栏 */}
            <div
              style={{
                padding: "10px 12px",
                borderBottom: "1px solid var(--dm-border, rgba(148,163,184,0.16))",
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
                  gap: 8,
                  flexWrap: "wrap",
                }}
              >
                <Space size={6}>
                  <Badge
                    status={
                      liveCaption?.active
                        ? "processing"
                        : segs.length > 0
                          ? "success"
                          : "default"
                    }
                  />
                  <span style={{ fontWeight: 700, fontSize: 13.5 }}>实时口播</span>
                  {liveCaption?.durationSec ? (
                    <span className="tabular-nums" style={{ fontSize: 11.5, opacity: 0.6 }}>
                      {fmtCaptionTs(liveCaption.durationSec)}
                    </span>
                  ) : null}
                  {totalChars > 0 ? (
                    <span className="tabular-nums" style={{ fontSize: 11.5, opacity: 0.6 }}>
                      · {totalChars} 字
                    </span>
                  ) : null}
                </Space>
                <Space size={4}>
                  <Tooltip title="复制全部口播文字">
                    <Button
                      size="small"
                      type="text"
                      icon={<CopyOutlined />}
                      disabled={!(segs.length || liveCaption?.partialText)}
                      onClick={handleCopyAllCaptions}
                    >
                      复制
                    </Button>
                  </Tooltip>
                  <Tooltip title="导出带时间轴的 SRT 字幕">
                    <Button
                      size="small"
                      type="text"
                      icon={<DownloadOutlined />}
                      disabled={!segs.length}
                      onClick={handleExportSrt}
                    >
                      SRT
                    </Button>
                  </Tooltip>
                  <Tooltip title="前往转文本中心查看完整归档">
                    <Button
                      size="small"
                      type="text"
                      icon={<FileTextOutlined />}
                      onClick={() => {
                        onClose();
                        onOpenTranscribeCenter();
                      }}
                    >
                      归档
                    </Button>
                  </Tooltip>
                </Space>
              </div>
              <Input
                size="small"
                allowClear
                prefix={<SearchOutlined style={{ opacity: 0.45 }} />}
                placeholder="搜索口播关键词..."
                value={captionKeyword}
                onChange={(e) => setCaptionKeyword(e.target.value)}
              />
            </div>

            {liveCaption?.error ? (
              <div style={{ padding: "8px 12px 0" }}>
                <Alert type="warning" showIcon title={liveCaption.error} />
              </div>
            ) : null}

            {/* 口播内容流 */}
            <div style={{ position: "relative", flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
              <div
                ref={captionScrollRef}
                onScroll={handleCaptionScroll}
                style={{
                  flex: 1,
                  overflowY: "auto",
                  padding: "10px 12px",
                  display: "flex",
                  flexDirection: "column",
                  gap: 2,
                }}
              >
                {segs.length === 0 && !liveCaption?.partialText ? (
                  <div style={{ margin: "auto 0" }}>
                    {liveCaption?.active ? (
                      <Empty
                        image={Empty.PRESENTED_IMAGE_SIMPLE}
                        description="正在聆听直播间声音，主播开口后秒级出字..."
                      />
                    ) : !tinyEnabledAndReady ? (
                      <Empty
                        image={Empty.PRESENTED_IMAGE_SIMPLE}
                        description="在左侧「语音模型」选择 TinyASR 并下载约 35 MB 中文模型，即可开启秒级实时口播"
                      >
                        <Button
                          type="primary"
                          size="small"
                          onClick={() => {
                            onClose();
                            onOpenEngineSettings();
                          }}
                        >
                          前往配置语音模型
                        </Button>
                      </Empty>
                    ) : !roomRealtimeOn ? (
                      <Empty
                        image={Empty.PRESENTED_IMAGE_SIMPLE}
                        description="TinyASR 已就绪，点击下方按钮立即开启本房间实时口播"
                      >
                        <Button
                          type="primary"
                          size="small"
                          icon={<ThunderboltOutlined />}
                          loading={togglingRealtime}
                          onClick={() => void handleToggleRealtime()}
                        >
                          开启实时字幕
                        </Button>
                      </Empty>
                    ) : (
                      <Empty
                        image={Empty.PRESENTED_IMAGE_SIMPLE}
                        description={
                          roomIsLive
                            ? "已开启「边播边转」，正在接入直播音频流..."
                            : "已开启「边播边转」，开播后自动出字"
                        }
                      />
                    )}
                  </div>
                ) : filteredSegs.length === 0 && !liveCaption?.partialText ? (
                  <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="没有匹配的口播内容" />
                ) : (
                  <>
                    {filteredSegs.map((seg, idx) => (
                      <div
                        key={`${idx}-${seg.start}`}
                        style={{
                          display: "flex",
                          alignItems: "flex-start",
                          gap: 10,
                          padding: "5px 6px",
                          borderRadius: 6,
                          fontSize: 13.5,
                          lineHeight: 1.65,
                        }}
                      >
                        <span
                          className="tabular-nums"
                          style={{
                            fontSize: 11.5,
                            opacity: 0.45,
                            fontFamily: "monospace",
                            flexShrink: 0,
                            marginTop: 3,
                          }}
                        >
                          {fmtCaptionTs(seg.start)}
                        </span>
                        <span style={{ flex: 1, wordBreak: "break-word" }}>
                          {captionKeyword.trim()
                            ? highlightMatch(seg.text, captionKeyword)
                            : seg.text}
                        </span>
                        <Tooltip title="复制本句">
                          <Button
                            size="small"
                            type="text"
                            icon={<CopyOutlined style={{ fontSize: 11 }} />}
                            style={{ opacity: 0.4, flexShrink: 0 }}
                            onClick={() => copyText(seg.text, "已复制该句")}
                          />
                        </Tooltip>
                      </div>
                    ))}
                    {liveCaption?.partialText && !captionKeyword.trim() ? (
                      <div
                        style={{
                          display: "flex",
                          alignItems: "flex-start",
                          gap: 10,
                          padding: "6px 8px",
                          borderRadius: 6,
                          background: "rgba(124, 58, 237, 0.06)",
                          fontSize: 13.5,
                          lineHeight: 1.65,
                          color: "var(--dm-text-secondary)",
                        }}
                      >
                        <span
                          style={{
                            fontSize: 11,
                            color: "#7c3aed",
                            fontFamily: "monospace",
                            fontWeight: 700,
                            flexShrink: 0,
                            marginTop: 3,
                          }}
                        >
                          LIVE
                        </span>
                        <span style={{ flex: 1, wordBreak: "break-word" }}>
                          {liveCaption.partialText}
                        </span>
                      </div>
                    ) : null}
                  </>
                )}
              </div>

              {!pinnedToBottom && (segs.length > 0 || liveCaption?.partialText) ? (
                <Button
                  size="small"
                  type="primary"
                  shape="round"
                  icon={<ArrowDownOutlined />}
                  onClick={scrollToBottom}
                  style={{
                    position: "absolute",
                    bottom: 12,
                    left: "50%",
                    transform: "translateX(-50%)",
                    boxShadow: "0 4px 12px rgba(0,0,0,0.16)",
                  }}
                >
                  回到最新字幕
                </Button>
              ) : null}
            </div>
          </section>

          {/* 右栏：互动动态（弹幕 / 礼物 / 提醒） */}
          {supportsDanmaku ? (
            <section
              style={{
                display: "flex",
                flexDirection: "column",
                minHeight: 0,
                borderRadius: 12,
                border: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
                background: "var(--dm-surface-solid, transparent)",
                overflow: "hidden",
              }}
            >
              <div
                style={{
                  padding: "10px 12px",
                  borderBottom: "1px solid var(--dm-border, rgba(148,163,184,0.16))",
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
                    gap: 6,
                    flexWrap: "wrap",
                  }}
                >
                  <Segmented
                    size="small"
                    value={eventTab}
                    onChange={(val) => onEventTabChange(String(val))}
                    options={[
                      { value: "all", label: "全部" },
                      { value: "chat", label: "弹幕" },
                      { value: "gift", label: "礼物" },
                      { value: "alert", label: "提醒" },
                    ]}
                  />
                  <Space size={2}>
                    <Tooltip title="导出弹幕与礼物 CSV">
                      <Button
                        size="small"
                        type="text"
                        icon={<DownloadOutlined />}
                        onClick={() => onExportCsv(room.id)}
                      />
                    </Tooltip>
                    <Popconfirm
                      title="清空该直播间的历史互动记录？"
                      onConfirm={() =>
                        void liveClearEvents(room.id).then(() => {
                          onClearedEvents();
                          message.success("已清空");
                        })
                      }
                    >
                      <Tooltip title="清空历史记录">
                        <Button size="small" type="text" danger icon={<DeleteOutlined />} />
                      </Tooltip>
                    </Popconfirm>
                  </Space>
                </div>
                <Input
                  size="small"
                  allowClear
                  prefix={<SearchOutlined style={{ opacity: 0.45 }} />}
                  placeholder="搜索弹幕内容或观众昵称..."
                  value={eventKeyword}
                  onChange={(e) => setEventKeyword(e.target.value)}
                />
              </div>

              <div
                style={{
                  flex: 1,
                  overflowY: "auto",
                  padding: "8px 10px",
                  display: "flex",
                  flexDirection: "column",
                  gap: 5,
                }}
              >
                {loadingEvents ? (
                  <div style={{ padding: 24, textAlign: "center", opacity: 0.6, fontSize: 12.5 }}>
                    加载中...
                  </div>
                ) : filteredEvents.length === 0 ? (
                  <div style={{ margin: "auto 0" }}>
                    <Empty
                      image={Empty.PRESENTED_IMAGE_SIMPLE}
                      description={eventKeyword.trim() ? "没有匹配的互动记录" : "暂无弹幕或礼物记录"}
                    />
                  </div>
                ) : (
                  <>
                    {filteredEvents.slice(0, visibleEventCount).map((ev) => (
                      <div
                        key={`${ev.id}-${ev.createdAt}`}
                        style={{
                          padding: "6px 8px",
                          borderRadius: 7,
                          fontSize: 12.5,
                          lineHeight: 1.5,
                          border: ev.isAlert
                            ? "1px solid rgba(220,38,38,0.4)"
                            : "1px solid transparent",
                          background: ev.isAlert
                            ? "rgba(220,38,38,0.08)"
                            : ev.eventType === "gift"
                              ? "rgba(217,119,6,0.08)"
                              : "rgba(148,163,184,0.05)",
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "baseline", gap: 6, flexWrap: "wrap" }}>
                          <span
                            className="tabular-nums"
                            style={{ fontSize: 11, opacity: 0.45, fontFamily: "monospace" }}
                          >
                            {formatTime(ev.createdAt)}
                          </span>
                          {ev.eventType === "gift" ? (
                            <span
                              style={{
                                fontSize: 11,
                                lineHeight: "16px",
                                padding: "0 5px",
                                borderRadius: 4,
                                background: "rgba(217,119,6,0.16)",
                                color: "#b45309",
                                fontWeight: 500,
                              }}
                            >
                              礼物
                            </span>
                          ) : null}
                          {ev.isAlert ? (
                            <span
                              style={{
                                display: "inline-flex",
                                alignItems: "center",
                                gap: 3,
                                fontSize: 11,
                                lineHeight: "16px",
                                padding: "0 5px",
                                borderRadius: 4,
                                background: "rgba(220,38,38,0.14)",
                                color: "#dc2626",
                                fontWeight: 500,
                              }}
                            >
                              <AlertOutlined />
                              提醒
                            </span>
                          ) : null}
                          <span style={{ fontWeight: 600 }}>
                            {eventKeyword.trim()
                              ? highlightMatch(ev.userName || ev.userId || "匿名观众", eventKeyword)
                              : ev.userName || ev.userId || "匿名观众"}
                          </span>
                          <span style={{ wordBreak: "break-word" }}>
                            {eventKeyword.trim()
                              ? highlightMatch(ev.content, eventKeyword)
                              : ev.content}
                          </span>
                        </div>
                      </div>
                    ))}
                    {filteredEvents.length > visibleEventCount ? (
                      <Button
                        size="small"
                        type="link"
                        onClick={() => setVisibleEventCount((c) => c + 100)}
                      >
                        加载更多（剩余 {filteredEvents.length - visibleEventCount} 条）
                      </Button>
                    ) : null}
                  </>
                )}
              </div>
            </section>
          ) : null}
        </div>
      ) : null}
    </Drawer>
  );
}

export default memo(RoomDetailDrawer);
