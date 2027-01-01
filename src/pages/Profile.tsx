import {
  CloudOutlined,
  LogoutOutlined,
  ReloadOutlined,
  SettingOutlined,
  SwapOutlined,
  UserOutlined,
} from "@ant-design/icons";
import { Alert, Button, Empty, Select, Space, Table, Tag, Tooltip } from "antd";
import { useCallback, useEffect, useMemo, useState } from "react";

import {
  fetchCreditRecords,
  fetchCreditTypes,
  fetchTranscribeCreditRate,
  type CreditRecordItem,
  type CreditTypeOption,
  type UserProfile,
} from "../api";
import { errorText } from "../format";

const PAGE_SIZE = 15;

const FALLBACK_TYPE_LABELS: Record<string, string> = {
  drama_catalog_deduct: "短剧榜单",
  drama_search_deduct: "短剧搜索",
  drama_detail_deduct: "短剧解析",
  drama_play_deduct: "短剧播放",
  audio_to_text: "语音转文本",
  video_to_text: "视频转文本",
  recharge: "积分充值",
  checkin: "每日签到",
  refund: "积分退回",
};

function resolveCreditTypeMeta(
  code: string,
  map: Map<string, string>,
): { label: string; color: string } {
  const label = map.get(code) || FALLBACK_TYPE_LABELS[code] || code;
  if (label.includes("充值") || label.includes("签到") || label.includes("退回") || label.includes("赠送")) {
    return { label, color: "green" };
  }
  if (label.includes("转文本")) {
    return { label, color: "purple" };
  }
  if (label.includes("短剧")) {
    return { label, color: "blue" };
  }
  if (label.includes("视频号") || label.includes("抖音")) {
    return { label, color: "cyan" };
  }
  return { label, color: "default" };
}

