import {
  AlertOutlined,
  AppstoreOutlined,
  AudioOutlined,
  ControlOutlined,
  CopyOutlined,
  DeleteOutlined,
  DownloadOutlined,
  EyeOutlined,
  FileTextOutlined,
  GiftOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  PlusOutlined,
  SearchOutlined,
  SettingOutlined,
  StopOutlined,
  TeamOutlined,
  ThunderboltOutlined,
  UnorderedListOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import {
  Alert,
  App as AntApp,
  Badge,
  Button,
  Checkbox,
  Collapse,
  Drawer,
  Empty,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Segmented,
  Select,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
} from "antd";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  douyinListAccounts,
  isDesktop,
  liveAddRooms,
  liveClearEvents,
  liveExportEventsCsv,
  liveFocusRoom,
  liveGetDashboard,
  liveGetRecordPrefs,
  liveListEvents,
  liveListRecordings,
  liveRemoveRoom,
  liveStartAll,
  liveStartRoom,
  liveStopAll,
  liveStopRoom,
  liveToggleRecording,
  liveUpdateRoomRules,
  onLiveAsrCaption,
  onLiveEvent,
  onLiveSnapshot,
  revealPath,
  tinyasrGetLiveCaptions,
  tinyasrGetStatus,
  transcribeExportText,
  whisperGetStatus,
  type DouyinAccount,
  type LiveAsrCaptionEvent,
  type LiveAsrSegment,
  type LiveDashboardSnapshot,
  type LiveEventRow,
  type LiveRecordPrefs,
  type LiveRecordingRow,
  type LiveRoomSnapshot,
  type Page,
  type TinyAsrStatus,
  type WhisperStatus,
} from "../api";
import { errorText, formatBytes } from "../format";
import { transcribeQueue } from "../lib/transcribeQueue";
import {
  ADD_PRESETS,
  formatLiveDuration,
  formatTime,
  PLATFORM_META,
  QUALITY_META,
  STATUS_META,
  type AddPresetKey,
} from "./live/constants";
import RecordPrefsDrawer from "./live/RecordPrefsDrawer";
import RecordingsLibrary from "./live/RecordingsLibrary";
import RoomCard from "./live/RoomCard";

