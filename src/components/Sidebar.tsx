import {
  DownloadOutlined,
  FileTextOutlined,
  FireOutlined,
  LinkOutlined,
  LogoutOutlined,
  MoonOutlined,
  RadarChartOutlined,
  ScissorOutlined,
  SearchOutlined,
  SettingOutlined,
  SunOutlined,
  SwapOutlined,
  TeamOutlined,
  UserOutlined,
  VideoCameraOutlined,
} from "@ant-design/icons";
import { Dropdown } from "antd";
import type { ReactNode } from "react";

import type { Page, UserProfile } from "../api";
import brandLogoUrl from "../assets/brand-logo.png";
import { formatSpeed } from "../format";
import type { ThemeMode } from "../theme";

interface NavItem {
  key: Page;
  label: string;
  icon: ReactNode;
}

const DISCOVER_ITEMS: NavItem[] = [
  { key: "link", label: "链接解析", icon: <LinkOutlined /> },
  { key: "feed", label: "热播推荐", icon: <FireOutlined /> },
  { key: "search", label: "片源搜索", icon: <SearchOutlined /> },
];

const DOUYIN_ITEMS: NavItem[] = [
  { key: "live", label: "直播监控", icon: <RadarChartOutlined /> },
  { key: "douyin-accounts", label: "抖音账号", icon: <TeamOutlined /> },
];

const SHOW_MEDIA_TOOL_MENUS: boolean = false;

const MEDIA_TOOL_ITEMS: NavItem[] = [
  { key: "media-parse", label: "视频解析下载", icon: <VideoCameraOutlined /> },
  { key: "media-transcribe", label: "音视频转文本", icon: <FileTextOutlined /> },
  { key: "media-local", label: "本地转音频 / GIF", icon: <ScissorOutlined /> },
];

const CONTENT_TOOL_ITEMS: NavItem[] = [
  { key: "transcribe", label: "转文本", icon: <FileTextOutlined /> },
];

const MANAGE_ITEMS: NavItem[] = [
  { key: "list", label: "下载列表", icon: <DownloadOutlined /> },
  { key: "profile", label: "个人中心", icon: <UserOutlined /> },
  { key: "settings", label: "设置", icon: <SettingOutlined /> },
];

function BrandLogo() {
  return (
    <div
      className="dm-brand-wordmark"
      aria-label="DataMedia"
      style={{ display: "inline-flex", flexDirection: "column", alignItems: "flex-start", gap: 4, minWidth: 0 }}
    >
      <img
        src={brandLogoUrl}
        alt="DataMedia"
        draggable={false}
        style={{
          display: "block",
          height: 22,
          width: "auto",
          maxWidth: 156,
          objectFit: "contain",
        }}
      />
      <span className="dm-brand-caption">WORKSPACE</span>
    </div>
  );
}

