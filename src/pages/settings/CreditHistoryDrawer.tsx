import { ReloadOutlined } from "@ant-design/icons";
import { Alert, Button, Drawer, Empty, Select, Space, Table, Tag, Tooltip } from "antd";
import { useCallback, useEffect, useMemo, useState } from "react";

import {
  fetchCreditRecords,
  fetchCreditTypes,
  fetchTranscribeCreditRate,
  type CreditRecordItem,
  type CreditTypeOption,
  type UserProfile,
} from "../../api";
import { errorText } from "../../format";

const PAGE_SIZE = 20;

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

export default function CreditHistoryDrawer({
  open,
  profile,
  onClose,
}: {
  open: boolean;
  profile: UserProfile | null;
  onClose: () => void;
}) {
  const [types, setTypes] = useState<CreditTypeOption[]>([]);
  const [changeType, setChangeType] = useState("");
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [list, setList] = useState<CreditRecordItem[]>([]);
  const [rate, setRate] = useState(1);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async (nextPage: number, nextType: string) => {
    setLoading(true);
    setError(null);
    try {
      const data = await fetchCreditRecords({
        page: nextPage,
        pageSize: PAGE_SIZE,
        changeType: nextType,
      });
      setList(data.list);
      setTotal(data.total);
      setPage(data.page);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    void fetchCreditTypes().then(setTypes);
    void fetchTranscribeCreditRate().then(setRate);
    void load(1, changeType);
  }, [open, changeType, load]);

  const typeLabelMap = useMemo(
    () => new Map(types.map((t) => [t.value, t.label])),
    [types],
  );

  return (
    <Drawer
      title="积分流水"
      open={open}
      onClose={onClose}
      width={680}
      styles={{ body: { padding: "16px 20px" } }}
      extra={
        <Space size={8}>
          {typeof profile?.credits === "number" ? (
            <span className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-secondary)" }}>
              可用积分 <strong style={{ color: "var(--dm-text)" }}>{profile.credits.toLocaleString("zh-CN")}</strong>
            </span>
          ) : null}
          <Tag color="purple" className="tabular-nums" style={{ margin: 0 }}>
            云端转录 {rate} 积分/分钟
          </Tag>
        </Space>
      }
    >
      <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
          <Select
            value={changeType}
            onChange={(val) => {
              setChangeType(val);
              setPage(1);
            }}
            style={{ width: 180 }}
            options={[
              { value: "", label: "全部类型" },
              ...types.map((t) => ({ value: t.value, label: t.label })),
            ]}
          />
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load(page, changeType)}>
            刷新
          </Button>
        </div>

        {error ? <Alert type="error" showIcon title={error} /> : null}

        <Table<CreditRecordItem>
          rowKey="id"
          size="middle"
          tableLayout="fixed"
          loading={loading}
          dataSource={list}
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
              void load(next, changeType);
            },
          }}
          columns={[
            {
              title: "时间",
              dataIndex: "created_at",
              width: 158,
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
              width: 124,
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
              title: <span style={{ whiteSpace: "nowrap" }}>变动</span>,
              dataIndex: "change_credit",
              width: 78,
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
              title: <span style={{ whiteSpace: "nowrap" }}>余额</span>,
              dataIndex: "change_after",
              width: 86,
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
      </div>
    </Drawer>
  );
}
