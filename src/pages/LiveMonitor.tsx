import {
  AlertOutlined,
  AudioOutlined,
  DeleteOutlined,
  DownloadOutlined,
  EyeOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  GiftOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  PlusOutlined,
  SearchOutlined,
  SettingOutlined,
  TeamOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import {
  Alert,
  App as AntApp,
  Badge,
  Button,
  Checkbox,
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
  liveListEvents,
  liveRemoveRoom,
  liveStartAll,
  liveStartRoom,
  liveStopAll,
  liveStopRoom,
  liveUpdateRoomRules,
  onLiveEvent,
  onLiveSnapshot,
  revealPath,
  type DouyinAccount,
  type LiveDashboardSnapshot,
  type LiveEventRow,
  type LiveRoomSnapshot,
  type Page,
} from "../api";
import { errorText } from "../format";
import { transcribeQueue } from "../lib/transcribeQueue";

const STATUS_META: Record<string, { label: string; color: string }> = {
  live: { label: "直播中", color: "success" },
  connecting: { label: "连接中", color: "processing" },
  polling: { label: "等待开播", color: "blue" },
  offline: { label: "未开播", color: "default" },
  error: { label: "重连中", color: "warning" },
  idle: { label: "已停止", color: "default" },
};

function formatTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export default function LiveMonitor({
  active,
  onNavigate,
}: {
  active: boolean;
  onNavigate: (next: Page) => void;
}) {
  const { message } = AntApp.useApp();

  const [dashboard, setDashboard] = useState<LiveDashboardSnapshot>({
    rooms: [],
    totalRooms: 0,
    liveRooms: 0,
    pollingRooms: 0,
    totalChats: 0,
    totalDiamonds: 0,
    totalAlerts: 0,
  });
  const [accounts, setAccounts] = useState<DouyinAccount[]>([]);
  const [statusFilter, setStatusFilter] = useState<string>("all");
  const [tagFilter, setTagFilter] = useState<string>("all");
  const [keyword, setKeyword] = useState<string>("");

  // 添加直播间弹窗
  const [addOpen, setAddOpen] = useState(false);
  const [addText, setAddText] = useState("");
  const [addAccountId, setAddAccountId] = useState<string>("");
  const [addRecordMode, setAddRecordMode] = useState<"none" | "video" | "audio">("none");
  const [addTranscribeMode, setAddTranscribeMode] = useState<"none" | "after_live" | "realtime">("none");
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
  const [editTag, setEditTag] = useState("");
  const [editKeywords, setEditKeywords] = useState("");
  const [editMinDiamond, setEditMinDiamond] = useState<number>(0);
  const [savingRules, setSavingRules] = useState(false);

  // 单间动态抽屉
  const [focusedRoomId, setFocusedRoomId] = useState<string | null>(null);
  const [eventTab, setEventTab] = useState<string>("all");
  const [events, setEvents] = useState<LiveEventRow[]>([]);
  const [loadingEvents, setLoadingEvents] = useState(false);
  const focusedRoomIdRef = useRef<string | null>(null);
  const eventTabRef = useRef<string>("all");
  const eventSeqRef = useRef<number>(1);

  focusedRoomIdRef.current = focusedRoomId;
  eventTabRef.current = eventTab;

  const loadDashboard = useCallback(async () => {
    if (!isDesktop) return;
    try {
      const [snap, accs] = await Promise.all([
        liveGetDashboard(),
        douyinListAccounts().catch(() => [] as DouyinAccount[]),
      ]);
      setDashboard(snap);
      setAccounts(accs);
    } catch (e) {
      message.error(errorText(e));
    }
  }, [message]);

  useEffect(() => {
    if (!isDesktop) return;
    void loadDashboard();
    let unlistenSnap: (() => void) | undefined;
    let unlistenEv: (() => void) | undefined;
    let cancelled = false;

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
    };
  }, [loadDashboard, message]);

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
      void loadRoomEvents(focusedRoomId, eventTab);
    } else {
      setEvents([]);
    }
  }, [focusedRoomId, eventTab, loadRoomEvents]);

  useEffect(() => {
    if (active) void loadDashboard();
  }, [active, loadDashboard]);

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
      if (statusFilter !== "all" && r.status !== statusFilter) return false;
      if (tagFilter === "__untagged__" && r.tag) return false;
      if (tagFilter !== "all" && tagFilter !== "__untagged__" && r.tag !== tagFilter) return false;
      if (!kw) return true;
      return [r.anchorName, r.title, r.webRid, r.tag, r.keywords, r.accountName]
        .join(" ")
        .toLowerCase()
        .includes(kw);
    });
  }, [dashboard.rooms, statusFilter, tagFilter, keyword]);

  const focusedRoom = useMemo(
    () => dashboard.rooms.find((r) => r.id === focusedRoomId) || null,
    [dashboard.rooms, focusedRoomId],
  );

  const openAddModal = () => {
    setAddAccountId(accounts[0]?.id || "");
    setAddRecordMode("none");
    setAddTranscribeMode("none");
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
      });
      message.success("监控设置已保存");
      setEditingRoom(null);
      await loadDashboard();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setSavingRules(false);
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

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* 头部标题与核心操作 */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          flexWrap: "wrap",
          gap: 12,
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: 18, fontWeight: 700 }}>抖音直播间监控</h2>
          <div style={{ fontSize: 12, opacity: 0.65, marginTop: 2 }}>
            实时追踪直播间弹幕、礼物与在线变化，支持关键词提醒与表格导出
          </div>
        </div>
        <Space wrap>
          <Button
            icon={<TeamOutlined />}
            onClick={() => onNavigate("douyin-accounts")}
          >
            账号管理{accounts.length > 0 ? ` (${accounts.length})` : ""}
          </Button>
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
          <Button type="primary" icon={<PlusOutlined />} onClick={openAddModal}>
            添加直播间
          </Button>
        </Space>
      </div>

      {/* 未添加抖音账号时的温和引导 */}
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
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(140px, 1fr))",
          gap: 10,
        }}
      >
        {[
          { label: "监控房间", value: dashboard.totalRooms },
          { label: "直播中", value: dashboard.liveRooms, color: "#16a34a" },
          { label: "等待开播", value: dashboard.pollingRooms, color: "#2563eb" },
          { label: "累计弹幕", value: dashboard.totalChats },
          { label: "累计抖币", value: dashboard.totalDiamonds, color: "#d97706" },
          { label: "提醒消息", value: dashboard.totalAlerts, color: "#dc2626" },
        ].map((card) => (
          <div
            key={card.label}
            style={{
              padding: "12px 14px",
              borderRadius: 12,
              border: "1px solid var(--dm-border, rgba(148,163,184,0.2))",
              background: "var(--dm-surface, rgba(255,255,255,0.03))",
            }}
          >
            <div style={{ fontSize: 12, opacity: 0.65 }}>{card.label}</div>
            <div
              className="tabular-nums"
              style={{
                fontSize: 22,
                fontWeight: 700,
                marginTop: 4,
                color: card.color,
              }}
            >
              {card.value.toLocaleString()}
            </div>
          </div>
        ))}
      </div>

      {/* 筛选栏 */}
      <div style={{ display: "flex", flexWrap: "wrap", gap: 10, alignItems: "center" }}>
        <Select
          value={statusFilter}
          onChange={setStatusFilter}
          style={{ width: 130 }}
          options={[
            { value: "all", label: "全部状态" },
            { value: "live", label: "直播中" },
            { value: "polling", label: "等待开播" },
            { value: "offline", label: "未开播" },
            { value: "error", label: "重连中" },
            { value: "idle", label: "已停止" },
          ]}
        />
        <Select
          value={tagFilter}
          onChange={setTagFilter}
          style={{ width: 150 }}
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

      {/* 房间监控列表 */}
      <Table<LiveRoomSnapshot>
        rowKey="id"
        size="middle"
        dataSource={filteredRooms}
        pagination={{ pageSize: 20, showSizeChanger: true, showTotal: (t) => `共 ${t} 个直播间` }}
        locale={{
          emptyText: (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="还没有监控的直播间，点击右上角「添加直播间」开始"
            />
          ),
        }}
        columns={[
          {
            title: "主播 / 直播间",
            key: "anchor",
            width: 280,
            render: (_, r) => (
              <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                  <span style={{ fontWeight: 600 }}>
                    {r.anchorName || (r.webRid ? `直播间 ${r.webRid}` : r.sourceUrl)}
                  </span>
                  {r.tag ? <Tag color="geekblue">{r.tag}</Tag> : null}
                  {r.recording ? (
                    <Tag
                      color="red"
                      icon={r.recordMode === "audio" ? <AudioOutlined /> : <VideoCameraOutlined />}
                    >
                      {r.recordMode === "audio" ? "录音频中" : "录视频中"}
                    </Tag>
                  ) : r.recordMode === "video" ? (
                    <Tag icon={<VideoCameraOutlined />}>开播录视频</Tag>
                  ) : r.recordMode === "audio" ? (
                    <Tag icon={<AudioOutlined />}>开播录音频</Tag>
                  ) : null}
                  {r.transcribeMode === "realtime" ? (
                    <Tag color="purple" icon={<FileTextOutlined />}>
                      边播边转
                    </Tag>
                  ) : r.transcribeMode === "after_live" ? (
                    <Tag color="cyan" icon={<FileTextOutlined />}>
                      下播转文本
                    </Tag>
                  ) : null}
                </div>
                {r.title ? (
                  <div style={{ fontSize: 12, opacity: 0.75 }} title={r.title}>
                    {r.title}
                  </div>
                ) : null}
                <div style={{ fontSize: 11, opacity: 0.55 }}>
                  房间号: {r.webRid || "识别中"}
                  {r.accountName ? ` · 账号: ${r.accountName}` : ""}
                  {r.keywords ? ` · 关键词: ${r.keywords}` : ""}
                </div>
              </div>
            ),
          },
          {
            title: "状态",
            key: "status",
            width: 105,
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
            title: "在线人数",
            dataIndex: "viewerCount",
            width: 95,
            render: (v: number) => <span className="tabular-nums">{v.toLocaleString()}</span>,
          },
          {
            title: "弹幕数",
            dataIndex: "chatCount",
            width: 90,
            render: (v: number) => <span className="tabular-nums">{v.toLocaleString()}</span>,
          },
          {
            title: "礼物 / 抖币",
            key: "gift",
            width: 130,
            render: (_, r) => (
              <div className="tabular-nums" style={{ fontSize: 12 }}>
                <div>
                  <GiftOutlined style={{ color: "#d97706", marginRight: 4 }} />
                  {r.diamondTotal.toLocaleString()} 抖币
                </div>
                <div style={{ opacity: 0.55 }}>{r.giftCount.toLocaleString()} 个</div>
              </div>
            ),
          },
          {
            title: "提醒",
            dataIndex: "alertCount",
            width: 70,
            render: (v: number) =>
              v > 0 ? <Badge count={v} overflowCount={999} /> : <span style={{ opacity: 0.4 }}>0</span>,
          },
          {
            title: "操作",
            key: "actions",
            width: 220,
            render: (_, r) => {
              const running = r.status !== "idle";
              return (
                <Space size={4}>
                  <Button
                    size="small"
                    type={running ? "default" : "primary"}
                    icon={running ? <PauseCircleOutlined /> : <PlayCircleOutlined />}
                    onClick={() => void (running ? liveStopRoom(r.id) : liveStartRoom(r.id))}
                  >
                    {running ? "停止" : "启动"}
                  </Button>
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
                  {r.recordPath ? (
                    <>
                      <Tooltip title="打开录制文件位置">
                        <Button
                          size="small"
                          icon={<FolderOpenOutlined />}
                          onClick={() => void revealPath(r.recordPath!)}
                        />
                      </Tooltip>
                      <Tooltip title="将录制文件转文本">
                        <Button
                          size="small"
                          icon={<FileTextOutlined />}
                          onClick={() => void handleTranscribeRecording(r)}
                        />
                      </Tooltip>
                    </>
                  ) : null}
                  <Tooltip title="监控设置">
                    <Button
                      size="small"
                      icon={<SettingOutlined />}
                      onClick={() => openEditRules(r)}
                    />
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

      {/* 添加直播间弹窗 */}
      <Modal
        title="添加抖音直播间"
        open={addOpen}
        onCancel={() => setAddOpen(false)}
        onOk={() => void handleBatchAdd()}
        okText="添加"
        confirmLoading={adding}
        width={540}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 12, paddingTop: 8 }}>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>
              直播间链接或房间号（每行一个，支持批量粘贴）
            </div>
            <Input.TextArea
              rows={4}
              value={addText}
              onChange={(e) => setAddText(e.target.value)}
              placeholder={"https://live.douyin.com/123456789\nhttps://v.douyin.com/xxxxxxx/\n987654321"}
            />
          </div>
          <div>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                marginBottom: 4,
              }}
            >
              <span style={{ fontSize: 12, fontWeight: 600 }}>使用抖音账号</span>
              <Button
                type="link"
                size="small"
                style={{ padding: 0, height: "auto", fontSize: 12 }}
                onClick={() => {
                  setAddOpen(false);
                  onNavigate("douyin-accounts");
                }}
              >
                去账号管理添加
              </Button>
            </div>
            <Select
              value={addAccountId}
              onChange={setAddAccountId}
              style={{ width: "100%" }}
              options={accountOptions}
            />
          </div>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6 }}>同步录制（可选，开播自动开录）</div>
            <Space size={16}>
              <Checkbox
                checked={addRecordMode === "video"}
                onChange={(e) => setAddRecordMode(e.target.checked ? "video" : "none")}
              >
                <VideoCameraOutlined style={{ marginRight: 4 }} />
                录制视频（画面 + 音频）
              </Checkbox>
              <Checkbox
                checked={addRecordMode === "audio"}
                onChange={(e) => setAddRecordMode(e.target.checked ? "audio" : "none")}
              >
                <AudioOutlined style={{ marginRight: 4 }} />
                仅录音频（省空间，适合转文字）
              </Checkbox>
            </Space>
          </div>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>语音转文本（可选）</div>
            <Select
              value={addTranscribeMode}
              onChange={(val) => setAddTranscribeMode(val)}
              style={{ width: "100%" }}
              options={[
                { value: "none", label: "不转文本" },
                { value: "after_live", label: "下播自动转文本（播完后统一生成文稿）" },
                { value: "realtime", label: "边播边转（每分钟自动分段出字）" },
              ]}
            />
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>分组标签（可选）</div>
              <Input
                value={addTag}
                onChange={(e) => setAddTag(e.target.value)}
                placeholder="如：医生、竞品、12月重点"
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
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>
              弹幕关键词提醒（逗号分隔，可选）
            </div>
            <Input
              value={addKeywords}
              onChange={(e) => setAddKeywords(e.target.value)}
              placeholder="如：挂号, 预约, 价格, 怎么买"
            />
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Switch checked={addAutoStart} onChange={setAddAutoStart} />
            <span style={{ fontSize: 12 }}>添加后立即开始监控</span>
          </div>
        </div>
      </Modal>

      {/* 编辑监控设置弹窗 */}
      <Modal
        title={`监控设置 · ${editingRoom?.anchorName || editingRoom?.webRid || ""}`}
        open={Boolean(editingRoom)}
        onCancel={() => setEditingRoom(null)}
        onOk={() => void handleSaveRules()}
        okText="保存"
        confirmLoading={savingRules}
        width={460}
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
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6 }}>同步录制（开播自动开录）</div>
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
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>语音转文本</div>
            <Select
              value={editTranscribeMode}
              onChange={(val) => setEditTranscribeMode(val)}
              style={{ width: "100%" }}
              options={[
                { value: "none", label: "不转文本" },
                { value: "after_live", label: "下播自动转文本（播完后统一生成文稿）" },
                { value: "realtime", label: "边播边转（每分钟自动分段出字）" },
              ]}
            />
          </div>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>分组标签</div>
            <Input value={editTag} onChange={(e) => setEditTag(e.target.value)} />
          </div>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>弹幕关键词提醒（逗号分隔）</div>
            <Input value={editKeywords} onChange={(e) => setEditKeywords(e.target.value)} />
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
      </Modal>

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
                在线 {focusedRoom.viewerCount.toLocaleString()} · 抖币{" "}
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
            ]}
          />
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
        </div>
      </Drawer>
    </div>
  );
}