export default function Sidebar({
  page,
  hasUpdate,
  activeCount,
  totalSpeed,
  themeMode,
  authed,
  account,
  profile,
  onNavigate,
  onToggleTheme,
  onOpenLogin,
  onOpenCreditHistory,
  onLogout,
}: {
  page: Page;
  hasUpdate: boolean;
  activeCount: number;
  totalSpeed: number;
  themeMode: ThemeMode;
  authed: boolean;
  account: string;
  profile: UserProfile | null;
  onNavigate: (next: Page) => void;
  onToggleTheme: () => void;
  onOpenLogin: () => void;
  onOpenCreditHistory: () => void;
  onLogout: () => void;
}) {
  function renderNavGroup(title: string, groupItems: NavItem[]) {
    return (
      <div>
        <div className="dm-nav-group-label">{title}</div>
        <div className="dm-nav-list">
          {groupItems.map((item) => {
            const isActive = page === item.key;
            return (
              <button
                key={item.key}
                type="button"
                data-track={`sidebar.nav.${item.key}`}
                className={`dm-nav-item${isActive ? " is-active" : ""}`}
                onClick={() => onNavigate(item.key)}
              >
                <span className="dm-nav-left">
                  <span className="dm-nav-icon" aria-hidden="true">
                    {item.icon}
                  </span>
                  <span>{item.label}</span>
                </span>
                {item.key === "list" && activeCount > 0 ? (
                  <span className="dm-nav-pill tabular-nums">{activeCount}</span>
                ) : item.key === "settings" && hasUpdate ? (
                  <span className="dm-update-dot" aria-hidden="true" />
                ) : null}
              </button>
            );
          })}
        </div>
      </div>
    );
  }

  const displayName = profile?.user.phone || profile?.user.username || account || "已登录";

  return (
    <aside className="dm-sidebar">
      <div className="dm-brand">
        <BrandLogo />
      </div>

      <nav className="dm-sidebar-nav" aria-label="主导航">
        {renderNavGroup("短剧助手", DISCOVER_ITEMS)}
        {renderNavGroup("直播助手", DOUYIN_ITEMS)}
        {renderNavGroup("内容工具", CONTENT_TOOL_ITEMS)}
        {SHOW_MEDIA_TOOL_MENUS ? renderNavGroup("音视频工具", MEDIA_TOOL_ITEMS) : null}
        {renderNavGroup("传输与系统", MANAGE_ITEMS)}
      </nav>

      <div className="dm-sidebar-footer">
        {activeCount > 0 ? (
          <button type="button" data-track="sidebar.transfer_pill" className="dm-transfer-pill" onClick={() => onNavigate("list")}>
            <span style={{ display: "inline-flex", alignItems: "center", gap: 7, fontWeight: 600 }}>
              <span className="dm-pulse-dot" />
              <span>{activeCount} 个任务下载中</span>
            </span>
            <span className="tabular-nums" style={{ color: "var(--dm-accent)", fontWeight: 600 }}>
              {formatSpeed(totalSpeed)}
            </span>
          </button>
        ) : null}

        {authed ? (
          <Dropdown
            trigger={["click"]}
            menu={{
              items: [
                ...(typeof profile?.credits === "number"
                  ? [
                      {
                        key: "credits",
                        disabled: true,
                        label: (
                          <span className="tabular-nums" style={{ fontSize: 12, color: "var(--dm-text-secondary)" }}>
                            可用积分：<strong style={{ color: "var(--dm-text)" }}>{profile.credits.toLocaleString("zh-CN")}</strong>
                          </span>
                        ),
                      },
                      { type: "divider" as const },
                    ]
                  : []),
                {
                  key: "profile",
                  icon: <UserOutlined />,
                  label: "个人中心",
                  onClick: () => onNavigate("profile"),
                },
                {
                  key: "credit-history",
                  icon: <FileTextOutlined />,
                  label: "积分流水",
                  onClick: onOpenCreditHistory,
                },
                {
                  key: "switch",
                  icon: <SwapOutlined />,
                  label: "切换账号",
                  onClick: onOpenLogin,
                },
                {
                  key: "logout",
                  icon: <LogoutOutlined />,
                  label: "退出登录",
                  danger: true,
                  onClick: onLogout,
                },
              ],
            }}
          >
            <button type="button" data-track="sidebar.account" className="dm-account-card" aria-label="账号管理">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                <span className="dm-account-avatar">
                  {displayName.slice(0, 1).toUpperCase()}
                </span>
                <span
                  style={{
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                    fontWeight: 600,
                  }}
                >
                  {displayName}
                </span>
              </span>
              <span className={`dm-account-pill${profile?.membership.is_vip ? " is-vip" : ""}`}>
                {profile?.membership.is_vip
                  ? profile.membership.level >= 4
                    ? "SVIP"
                    : "VIP"
                  : "已登录"}
              </span>
            </button>
          </Dropdown>
        ) : (
          <button type="button" data-track="sidebar.login" className="dm-account-card" onClick={onOpenLogin}>
            <span style={{ display: "inline-flex", alignItems: "center", gap: 8, color: "var(--dm-text-secondary)", minWidth: 0 }}>
              <span className="dm-account-avatar is-guest">
                <UserOutlined />
              </span>
              <span style={{ fontWeight: 500 }}>未登录账号</span>
            </span>
            <span className="dm-account-pill is-action">登录</span>
          </button>
        )}

        <div className="dm-theme-segment" role="group" aria-label="外观主题">
          <button
            type="button"
            data-track="sidebar.theme.light"
            className={`dm-theme-opt${themeMode === "light" ? " is-active" : ""}`}
            aria-pressed={themeMode === "light"}
            onClick={() => {
              if (themeMode !== "light") onToggleTheme();
            }}
          >
            <SunOutlined />
            <span>浅色</span>
          </button>
          <button
            type="button"
            data-track="sidebar.theme.dark"
            className={`dm-theme-opt${themeMode === "dark" ? " is-active" : ""}`}
            aria-pressed={themeMode === "dark"}
            onClick={() => {
              if (themeMode !== "dark") onToggleTheme();
            }}
          >
            <MoonOutlined />
            <span>深色</span>
          </button>
        </div>
      </div>
    </aside>
  );
}
