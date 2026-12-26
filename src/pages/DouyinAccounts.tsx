import {
  CheckCircleOutlined,
  DeleteOutlined,
  EditOutlined,
  LoginOutlined,
  PlusOutlined,
  ReloadOutlined,
} from "@ant-design/icons";
import { App as AntApp, Button, Empty, Input, Modal, Popconfirm, Space, Table, Tag } from "antd";
import { useCallback, useEffect, useState } from "react";

import {
  douyinDeleteAccount,
  douyinListAccounts,
  douyinRenameAccount,
  douyinSaveAccount,
  isDesktop,
  liveOpenDouyinLogin,
  type DouyinAccount,
} from "../api";
import { errorText } from "../format";

function formatDateTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export default function DouyinAccounts({ active }: { active: boolean }) {
  const { message } = AntApp.useApp();

  const [accounts, setAccounts] = useState<DouyinAccount[]>([]);
  const [loading, setLoading] = useState(false);

  // 添加 / 重新登录弹窗
  const [loginModalOpen, setLoginModalOpen] = useState(false);
  const [loginTargetId, setLoginTargetId] = useState<string | undefined>(undefined);
  const [loginNickname, setLoginNickname] = useState("");
  const [windowOpened, setWindowOpened] = useState(false);
  const [saving, setSaving] = useState(false);

  // 修改备注弹窗
  const [renaming, setRenaming] = useState<DouyinAccount | null>(null);
  const [renameText, setRenameText] = useState("");
  const [renamingBusy, setRenamingBusy] = useState(false);

  const loadAccounts = useCallback(async () => {
    if (!isDesktop) return;
    setLoading(true);
    try {
      setAccounts(await douyinListAccounts());
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setLoading(false);
    }
  }, [message]);

  useEffect(() => {
    if (active) void loadAccounts();
  }, [active, loadAccounts]);

  const startAddAccount = () => {
    setLoginTargetId(undefined);
    setLoginNickname("");
    setWindowOpened(false);
    setLoginModalOpen(true);
  };

  const startReloginAccount = (acc: DouyinAccount) => {
    setLoginTargetId(acc.id);
    setLoginNickname(acc.nickname);
    setWindowOpened(false);
    setLoginModalOpen(true);
  };

  const handleOpenWindow = async () => {
    try {
      await liveOpenDouyinLogin();
      setWindowOpened(true);
    } catch (e) {
      message.error(errorText(e));
    }
  };

  const handleConfirmSave = async () => {
    setSaving(true);
    try {
      const saved = await douyinSaveAccount({
        accountId: loginTargetId,
        nickname: loginNickname.trim(),
      });
      message.success(`账号「${saved.nickname}」已保存`);
      setLoginModalOpen(false);
      await loadAccounts();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  const handleRename = async () => {
    if (!renaming) return;
    const trimmed = renameText.trim();
    if (!trimmed) {
      message.warning("请输入账号备注");
      return;
    }
    setRenamingBusy(true);
    try {
      await douyinRenameAccount(renaming.id, trimmed);
      message.success("备注已更新");
      setRenaming(null);
      await loadAccounts();
    } catch (e) {
      message.error(errorText(e));
    } finally {
      setRenamingBusy(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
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
          <h2 style={{ margin: 0, fontSize: 18, fontWeight: 700 }}>抖音账号管理</h2>
          <div style={{ fontSize: 12, opacity: 0.65, marginTop: 2 }}>
            管理用于直播监控的抖音账号，创建监控时可直接选择对应账号
          </div>
        </div>
        <Space>
          <Button icon={<ReloadOutlined />} onClick={() => void loadAccounts()} loading={loading}>
            刷新
          </Button>
          <Button type="primary" icon={<PlusOutlined />} onClick={startAddAccount}>
            添加抖音账号
          </Button>
        </Space>
      </div>

      <Table<DouyinAccount>
        rowKey="id"
        loading={loading}
        dataSource={accounts}
        pagination={{ pageSize: 20, hideOnSinglePage: true }}
        locale={{
          emptyText: (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="还没有添加抖音账号，点击右上角「添加抖音账号」扫码登录"
            />
          ),
        }}
        columns={[
          {
            title: "账号备注",
            dataIndex: "nickname",
            render: (name: string) => <span style={{ fontWeight: 600 }}>{name}</span>,
          },
          {
            title: "状态",
            dataIndex: "status",
            width: 120,
            render: (st: string) =>
              st === "active" ? (
                <Tag color="success" icon={<CheckCircleOutlined />}>
                  已登录
                </Tag>
              ) : (
                <Tag color="warning">需重新登录</Tag>
              ),
          },
          {
            title: "更新时间",
            dataIndex: "updatedAt",
            width: 180,
            render: (ms: number) => (
              <span className="tabular-nums" style={{ fontSize: 12, opacity: 0.7 }}>
                {formatDateTime(ms)}
              </span>
            ),
          },
          {
            title: "操作",
            key: "actions",
            width: 240,
            render: (_, acc) => (
              <Space size={6}>
                <Button
                  size="small"
                  icon={<LoginOutlined />}
                  onClick={() => startReloginAccount(acc)}
                >
                  重新登录
                </Button>
                <Button
                  size="small"
                  icon={<EditOutlined />}
                  onClick={() => {
                    setRenaming(acc);
                    setRenameText(acc.nickname);
                  }}
                >
                  改备注
                </Button>
                <Popconfirm
                  title={`删除账号「${acc.nickname}」？`}
                  description="已绑定该账号的直播间将取消绑定，不会删除直播间本身。"
                  okText="删除"
                  cancelText="取消"
                  onConfirm={() =>
                    void douyinDeleteAccount(acc.id).then(() => {
                      message.success("已删除账号");
                      void loadAccounts();
                    })
                  }
                >
                  <Button size="small" danger icon={<DeleteOutlined />} />
                </Popconfirm>
              </Space>
            ),
          },
        ]}
      />

      {/* 添加 / 重新登录引导弹窗 */}
      <Modal
        title={loginTargetId ? "重新登录抖音账号" : "添加抖音账号"}
        open={loginModalOpen}
        onCancel={() => setLoginModalOpen(false)}
        footer={
          <Space>
            <Button onClick={() => setLoginModalOpen(false)}>取消</Button>
            <Button type="primary" loading={saving} onClick={() => void handleConfirmSave()}>
              已完成登录，保存账号
            </Button>
          </Space>
        }
        width={460}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 14, paddingTop: 8 }}>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>账号备注</div>
            <Input
              value={loginNickname}
              onChange={(e) => setLoginNickname(e.target.value)}
              placeholder="如：运营号 1、小号 A（留空自动命名）"
              maxLength={32}
            />
          </div>
          <div
            style={{
              padding: "12px 14px",
              borderRadius: 10,
              border: "1px solid var(--dm-border, rgba(148,163,184,0.22))",
              background: "var(--dm-surface, rgba(148,163,184,0.06))",
              display: "flex",
              flexDirection: "column",
              gap: 10,
            }}
          >
            <div style={{ fontSize: 13, fontWeight: 600 }}>操作步骤</div>
            <div style={{ fontSize: 12, opacity: 0.78, lineHeight: 1.7 }}>
              1. 点击下方按钮打开抖音官方登录页，使用抖音 App 扫码登录；
              <br />
              2. 登录成功后回到这里，点击右下角「已完成登录，保存账号」。
            </div>
            <div>
              <Button
                type={windowOpened ? "default" : "primary"}
                icon={<LoginOutlined />}
                onClick={() => void handleOpenWindow()}
              >
                {windowOpened ? "重新打开登录窗口" : "打开抖音登录窗口"}
              </Button>
            </div>
          </div>
        </div>
      </Modal>

      {/* 修改备注弹窗 */}
      <Modal
        title="修改账号备注"
        open={Boolean(renaming)}
        onCancel={() => setRenaming(null)}
        onOk={() => void handleRename()}
        okText="保存"
        confirmLoading={renamingBusy}
        width={400}
      >
        <div style={{ paddingTop: 8 }}>
          <Input
            value={renameText}
            onChange={(e) => setRenameText(e.target.value)}
            onPressEnter={() => void handleRename()}
            placeholder="输入新的账号备注"
            maxLength={32}
          />
        </div>
      </Modal>
    </div>
  );
}