export default function Profile({
  active,
  authed,
  account,
  profile,
  onRefreshProfile,
  onOpenLogin,
  onLogout,
  onOpenTranscribeSettings,
}: {
  active: boolean;
  authed: boolean;
  account: string;
  profile: UserProfile | null;
  onRefreshProfile: () => Promise<void>;
  onOpenLogin: () => void;
  onLogout: () => void;
  onOpenTranscribeSettings: () => void;
}) {
  const [rate, setRate] = useState(1);
  const [types, setTypes] = useState<CreditTypeOption[]>([]);
  const [changeType, setChangeType] = useState("");
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [records, setRecords] = useState<CreditRecordItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadRecords = useCallback(
    async (nextPage: number, nextType: string) => {
      if (!authed) {
        setRecords([]);
        setTotal(0);
        return;
      }
      setLoading(true);
      setError(null);
      try {
        const res = await fetchCreditRecords({
          page: nextPage,
          pageSize: PAGE_SIZE,
          changeType: nextType,
        });
        setRecords(res.list);
        setTotal(res.total);
        setPage(res.page);
      } catch (reason) {
        setError(errorText(reason));
      } finally {
        setLoading(false);
      }
    },
    [authed],
  );

  const reloadAll = useCallback(async () => {
    void fetchTranscribeCreditRate().then(setRate);
    void fetchCreditTypes().then(setTypes);
    if (authed) {
      await onRefreshProfile();
      await loadRecords(page, changeType);
    }
  }, [authed, changeType, loadRecords, onRefreshProfile, page]);

  useEffect(() => {
    if (!active) return;
    void fetchTranscribeCreditRate().then(setRate);
    void fetchCreditTypes().then(setTypes);
    if (authed) {
      void onRefreshProfile();
      void loadRecords(1, changeType);
    }
  }, [active, authed, changeType, loadRecords, onRefreshProfile]);

  const typeLabelMap = useMemo(
    () => new Map(types.map((t) => [t.value, t.label])),
    [types],
  );

  const displayName = profile?.user.phone || profile?.user.username || account || "未登录";
  const isVip = Boolean(profile?.membership.is_vip);
  const credits = profile?.credits;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">个人中心</h1>
          <p className="dm-page-subtitle">查看账号信息、可用积分、云端转录计费标准与积分流水</p>
        </div>
        <Space wrap>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void reloadAll()}>
            刷新
          </Button>
          {authed ? (
            <>
              <Button icon={<SwapOutlined />} onClick={onOpenLogin}>
                切换账号
              </Button>
              <Button danger icon={<LogoutOutlined />} onClick={onLogout}>
                退出登录
              </Button>
            </>
          ) : (
            <Button type="primary" icon={<UserOutlined />} onClick={onOpenLogin}>
              立即登录 / 注册
            </Button>
          )}
        </Space>
      </div>

      {/* 账号与积分概览 */}
      <div className="dm-card" style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 12 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
            <span
              className={`dm-account-avatar${authed ? "" : " is-guest"}`}
              style={{ width: 46, height: 46, fontSize: 18, borderRadius: 14 }}
            >
              {authed ? displayName.slice(0, 1).toUpperCase() : <UserOutlined />}
            </span>
            <div>
              <Space size={8} wrap>
                <span style={{ fontSize: 16, fontWeight: 700, color: "var(--dm-text)" }}>
                  {authed ? displayName : "尚未登录 DataMedia 账号"}
                </span>
                {authed ? (
                  <Tag color={isVip ? "gold" : "purple"} style={{ margin: 0 }}>
                    {isVip ? (profile?.membership.plan_code?.toUpperCase() || "VIP") : "普通用户"}
                  </Tag>
                ) : null}
              </Space>
              <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", marginTop: 3 }}>
                {authed
                  ? profile?.membership.expires_at
                    ? `会员有效期至 ${profile.membership.expires_at.slice(0, 10)}`
                    : "已登录，可使用官方云端转录与全部在线服务"
                  : "登录后可查看可用积分与积分流水，本地 TinyASR / Whisper 离线转录无需登录"}
              </div>
            </div>
          </div>

          {authed && typeof credits === "number" ? (
            <div style={{ textAlign: "right" }}>
              <div style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>当前可用积分</div>
              <div
                className="tabular-nums"
                style={{ fontSize: 26, fontWeight: 700, color: "var(--dm-accent)", lineHeight: 1.2 }}
              >
                {credits.toLocaleString("zh-CN")}
              </div>
            </div>
          ) : null}
        </div>

        {/* 云端转录计费标准 */}
        <div
          style={{
            padding: "14px 16px",
            borderRadius: 14,
            background: "var(--dm-surface-elevated)",
            border: "1px solid var(--dm-border)",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 14,
            flexWrap: "wrap",
          }}
        >
          <div>
            <Space size={8} wrap>
              <CloudOutlined style={{ color: "var(--dm-accent)" }} />
              <span style={{ fontSize: 13.5, fontWeight: 600, color: "var(--dm-text)" }}>
                云端语音转文本计费标准
              </span>
              <Tag color="purple" style={{ margin: 0, fontSize: 11 }}>DataMedia 官方</Tag>
            </Space>
            <div style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginTop: 4 }}>
              按音视频时长计费，不足 1 分钟按 1 分钟计；会员优先消耗当月免费分钟数，也可切换本地 TinyASR / Whisper 免费离线转录
            </div>
          </div>
          <Space size={12} wrap>
            <div className="tabular-nums" style={{ textAlign: "right" }}>
              <span style={{ fontSize: 20, fontWeight: 700, color: "var(--dm-accent)" }}>{rate}</span>
              <span style={{ fontSize: 12, color: "var(--dm-text-secondary)", marginLeft: 4 }}>积分 / 分钟</span>
            </div>
            <Button size="small" icon={<SettingOutlined />} onClick={onOpenTranscribeSettings}>
              转录引擎设置
            </Button>
          </Space>
        </div>
      </div>

      {/* 积分流水列表 */}
      <div className="dm-card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <Space size={8}>
            <span style={{ fontSize: 15, fontWeight: 700, color: "var(--dm-text)" }}>积分流水</span>
            {authed ? (
              <span className="tabular-nums" style={{ fontSize: 12, color: "var(--dm-text-muted)" }}>
                共 {total} 条
              </span>
            ) : null}
          </Space>
          {authed ? (
            <Select
              size="small"
              value={changeType}
              onChange={(val) => {
                setChangeType(val);
                setPage(1);
                void loadRecords(1, val);
              }}
              style={{ width: 170 }}
              options={[
                { value: "", label: "全部类型" },
                ...types.map((t) => ({ value: t.value, label: t.label })),
              ]}
            />
          ) : null}
        </div>

        {error ? <Alert type="error" showIcon title={error} /> : null}

        {!authed ? (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description="登录后可查看账户积分流水明细"
          >
            <Button type="primary" onClick={onOpenLogin}>
              立即登录
            </Button>
          </Empty>
        ) : (
          <Table<CreditRecordItem>
            rowKey="id"
            size="middle"
            tableLayout="fixed"
            loading={loading}
            dataSource={records}
            locale={{
              emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无积分流水记录" />,
            }}
            pagination={{
              current: page,
              pageSize: PAGE_SIZE,
              total,
              showSizeChanger: false,
              showTotal: (t) => `共 ${t} 条记录`,
              onChange: (next) => {
                setPage(next);
                void loadRecords(next, changeType);
              },
            }}
            columns={[
              {
                title: "时间",
                dataIndex: "created_at",
                width: 162,
                render: (v: string) => (
                  <span
                    className="tabular-nums"
                    style={{
                      fontSize: 12,
                      color: "var(--dm-text-secondary)",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {v}
                  </span>
                ),
              },
              {
                title: "类型",
                dataIndex: "change_type",
                width: 136,
                render: (v: string) => {
                  const meta = resolveCreditTypeMeta(v, typeLabelMap);
                  return (
                    <Tag color={meta.color} style={{ margin: 0, fontSize: 11.5, whiteSpace: "nowrap" }}>
                      {meta.label}
                    </Tag>
                  );
                },
              },
              {
                title: "说明",
                dataIndex: "change_reason",
                ellipsis: { showTitle: false },
                render: (v: string) =>
                  v ? (
                    <Tooltip title={v} placement="topLeft">
                      <span
                        style={{
                          fontSize: 12.5,
                          color: "var(--dm-text)",
                          display: "block",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {v}
                      </span>
                    </Tooltip>
                  ) : (
                    <span style={{ opacity: 0.45 }}>—</span>
                  ),
              },
              {
                title: <span style={{ whiteSpace: "nowrap" }}>积分变动</span>,
                dataIndex: "change_credit",
                width: 96,
                align: "right",
                render: (v: number) => (
                  <span
                    className="tabular-nums"
                    style={{
                      fontWeight: 700,
                      whiteSpace: "nowrap",
                      color: v > 0 ? "var(--dm-success)" : v < 0 ? "var(--dm-danger)" : "var(--dm-text-muted)",
                    }}
                  >
                    {v > 0 ? `+${v}` : v}
                  </span>
                ),
              },
              {
                title: <span style={{ whiteSpace: "nowrap" }}>变动后余额</span>,
                dataIndex: "change_after",
                width: 108,
                align: "right",
                render: (v: number) => (
                  <span
                    className="tabular-nums"
                    style={{
                      fontSize: 12.5,
                      color: "var(--dm-text-secondary)",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {v.toLocaleString("zh-CN")}
                  </span>
                ),
              },
            ]}
          />
        )}
      </div>
    </div>
  );
}