export default function LiveMonitor({
  active,
  onNavigate,
  onOpenEngineSettings,
}: {
  active: boolean;
  onNavigate: (next: Page) => void;
  onOpenEngineSettings?: () => void;
}) {
  const { message } = AntApp.useApp();

  const [mainTab, setMainTab] = useState<"rooms" | "recordings">("rooms");
  const [viewMode, setViewMode] = useState<"cards" | "table">("cards");
  const [prefsOpen, setPrefsOpen] = useState(false);
  const [recordPrefs, setRecordPrefs] = useState<LiveRecordPrefs | null>(null);

  const [dashboard, setDashboard] = useState<LiveDashboardSnapshot>({
    rooms: [],
    totalRooms: 0,
    liveRooms: 0,
    recordingRooms: 0,
    pollingRooms: 0,
    totalChats: 0,
    totalDiamonds: 0,
    totalAlerts: 0,
    diskFreeBytes: 0,
  });
  const [accounts, setAccounts] = useState<DouyinAccount[]>([]);
  const [recordings, setRecordings] = useState<LiveRecordingRow[]>([]);
  const [loadingRecordings, setLoadingRecordings] = useState(false);

  const [platformFilter, setPlatformFilter] = useState<string>("all");
  const [statusFilter, setStatusFilter] = useState<string>("all");
  const [tagFilter, setTagFilter] = useState<string>("all");
  const [keyword, setKeyword] = useState<string>("");

  // 添加直播间弹窗（场景化模板 + 折叠高级设置）
  const [addOpen, setAddOpen] = useState(false);
  const [addText, setAddText] = useState("");
  const [addPreset, setAddPreset] = useState<AddPresetKey>("record_video");
  const [addAccountId, setAddAccountId] = useState<string>("");
  const [addRecordMode, setAddRecordMode] = useState<"none" | "video" | "audio">("video");
  const [addTranscribeMode, setAddTranscribeMode] = useState<"none" | "after_live" | "realtime">("none");
  const [addQuality, setAddQuality] = useState<"origin" | "hd" | "sd" | "ld">("origin");
  const [addSegmentMinutes, setAddSegmentMinutes] = useState<number>(30);
  const [addTag, setAddTag] = useState("");
  const [addKeywords, setAddKeywords] = useState("");
  const [addMinDiamond, setAddMinDiamond] = useState<number>(0);
  const [addAutoStart, setAddAutoStart] = useState(true);
  const [adding, setAdding] = useState(false);

  // 编辑设置弹窗
  const [editingRoom, setEditingRoom] = useState<LiveRoomSnapshot | null>(null);
  const [editAccountId, setEditAccountId] = useState<string>("");
  const [editRecordMode, setEditRecordMode] = useState<"none" | "video" | "audio">("none");
  const [editTranscribeMode, setEditTranscribeMode] = useState<"none" | "after_live" | "realtime">("none");
  const [editQuality, setEditQuality] = useState<"origin" | "hd" | "sd" | "ld">("origin");
  const [editSegmentMinutes, setEditSegmentMinutes] = useState<number>(30);
  const [editTag, setEditTag] = useState("");
  const [editKeywords, setEditKeywords] = useState("");
  const [editMinDiamond, setEditMinDiamond] = useState<number>(0);
  const [savingRules, setSavingRules] = useState(false);

  // 单间动态抽屉 & 实时字幕状态
  const [focusedRoomId, setFocusedRoomId] = useState<string | null>(null);
  const [eventTab, setEventTab] = useState<string>("all");
  const [events, setEvents] = useState<LiveEventRow[]>([]);
  const [loadingEvents, setLoadingEvents] = useState(false);
  const [liveCaptions, setLiveCaptions] = useState<Record<string, LiveAsrCaptionEvent>>({});
  const [asrProvider, setAsrProvider] = useState<string>("cloud");
  const [tinyasrReady, setTinyasrReady] = useState<boolean>(false);
  const [enablingRealtime, setEnablingRealtime] = useState<boolean>(false);
  const captionEndRef = useRef<HTMLDivElement | null>(null);
  const focusedRoomIdRef = useRef<string | null>(null);
  const eventTabRef = useRef<string>("all");
  const eventSeqRef = useRef<number>(1);

  focusedRoomIdRef.current = focusedRoomId;
  eventTabRef.current = eventTab;

  const loadRecordings = useCallback(async () => {
    if (!isDesktop) return;
    setLoadingRecordings(true);
    try {
      setRecordings(await liveListRecordings({ limit: 400 }));
    } catch {
      // ignore
    } finally {
      setLoadingRecordings(false);
    }
  }, []);

  const loadDashboard = useCallback(async () => {
    if (!isDesktop) return;
    try {
      const [snap, accs, prefs] = await Promise.all([
        liveGetDashboard(),
        douyinListAccounts().catch(() => [] as DouyinAccount[]),
        liveGetRecordPrefs().catch(() => null),
      ]);
      setDashboard(snap);
      setAccounts(accs);
      if (prefs) setRecordPrefs(prefs);
    } catch (e) {
      message.error(errorText(e));
    }
  }, [message]);

  useEffect(() => {
    if (!isDesktop) return;
    void loadDashboard();
    void loadRecordings();
    let unlistenSnap: (() => void) | undefined;
    let unlistenEv: (() => void) | undefined;
    let unlistenCaption: (() => void) | undefined;
    let cancelled = false;

    void tinyasrGetLiveCaptions()
      .then((list) => {
        if (cancelled) return;
        const map: Record<string, LiveAsrCaptionEvent> = {};
        for (const item of list) map[item.roomKey] = item;
        setLiveCaptions(map);
      })
      .catch(() => {});

    void onLiveAsrCaption((cap) => {
      if (cancelled) return;
      setLiveCaptions((prev) => ({ ...prev, [cap.roomKey]: cap }));
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenCaption = fn;
    });

    void onLiveSnapshot((snap) => {
      if (!cancelled) setDashboard(snap);
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenSnap = fn;
    });

    void onLiveEvent((ev) => {
      if (cancelled) return;
      if (ev.isAlert) {
        message.info({
          key: `live-alert-${ev.roomKey}`,
          content: `[提醒] ${ev.anchorName || ev.roomKey}：${ev.userName} ${ev.content}`,
          duration: 3,
        });
      }
      const currentRoom = focusedRoomIdRef.current;
      const currentTab = eventTabRef.current;
      if (!currentRoom || ev.roomKey !== currentRoom) return;
      if (currentTab === "chat" && ev.eventType !== "chat") return;
      if (currentTab === "gift" && ev.eventType !== "gift") return;
      if (currentTab === "alert" && !ev.isAlert) return;

      const seq = eventSeqRef.current++;
      const nextRow: LiveEventRow = {
        id: -seq,
        roomKey: ev.roomKey,
        eventType: ev.eventType,
        userId: ev.userId,
        userName: ev.userName,
        content: ev.content,
        giftId: ev.giftId,
        giftName: ev.giftName,
        giftCount: ev.giftCount,
        diamondCount: ev.diamondCount,
        isAlert: ev.isAlert,
        createdAt: ev.createdAt,
      };
      setEvents((prev) => [nextRow, ...prev].slice(0, 300));
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenEv = fn;
    });

    return () => {
      cancelled = true;
      unlistenSnap?.();
      unlistenEv?.();
      unlistenCaption?.();
    };
  }, [loadDashboard, loadRecordings, message]);

  const loadRoomEvents = useCallback(
    async (roomKey: string, tab: string) => {
      if (!isDesktop) return;
      setLoadingEvents(true);
      try {
        const list = await liveListEvents({
          roomKey,
          eventType: tab === "chat" || tab === "gift" ? tab : undefined,
          alertsOnly: tab === "alert",
          limit: 300,
        });
        setEvents(list);
      } catch (e) {
        message.error(errorText(e));
      } finally {
        setLoadingEvents(false);
      }
    },
    [message],
  );

  useEffect(() => {
    if (!isDesktop) return;
    void liveFocusRoom(focusedRoomId);
    if (focusedRoomId) {
      if (eventTab !== "caption") {
        void loadRoomEvents(focusedRoomId, eventTab);
      }
    } else {
      setEvents([]);
    }
  }, [focusedRoomId, eventTab, loadRoomEvents]);

  const focusedCaption = focusedRoomId ? liveCaptions[focusedRoomId] : undefined;
  const captionScrollRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    if (eventTab !== "caption" || !focusedCaption) return;
    const el = captionScrollRef.current;
    if (!el) return;
    const nearBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 120;
    if (nearBottom) {
      el.scrollTop = el.scrollHeight;
    }
  }, [eventTab, focusedCaption]);

  const loadAsrReady = useCallback(async () => {
    if (!isDesktop) return;
    try {
      const [w, t]: [WhisperStatus | null, TinyAsrStatus | null] = await Promise.all([
        whisperGetStatus().catch(() => null),
        tinyasrGetStatus().catch(() => null),
      ]);
      if (w) setAsrProvider(w.config.provider);
      setTinyasrReady(Boolean(t?.ready));
    } catch {
      // ignore
    }
  }, []);

  useEffect(() => {
    if (active) {
      void loadDashboard();
      void loadAsrReady();
      if (mainTab === "recordings") void loadRecordings();
    } else {
      setFocusedRoomId(null);
    }
  }, [active, mainTab, loadDashboard, loadRecordings, loadAsrReady]);

  useEffect(() => {
    if (focusedRoomId) {
      void loadAsrReady();
    }
  }, [focusedRoomId, loadAsrReady]);

  const allTags = useMemo(() => {
    const set = new Set<string>();
    for (const r of dashboard.rooms) {
      if (r.tag) set.add(r.tag);
    }
    return Array.from(set);
  }, [dashboard.rooms]);

  const filteredRooms = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return dashboard.rooms.filter((r) => {
      const plat = r.platform || "douyin";
      if (platformFilter !== "all" && plat !== platformFilter) return false;
      if (statusFilter === "recording" && !r.recording) return false;
      if (statusFilter !== "all" && statusFilter !== "recording" && r.status !== statusFilter) return false;
      if (tagFilter === "__untagged__" && r.tag) return false;
      if (tagFilter !== "all" && tagFilter !== "__untagged__" && r.tag !== tagFilter) return false;
      if (!kw) return true;
      return [r.anchorName, r.title, r.webRid, r.tag, r.keywords, r.accountName, PLATFORM_META[plat]?.label || plat]
        .join(" ")
        .toLowerCase()
        .includes(kw);
    });
  }, [dashboard.rooms, platformFilter, statusFilter, tagFilter, keyword]);

  const focusedRoom = useMemo(
    () => dashboard.rooms.find((r) => r.id === focusedRoomId) || null,
    [dashboard.rooms, focusedRoomId],
  );

  const applyPreset = (key: AddPresetKey) => {
    setAddPreset(key);
    const p = ADD_PRESETS.find((x) => x.key === key);
    if (!p) return;
    setAddRecordMode(p.recordMode);
    setAddTranscribeMode(p.transcribeMode);
    setAddQuality((recordPrefs?.defaultQuality as "origin" | "hd" | "sd" | "ld") || p.quality);
    setAddSegmentMinutes(recordPrefs?.defaultSegmentMinutes ?? p.segmentMinutes);
  };

  const openAddModal = () => {
    setAddAccountId(accounts[0]?.id || "");
    applyPreset("record_video");
    setAddOpen(true);
  };

  const handleBatchAdd = async () => {
    const lines = addText
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (lines.length === 0) {
      message.warning("请输入至少一个抖音直播间链接或房间号");
      return;
    }
    setAdding(true);
    try {
      const added = await liveAddRooms({
        inputs: lines,
        tag: addTag,
        keywords: addKeywords,
        minGiftDiamond: addMinDiamond || 0,
        accountId: addAccountId,
        recordMode: addRecordMode,
        transcribeMode: addTranscribeMode,
        recordQuality: addQuality,
        segmentMinutes: addSegmentMinutes,
        autoStart: addAutoStart,
      });
      message.success(`已添加 ${added.length} 个直播间`);
      setAddOpen(false);
      setAddText("");
      await loadDashboard();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setAdding(false);
    }
  };

  const openEditRules = (room: LiveRoomSnapshot) => {
    setEditingRoom(room);
    setEditAccountId(room.accountId || "");
    setEditRecordMode(
      room.recordMode === "video" || room.recordMode === "audio" ? room.recordMode : "none",
    );
    setEditTranscribeMode(
      room.transcribeMode === "after_live" || room.transcribeMode === "realtime"
        ? room.transcribeMode
        : "none",
    );
    setEditQuality(
      (["origin", "hd", "sd", "ld"].includes(room.recordQuality)
        ? room.recordQuality
        : "origin") as "origin" | "hd" | "sd" | "ld",
    );
    setEditSegmentMinutes(room.segmentMinutes ?? 30);
    setEditTag(room.tag);
    setEditKeywords(room.keywords);
    setEditMinDiamond(room.minGiftDiamond);
  };

  const handleSaveRules = async () => {
    if (!editingRoom) return;
    setSavingRules(true);
    try {
      await liveUpdateRoomRules({
        id: editingRoom.id,
        tag: editTag,
        keywords: editKeywords,
        minGiftDiamond: editMinDiamond || 0,
        accountId: editAccountId,
        recordMode: editRecordMode,
        transcribeMode: editTranscribeMode,
        recordQuality: editQuality,
        segmentMinutes: editSegmentMinutes,
      });
      message.success("监控与录制设置已保存");
      setEditingRoom(null);
      await loadDashboard();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setSavingRules(false);
    }
  };

  const handleToggleRec = async (room: LiveRoomSnapshot) => {
    try {
      if (room.recording) {
        await liveToggleRecording(room.id, false);
        message.success(`正在停止录制「${room.anchorName || room.webRid}」，文件将自动封装归档`);
        setTimeout(() => void loadRecordings(), 2200);
      } else {
        const mode = room.recordMode === "audio" ? "audio" : "video";
        await liveToggleRecording(room.id, true, mode);
        message.success(`已开启录制「${room.anchorName || room.webRid}」`);
      }
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleTranscribeRecording = async (room: LiveRoomSnapshot) => {
    if (!room.recordPath) return;
    try {
      await transcribeQueue.enqueue([
        {
          sourceType: "live",
          sourceRef: room.id,
          title: `${room.anchorName || `直播间 ${room.webRid}`} · 直播录制`,
          filePath: room.recordPath,
        },
      ]);
      message.success("已加入转文本队列，可前往「转文本」查看进度");
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleExport = async (roomKey?: string) => {
    try {
      const saved = await liveExportEventsCsv({
        roomKey,
        eventType: roomKey && (eventTab === "chat" || eventTab === "gift") ? eventTab : undefined,
        alertsOnly: roomKey ? eventTab === "alert" : false,
      });
      if (saved) message.success(`已导出至 ${saved}`);
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const accountOptions = useMemo(
    () => [
      { value: "", label: accounts.length > 0 ? "自动分配可用账号" : "暂未绑定账号（仅基础弹幕）" },
      ...accounts.map((a) => ({
        value: a.id,
        label: a.nickname,
      })),
    ],
    [accounts],
  );

  const lowDisk =
    dashboard.diskFreeBytes > 0 &&
    dashboard.diskFreeBytes < (recordPrefs?.minFreeGb ?? 2) * 1024 * 1024 * 1024;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* 头部标题与核心操作 */}
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">直播监控与录制</h1>
          <p className="dm-page-subtitle">
            支持抖音、B站开播自动值守录制、实时弹幕/礼物监控、分段封装与 TinyASR 边播边转实时字幕
          </p>
        </div>
        <Space wrap>
          <Button icon={<ControlOutlined />} onClick={() => setPrefsOpen(true)}>
            录制设置
          </Button>
          <Button icon={<TeamOutlined />} onClick={() => onNavigate("douyin-accounts")}>
            账号管理{accounts.length > 0 ? ` (${accounts.length})` : ""}
          </Button>
          {mainTab === "rooms" ? (
            <>
              <Button
                icon={<PlayCircleOutlined />}
                disabled={dashboard.totalRooms === 0}
                onClick={() => void liveStartAll().then(() => message.success("已启动全部监控"))}
              >
                全部启动
              </Button>
              <Button
                icon={<PauseCircleOutlined />}
                disabled={dashboard.totalRooms === 0}
                onClick={() => void liveStopAll().then(() => message.success("已停止全部监控"))}
              >
                全部停止
              </Button>
              <Button
                icon={<DownloadOutlined />}
                disabled={dashboard.totalRooms === 0}
                onClick={() => void handleExport()}
              >
                导出记录
              </Button>
            </>
          ) : null}
          <Button type="primary" icon={<PlusOutlined />} onClick={openAddModal}>
            添加直播间
          </Button>
        </Space>
      </div>

      {/* 磁盘空间预警或未添加抖音账号提示 */}
      {lowDisk ? (
        <Alert
          type="warning"
          showIcon
          title={`录制保存磁盘剩余空间仅 ${formatBytes(dashboard.diskFreeBytes)}，已低于保护阈值，请及时清理或更换录制目录`}
          action={
            <Button size="small" onClick={() => setPrefsOpen(true)}>
              更换目录
            </Button>
          }
        />
      ) : null}

      {accounts.length === 0 ? (
        <Alert
          type="info"
          showIcon
          title="建议先添加至少一个抖音账号，以完整获取直播间礼物与互动数据"
          action={
            <Button size="small" type="primary" onClick={() => onNavigate("douyin-accounts")}>
              去添加账号
            </Button>
          }
        />
      ) : null}

      {/* 统计概览 */}
      <div className="dm-kpi-grid" style={{ gridTemplateColumns: "repeat(auto-fit, minmax(135px, 1fr))" }}>
        {[
          { label: "监控房间", value: dashboard.totalRooms.toLocaleString() },
          { label: "直播中", value: dashboard.liveRooms.toLocaleString(), color: "var(--dm-success)" },
          { label: "正在录制", value: dashboard.recordingRooms.toLocaleString(), color: "var(--dm-danger)" },
          { label: "累计弹幕", value: dashboard.totalChats.toLocaleString() },
          { label: "累计抖币", value: dashboard.totalDiamonds.toLocaleString(), color: "var(--dm-warning)" },
          {
            label: "磁盘剩余",
            value: dashboard.diskFreeBytes > 0 ? formatBytes(dashboard.diskFreeBytes) : "—",
            color: lowDisk ? "var(--dm-danger)" : undefined,
          },
        ].map((card) => (
          <div key={card.label} className="dm-kpi-card">
            <span className="dm-kpi-label">{card.label}</span>
            <span className="dm-kpi-value tabular-nums" style={{ fontSize: 22, color: card.color }}>
              {card.value}
            </span>
          </div>
        ))}
      </div>

      {/* 主视图切换：直播间列表 vs 录制素材库 */}
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
        <Segmented
          value={mainTab}
          onChange={(v) => {
            const next = v as "rooms" | "recordings";
            setMainTab(next);
            if (next === "recordings") void loadRecordings();
          }}
          options={[
            { value: "rooms", label: `直播间列表 (${dashboard.totalRooms})` },
            { value: "recordings", label: `录制素材库 (${recordings.length})` },
          ]}
        />

        {mainTab === "rooms" ? (
          <Segmented
            value={viewMode}
            onChange={(v) => setViewMode(v as "cards" | "table")}
            options={[
              { value: "cards", label: "卡片", icon: <AppstoreOutlined /> },
              { value: "table", label: "列表", icon: <UnorderedListOutlined /> },
            ]}
          />
        ) : null}
      </div>

      {mainTab === "recordings" ? (
        <RecordingsLibrary
          recordings={recordings}
          loading={loadingRecordings}
          onReload={() => void loadRecordings()}
          onNavigate={onNavigate}
        />
      ) : (
        <>
          {/* 筛选栏 */}
          <div style={{ display: "flex", flexWrap: "wrap", gap: 10, alignItems: "center" }}>
            <Select
              value={platformFilter}
              onChange={setPlatformFilter}
              style={{ width: 125 }}
              options={[
                { value: "all", label: "全部平台" },
                { value: "douyin", label: "抖音" },
                { value: "bilibili", label: "B站" },
                // { value: "kuaishou", label: "快手" },
                // { value: "huya", label: "虎牙" },
                // { value: "xiaohongshu", label: "小红书" },
                // { value: "tiktok", label: "TikTok" },
              ]}
            />
            <Select
              value={statusFilter}
              onChange={setStatusFilter}
              style={{ width: 130 }}
              options={[
                { value: "all", label: "全部状态" },
                { value: "live", label: "直播中" },
                { value: "recording", label: "正在录制" },
                { value: "polling", label: "等待开播" },
                { value: "offline", label: "未开播" },
                { value: "idle", label: "已停止" },
              ]}
            />
            <Select
              value={tagFilter}
              onChange={setTagFilter}
              style={{ width: 145 }}
              options={[
                { value: "all", label: "全部分组" },
                { value: "__untagged__", label: "未分组" },
                ...allTags.map((t) => ({ value: t, label: t })),
              ]}
            />
            <Input
              prefix={<SearchOutlined />}
              placeholder="搜索主播昵称、房间号、标题或关键词..."
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              allowClear
              style={{ flex: 1, minWidth: 220 }}
            />
          </div>

          {filteredRooms.length === 0 ? (
            <div className="dm-card" style={{ padding: "40px 20px" }}>
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description="还没有监控的直播间，点击右上角「添加直播间」开始"
              />
            </div>
          ) : viewMode === "cards" ? (
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fill, minmax(330px, 1fr))",
                gap: 14,
              }}
            >
              {filteredRooms.map((r) => (
                <RoomCard
                  key={r.id}
                  room={r}
                  liveCaption={liveCaptions[r.id]}
                  onStart={(id) => void liveStartRoom(id)}
                  onStop={(id) => void liveStopRoom(id)}
                  onToggleRec={(room) => void handleToggleRec(room)}
                  onFocus={(id) => {
                    setEventTab("all");
                    setFocusedRoomId(id);
                  }}
                  onOpenCaption={(id) => {
                    setEventTab("caption");
                    setFocusedRoomId(id);
                  }}
                  onRevealRecord={(path) => void revealPath(path)}
                  onTranscribeRecord={(room) => void handleTranscribeRecording(room)}
                  onEdit={openEditRules}
                  onRemove={(id) =>
                    void liveRemoveRoom(id).then(() => {
                      if (focusedRoomId === id) setFocusedRoomId(null);
                      void loadDashboard();
                    })
                  }
                />
              ))}
            </div>
          ) : (
            <Table<LiveRoomSnapshot>
              rowKey="id"
              size="middle"
              dataSource={filteredRooms}
              pagination={{ pageSize: 20, showSizeChanger: true, showTotal: (t) => `共 ${t} 个直播间` }}
              columns={[
                {
                  title: "主播 / 直播间",
                  key: "anchor",
                  width: 300,
                  render: (_, r) => {
                    const plat = r.platform || "douyin";
                    const platMeta = PLATFORM_META[plat] || { label: plat, color: "default" };
                    return (
                    <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                        <Tag color={platMeta.color} style={{ margin: 0, fontWeight: 600 }}>
                          {platMeta.label}
                        </Tag>
                        <span style={{ fontWeight: 600 }}>
                          {r.anchorName || (r.webRid ? `直播间 ${r.webRid}` : r.sourceUrl)}
                        </span>
                        {r.tag ? <Tag color="geekblue" style={{ margin: 0 }}>{r.tag}</Tag> : null}
                        {r.recording ? (
                          <Tag color="red" style={{ margin: 0 }} className="tabular-nums">
                            录制中 {formatLiveDuration(r.recordDurationSec)} · {formatBytes(r.recordBytes)}
                          </Tag>
                        ) : r.recordMode !== "none" ? (
                          <Tag style={{ margin: 0 }}>
                            {r.recordMode === "audio"
                              ? "开播录音频"
                              : `开播录${QUALITY_META[r.recordQuality] || "原画"}`}
                          </Tag>
                        ) : null}
                        {r.transcribeMode === "realtime" ? (
                          <Tag color="purple" style={{ margin: 0 }}>边播边转</Tag>
                        ) : r.transcribeMode === "after_live" ? (
                          <Tag color="cyan" style={{ margin: 0 }}>下播转文本</Tag>
                        ) : null}
                      </div>
                      {r.status === "live" && r.title ? (
                        <div style={{ fontSize: 12, opacity: 0.75 }} title={r.title}>
                          {r.title}
                        </div>
                      ) : null}
                      <div style={{ fontSize: 11, opacity: 0.55 }}>
                        房间号: {r.webRid || "识别中"}
                        {r.accountName ? ` · 账号: ${r.accountName}` : ""}
                      </div>
                    </div>
                    );
                  },
                },
                {
                  title: "状态",
                  key: "status",
                  width: 95,
                  render: (_, r) => {
                    const meta = STATUS_META[r.status] || { label: r.status, color: "default" };
                    return (
                      <Tooltip title={r.error || undefined}>
                        <Tag color={meta.color}>{meta.label}</Tag>
                      </Tooltip>
                    );
                  },
                },
                {
                  title: "在线",
                  dataIndex: "viewerCount",
                  width: 85,
                  render: (v: number) => <span className="tabular-nums">{v.toLocaleString()}</span>,
                },
                {
                  title: "弹幕 / 抖币",
                  key: "stats",
                  width: 135,
                  render: (_, r) => (
                    <div className="tabular-nums" style={{ fontSize: 12 }}>
                      <div>
                        <GiftOutlined style={{ color: "#d97706", marginRight: 4 }} />
                        {r.diamondTotal.toLocaleString()} 抖币
                      </div>
                      <div style={{ opacity: 0.6 }}>{r.chatCount.toLocaleString()} 条弹幕</div>
                    </div>
                  ),
                },
                {
                  title: "提醒",
                  dataIndex: "alertCount",
                  width: 65,
                  render: (v: number) =>
                    v > 0 ? <Badge count={v} overflowCount={999} /> : <span style={{ opacity: 0.4 }}>0</span>,
                },
                {
                  title: "操作",
                  key: "actions",
                  width: 260,
                  render: (_, r) => {
                    const running = r.status !== "idle";
                    const plat = r.platform || "douyin";
                    const supportsDanmaku = plat === "douyin" || plat === "bilibili";
                    const cap = liveCaptions[r.id];
                    return (
                      <Space size={4} wrap>
                        <Button
                          size="small"
                          type={running ? "default" : "primary"}
                          icon={running ? <PauseCircleOutlined /> : <PlayCircleOutlined />}
                          onClick={() => void (running ? liveStopRoom(r.id) : liveStartRoom(r.id))}
                        >
                          {running ? "停止" : "启动"}
                        </Button>
                        {r.status === "live" ? (
                          <Button
                            size="small"
                            danger={r.recording}
                            icon={r.recording ? <StopOutlined /> : <VideoCameraOutlined />}
                            onClick={() => void handleToggleRec(r)}
                          >
                            {r.recording ? "停录" : "开录"}
                          </Button>
                        ) : null}
                        {supportsDanmaku ? (
                          <Button
                            size="small"
                            icon={<EyeOutlined />}
                            onClick={() => {
                              setEventTab("all");
                              setFocusedRoomId(r.id);
                            }}
                          >
                            动态
                          </Button>
                        ) : null}
                        {r.transcribeMode === "realtime" ||
                        (cap && (cap.active || cap.committedSegments.length > 0)) ? (
                          <Button
                            size="small"
                            icon={<ThunderboltOutlined />}
                            onClick={() => {
                              setEventTab("caption");
                              setFocusedRoomId(r.id);
                            }}
                          >
                            字幕
                          </Button>
                        ) : null}
                        <Tooltip title="房间设置">
                          <Button size="small" icon={<SettingOutlined />} onClick={() => openEditRules(r)} />
                        </Tooltip>
                        <Popconfirm
                          title="移除该直播间及其历史记录？"
                          okText="移除"
                          cancelText="取消"
                          onConfirm={() =>
                            void liveRemoveRoom(r.id).then(() => {
                              if (focusedRoomId === r.id) setFocusedRoomId(null);
                              void loadDashboard();
                            })
                          }
                        >
                          <Button size="small" danger icon={<DeleteOutlined />} />
                        </Popconfirm>
                      </Space>
                    );
                  },
                },
              ]}
            />
          )}
        </>
      )}

      {/* 添加直播间弹窗（场景化模板 + 折叠自定义） */}
      <Modal
        title="添加直播间"
        open={addOpen}
        onCancel={() => setAddOpen(false)}
        onOk={() => void handleBatchAdd()}
        okText="添加并开始"
        confirmLoading={adding}
        width={580}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 14, paddingTop: 8 }}>
          <div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 6, marginBottom: 6 }}>
              <span style={{ fontSize: 12, fontWeight: 600 }}>
                直播间链接或房间号（每行一个，自动识别平台）
              </span>
              <Space size={4} wrap>
                {Object.entries(PLATFORM_META).map(([k, m]) => (
                  <Tag key={k} color={m.color} style={{ margin: 0, fontSize: 11 }}>
                    {m.label}
                  </Tag>
                ))}
              </Space>
            </div>
            <Input.TextArea
              rows={4}
              value={addText}
              onChange={(e) => setAddText(e.target.value)}
              placeholder={"https://live.douyin.com/123456789\nhttps://live.bilibili.com/21452505\n或直接输入抖音直播间房间号"}
            />
          </div>

          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6 }}>选择值守场景（一键配置）</div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              {ADD_PRESETS.map((p) => {
                const activePreset = addPreset === p.key;
                return (
                  <button
                    key={p.key}
                    type="button"
                    className={`dm-preset-card${activePreset ? " is-active" : ""}`}
                    onClick={() => applyPreset(p.key)}
                  >
                    <div style={{ fontWeight: 700, fontSize: 13 }}>{p.title}</div>
                    <div style={{ fontSize: 11.5, opacity: 0.68, marginTop: 2 }}>{p.desc}</div>
                  </button>
                );
              })}
            </div>
          </div>

          <Collapse
            size="small"
            items={[
              {
                key: "advanced",
                label: "自定义详细选项（画质、分段、账号、分组与提醒）",
                children: (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div>
                      <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>使用抖音账号（仅抖音直播间需要）</div>
                      <Select
                        value={addAccountId}
                        onChange={setAddAccountId}
                        style={{ width: "100%" }}
                        options={accountOptions}
                      />
                    </div>
                    <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                      <div>
                        <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>录制模式</div>
                        <Select
                          value={addRecordMode}
                          onChange={setAddRecordMode}
                          style={{ width: "100%" }}
                          options={[
                            { value: "none", label: "不录制" },
                            { value: "video", label: "录制视频（画面 + 声音）" },
                            { value: "audio", label: "仅录音频（省空间）" },
                          ]}
                        />
                      </div>
                      <div>
                        <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>语音转文本</div>
                        <Select
                          value={addTranscribeMode}
                          onChange={setAddTranscribeMode}
                          style={{ width: "100%" }}
                          options={[
                            { value: "none", label: "不转文本" },
                            { value: "after_live", label: "下播自动转文本" },
                            { value: "realtime", label: "边播边转（TinyASR 秒级实时字幕）" },
                          ]}
                        />
                      </div>
                    </div>
                    {addRecordMode === "video" ? (
                      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                        <div>
                          <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>录制画质</div>
                          <Select
                            value={addQuality}
                            onChange={setAddQuality}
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
                          <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>自动分段时长</div>
                          <Select
                            value={addSegmentMinutes}
                            onChange={setAddSegmentMinutes}
                            style={{ width: "100%" }}
                            options={[
                              { value: 0, label: "不分段" },
                              { value: 30, label: "每 30 分钟分段" },
                              { value: 60, label: "每 60 分钟分段" },
                            ]}
                          />
                        </div>
                      </div>
                    ) : null}
                    <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                      <div>
                        <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>分组标签</div>
                        <Input
                          value={addTag}
                          onChange={(e) => setAddTag(e.target.value)}
                          placeholder="如：竞品、医生、重点主播"
                        />
                      </div>
                      <div>
                        <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>大额礼物提醒（抖币）</div>
                        <InputNumber
                          min={0}
                          style={{ width: "100%" }}
                          value={addMinDiamond}
                          onChange={(v) => setAddMinDiamond(Number(v || 0))}
                          placeholder="0 表示不提醒"
                        />
                      </div>
                    </div>
                    <div>
                      <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>弹幕关键词提醒（逗号分隔）</div>
                      <Input
                        value={addKeywords}
                        onChange={(e) => setAddKeywords(e.target.value)}
                        placeholder="如：挂号, 预约, 价格, 怎么买"
                      />
                    </div>
                  </div>
                ),
              },
            ]}
          />

          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Switch checked={addAutoStart} onChange={setAddAutoStart} />
            <span style={{ fontSize: 12 }}>添加后立即开始值守</span>
          </div>
        </div>
      </Modal>

      {/* 编辑房间监控与录制设置弹窗 */}
      <Modal
        title={`房间设置 · ${editingRoom?.anchorName || editingRoom?.webRid || ""}`}
        open={Boolean(editingRoom)}
        onCancel={() => setEditingRoom(null)}
        onOk={() => void handleSaveRules()}
        okText="保存"
        confirmLoading={savingRules}
        width={480}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 12, paddingTop: 8 }}>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>使用抖音账号</div>
            <Select
              value={editAccountId}
              onChange={setEditAccountId}
              style={{ width: "100%" }}
              options={accountOptions}
            />
          </div>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6 }}>开播自动录制</div>
            <Space size={16}>
              <Checkbox
                checked={editRecordMode === "video"}
                onChange={(e) => setEditRecordMode(e.target.checked ? "video" : "none")}
              >
                <VideoCameraOutlined style={{ marginRight: 4 }} />
                录制视频
              </Checkbox>
              <Checkbox
                checked={editRecordMode === "audio"}
                onChange={(e) => setEditRecordMode(e.target.checked ? "audio" : "none")}
              >
                <AudioOutlined style={{ marginRight: 4 }} />
                仅录音频
              </Checkbox>
            </Space>
          </div>
          {editRecordMode === "video" ? (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <div>
                <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>录制画质</div>
                <Select
                  value={editQuality}
                  onChange={setEditQuality}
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
                <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>自动分段时长</div>
                <Select
                  value={editSegmentMinutes}
                  onChange={setEditSegmentMinutes}
                  style={{ width: "100%" }}
                  options={[
                    { value: 0, label: "不分段" },
                    { value: 30, label: "每 30 分钟分段" },
                    { value: 60, label: "每 60 分钟分段" },
                  ]}
                />
              </div>
            </div>
          ) : null}
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>语音转文本</div>
            <Select
              value={editTranscribeMode}
              onChange={(val) => setEditTranscribeMode(val)}
              style={{ width: "100%" }}
              options={[
                { value: "none", label: "不转文本" },
                { value: "after_live", label: "下播自动转文本（播完统一生成文稿）" },
                { value: "realtime", label: "边播边转（TinyASR 秒级实时字幕 / 其他引擎每分钟分段）" },
              ]}
            />
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>分组标签</div>
              <Input value={editTag} onChange={(e) => setEditTag(e.target.value)} />
            </div>
            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>大额礼物提醒（抖币）</div>
              <InputNumber
                min={0}
                style={{ width: "100%" }}
                value={editMinDiamond}
                onChange={(v) => setEditMinDiamond(Number(v || 0))}
              />
            </div>
          </div>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>弹幕关键词提醒（逗号分隔）</div>
            <Input value={editKeywords} onChange={(e) => setEditKeywords(e.target.value)} />
          </div>
        </div>
      </Modal>

      {/* 全局录制与通知设置抽屉 */}
      <RecordPrefsDrawer
        open={prefsOpen}
        diskFreeBytes={dashboard.diskFreeBytes}
        onClose={() => setPrefsOpen(false)}
        onSaved={(saved) => setRecordPrefs(saved)}
      />

      {/* 单间互动动态抽屉 */}
      <Drawer
        title={
          focusedRoom ? (
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span>{focusedRoom.anchorName || `直播间 ${focusedRoom.webRid}`}</span>
              <Tag color={(STATUS_META[focusedRoom.status] || { color: "default" }).color}>
                {(STATUS_META[focusedRoom.status] || { label: focusedRoom.status }).label}
              </Tag>
              <span style={{ fontSize: 12, opacity: 0.65 }}>
                在线 {focusedRoom.viewerCount.toLocaleString()} ·{" "}
                {focusedRoom.platform === "bilibili" ? "电池" : "抖币"}{" "}
                {focusedRoom.diamondTotal.toLocaleString()}
              </span>
            </div>
          ) : (
            "直播间动态"
          )
        }
        open={Boolean(focusedRoomId)}
        onClose={() => setFocusedRoomId(null)}
        size="large"
        extra={
          focusedRoomId ? (
            eventTab === "caption" ? (
              <Space size={6}>
                <Button
                  size="small"
                  icon={<CopyOutlined />}
                  disabled={
                    !(focusedCaption?.committedSegments.length || focusedCaption?.partialText)
                  }
                  onClick={() => {
                    const text = [
                      ...(focusedCaption?.committedSegments.map((s) => s.text) ?? []),
                      focusedCaption?.partialText || "",
                    ]
                      .filter(Boolean)
                      .join("\n");
                    if (!text.trim()) return;
                    void navigator.clipboard
                      .writeText(text)
                      .then(() => message.success("已复制实时口播全文"))
                      .catch(() => message.error("复制失败"));
                  }}
                >
                  复制全文
                </Button>
                <Button
                  size="small"
                  icon={<DownloadOutlined />}
                  disabled={!focusedCaption?.committedSegments.length}
                  onClick={() => {
                    const segs = focusedCaption?.committedSegments ?? [];
                    if (!segs.length) return;
                    const fmtSrtTs = (sec: number) => {
                      const ms = Math.max(0, Math.round(sec * 1000));
                      const h = String(Math.floor(ms / 3600000)).padStart(2, "0");
                      const m = String(Math.floor((ms % 3600000) / 60000)).padStart(2, "0");
                      const s = String(Math.floor((ms % 60000) / 1000)).padStart(2, "0");
                      const rem = String(ms % 1000).padStart(3, "0");
                      return `${h}:${m}:${s},${rem}`;
                    };
                    const srt = segs
                      .map(
                        (seg, i) =>
                          `${i + 1}\n${fmtSrtTs(seg.start)} --> ${fmtSrtTs(Math.max(seg.end, seg.start + 0.5))}\n${seg.text}`,
                      )
                      .join("\n\n");
                    void transcribeExportText(`${focusedRoom?.anchorName || "直播实时口播"}.srt`, srt, "srt")
                      .then((saved) => {
                        if (saved) message.success(`已导出 SRT 字幕至 ${saved}`);
                      })
                      .catch((e) => message.error(errorText(e)));
                  }}
                >
                  导出 SRT
                </Button>
                <Button
                  size="small"
                  icon={<FileTextOutlined />}
                  onClick={() => {
                    setFocusedRoomId(null);
                    onNavigate("transcribe");
                  }}
                >
                  转文本中心
                </Button>
              </Space>
            ) : (
              <Space>
                <Button
                  size="small"
                  icon={<DownloadOutlined />}
                  onClick={() => void handleExport(focusedRoomId)}
                >
                  导出表格
                </Button>
                <Popconfirm
                  title="清空该直播间的历史记录？"
                  onConfirm={() =>
                    void liveClearEvents(focusedRoomId).then(() => {
                      setEvents([]);
                      message.success("已清空");
                    })
                  }
                >
                  <Button size="small" danger>
                    清空记录
                  </Button>
                </Popconfirm>
              </Space>
            )
          ) : null
        }
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 12, height: "100%" }}>
          <Segmented
            value={eventTab}
            onChange={(val) => setEventTab(String(val))}
            options={[
              { value: "all", label: "全部动态" },
              { value: "chat", label: "弹幕" },
              { value: "gift", label: "礼物" },
              { value: "alert", label: "仅看提醒" },
              {
                value: "caption",
                label: (
                  <Space size={4}>
                    <ThunderboltOutlined />
                    <span>实时口播</span>
                    {focusedRoomId && liveCaptions[focusedRoomId]?.active ? (
                      <Badge status="processing" />
                    ) : null}
                  </Space>
                ),
              },
            ]}
          />
          {eventTab === "caption" ? (
            (() => {
              const cap = focusedCaption;
              const segs: LiveAsrSegment[] = cap?.committedSegments ?? [];
              const fmtTs = (sec: number) => {
                const s = Math.max(0, Math.floor(sec));
                const mm = String(Math.floor(s / 60)).padStart(2, "0");
                const ss = String(s % 60).padStart(2, "0");
                return `${mm}:${ss}`;
              };
              const totalChars =
                segs.reduce((acc, s) => acc + s.text.length, 0) + (cap?.partialText?.length ?? 0);

              return (
                <div style={{ display: "flex", flexDirection: "column", gap: 10, flex: 1, minHeight: 0 }}>
                  {cap?.active || segs.length > 0 ? (
                    <div
                      className="tabular-nums"
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        fontSize: 12,
                        color: "var(--dm-text-secondary)",
                        padding: "0 2px",
                      }}
                    >
                      <Space size={6}>
                        <Badge status={cap?.active ? "processing" : "success"} />
                        <span>
                          {cap?.active ? "TinyASR 实时识别中" : "最近一场实时口播"}
                          {cap?.durationSec ? ` · ${fmtTs(cap.durationSec)}` : ""}
                        </span>
                      </Space>
                      <span>{totalChars > 0 ? `共 ${totalChars} 字` : "等待主播开口..."}</span>
                    </div>
                  ) : null}

                  {cap?.error ? <Alert type="warning" showIcon title={cap.error} /> : null}

                  <div
                    ref={captionScrollRef}
                    style={{
                      flex: 1,
                      overflowY: "auto",
                      display: "flex",
                      flexDirection: "column",
                      gap: 2,
                      padding: "4px 2px",
                    }}
                  >
                    {segs.length === 0 && !cap?.partialText ? (
                      (() => {
                        const tinyEnabledAndReady = asrProvider === "tinyasr" && tinyasrReady;
                        const roomRealtimeOn = focusedRoom?.transcribeMode === "realtime";
                        const roomIsLive = focusedRoom?.status === "live";

                        const handleQuickEnableRealtime = async () => {
                          if (!focusedRoom) return;
                          setEnablingRealtime(true);
                          try {
                            await liveUpdateRoomRules({
                              id: focusedRoom.id,
                              tag: focusedRoom.tag,
                              keywords: focusedRoom.keywords,
                              minGiftDiamond: focusedRoom.minGiftDiamond,
                              accountId: focusedRoom.accountId,
                              recordMode: (focusedRoom.recordMode as "none" | "video" | "audio") || "none",
                              transcribeMode: "realtime",
                              recordQuality: (focusedRoom.recordQuality as "origin" | "hd" | "sd" | "ld") || "origin",
                              segmentMinutes: focusedRoom.segmentMinutes,
                            });
                            await loadDashboard();
                            message.success("已为该直播间开启「边播边转」，正在接入实时字幕...");
                          } catch (e) {
                            message.error(errorText(e));
                          } finally {
                            setEnablingRealtime(false);
                          }
                        };

                        if (cap?.active) {
                          return (
                            <Empty
                              image={Empty.PRESENTED_IMAGE_SIMPLE}
                              description="正在聆听直播间声音，主播开口后将秒级出字..."
                            />
                          );
                        }
                        if (!tinyEnabledAndReady) {
                          return (
                            <Empty
                              image={Empty.PRESENTED_IMAGE_SIMPLE}
                              description="请先在「系统设置 → 转录引擎」选择 TinyASR 并下载约 35 MB 中文模型，即可体验秒级实时字幕"
                            >
                              <Button
                                type="primary"
                                size="small"
                                onClick={() => {
                                  setFocusedRoomId(null);
                                  if (onOpenEngineSettings) onOpenEngineSettings();
                                  else onNavigate("settings");
                                }}
                              >
                                前往配置 TinyASR 引擎
                              </Button>
                            </Empty>
                          );
                        }
                        if (!roomRealtimeOn) {
                          return (
                            <Empty
                              image={Empty.PRESENTED_IMAGE_SIMPLE}
                              description="TinyASR 引擎已就绪，当前直播间尚未开启「边播边转」"
                            >
                              <Button
                                type="primary"
                                size="small"
                                icon={<ThunderboltOutlined />}
                                loading={enablingRealtime}
                                onClick={() => void handleQuickEnableRealtime()}
                              >
                                立即为本房间开启实时字幕
                              </Button>
                            </Empty>
                          );
                        }
                        return (
                          <Empty
                            image={Empty.PRESENTED_IMAGE_SIMPLE}
                            description={
                              roomIsLive
                                ? "已开启「边播边转」，正在自动接入直播音频流（数秒内出字）..."
                                : "已开启「边播边转」，主播开播后将自动启动 TinyASR 秒级实时字幕"
                            }
                          />
                        );
                      })()
                    ) : (
                      <>
                        {segs.map((seg, idx) => (
                          <div
                            key={`${idx}-${seg.start}`}
                            style={{
                              display: "flex",
                              gap: 12,
                              padding: "6px 8px",
                              borderRadius: 6,
                              fontSize: 14,
                              lineHeight: 1.65,
                              color: "var(--dm-text)",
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
                              {fmtTs(seg.start)}
                            </span>
                            <span>{seg.text}</span>
                          </div>
                        ))}
                        {cap?.partialText ? (
                          <div
                            style={{
                              display: "flex",
                              gap: 12,
                              padding: "6px 8px",
                              borderRadius: 6,
                              background: "rgba(124, 58, 237, 0.05)",
                              fontSize: 14,
                              lineHeight: 1.65,
                              color: "var(--dm-text-secondary)",
                            }}
                          >
                            <span
                              style={{
                                fontSize: 11.5,
                                color: "#7c3aed",
                                fontFamily: "monospace",
                                flexShrink: 0,
                                marginTop: 3,
                              }}
                            >
                              LIVE
                            </span>
                            <span>{cap.partialText}</span>
                          </div>
                        ) : null}
                        <div ref={captionEndRef} />
                      </>
                    )}
                  </div>
                </div>
              );
            })()
          ) : (
          <div
            style={{
              flex: 1,
              overflowY: "auto",
              display: "flex",
              flexDirection: "column",
              gap: 6,
            }}
          >
            {loadingEvents ? (
              <div style={{ padding: 24, textAlign: "center", opacity: 0.6 }}>加载中...</div>
            ) : events.length === 0 ? (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无弹幕或礼物记录" />
            ) : (
              events.map((ev) => (
                <div
                  key={`${ev.id}-${ev.createdAt}`}
                  style={{
                    padding: "8px 10px",
                    borderRadius: 8,
                    fontSize: 13,
                    border: ev.isAlert
                      ? "1px solid rgba(220,38,38,0.45)"
                      : "1px solid var(--dm-border, rgba(148,163,184,0.16))",
                    background: ev.isAlert
                      ? "rgba(220,38,38,0.08)"
                      : ev.eventType === "gift"
                        ? "rgba(217,119,6,0.08)"
                        : "transparent",
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <span style={{ fontSize: 11, opacity: 0.5, fontFamily: "monospace" }}>
                      {formatTime(ev.createdAt)}
                    </span>
                    {ev.eventType === "gift" ? (
                      <Tag color="gold" style={{ margin: 0 }}>
                        礼物
                      </Tag>
                    ) : ev.eventType === "chat" ? (
                      <Tag color="blue" style={{ margin: 0 }}>
                        弹幕
                      </Tag>
                    ) : (
                      <Tag style={{ margin: 0 }}>互动</Tag>
                    )}
                    {ev.isAlert ? (
                      <Tag color="red" icon={<AlertOutlined />} style={{ margin: 0 }}>
                        提醒
                      </Tag>
                    ) : null}
                    <span style={{ fontWeight: 600 }}>{ev.userName || ev.userId || "匿名观众"}</span>
                    <span>{ev.content}</span>
                  </div>
                </div>
              ))
            )}
          </div>
          )}
        </div>
      </Drawer>
    </div>
  );
}
