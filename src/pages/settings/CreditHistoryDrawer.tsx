import { ReloadOutlined } from "@ant-design/icons";
import { Alert, Button, Drawer, Empty, Select, Space, Table, Tag } from "antd";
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
          size="small"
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
              width: 150,
              render: (v: string) => (
                <span className="tabular-nums" style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                  {v}
                </span>
              ),
            },
            {
              title: "类型",
              dataIndex: "change_type",
              width: 120,
              render: (v: string) => (
                <Tag style={{ margin: 0, fontSize: 11 }}>{typeLabelMap.get(v) || v}</Tag>
              ),
            },
            {
              title: "说明",
              dataIndex: "change_reason",
              render: (v: string) => <span style={{ fontSize: 12.5 }}>{v || "—"}</span>,
            },
            {
              title: "变动",
              dataIndex: "change_credit",
              width: 82,
              align: "right",
              render: (v: number) => (
                <span
                  className="tabular-nums"
                  style={{
                    fontWeight: 700,
                    color: v > 0 ? "var(--dm-success)" : v < 0 ? "var(--dm-danger)" : "var(--dm-text-secondary)",
                  }}
                >
                  {v > 0 ? `+${v}` : v}
                </span>
              ),
            },
            {
              title: "余额",
              dataIndex: "change_after",
              width: 84,
              align: "right",
              render: (v: number) => (
                <span className="tabular-nums" style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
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
