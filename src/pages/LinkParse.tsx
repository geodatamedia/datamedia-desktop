import { ArrowRightOutlined, CloudDownloadOutlined, LinkOutlined, PlayCircleOutlined } from "@ant-design/icons";
import { Alert, Button, Empty, Flex, Input, Segmented, Typography } from "antd";
import { useCallback, useEffect, useRef, useState } from "react";

import {
  browseCatalog,
  isAuthError,
  isServerConfigured,
  listPlatforms,
  parseSourceUrl,
  workDetail,
  type CatalogHit,
  type DownloadRow,
  type Page,
  type PlatformInfo,
  type WorkDetail,
} from "../api";
import DramaCard from "../components/DramaCard";
import { errorText } from "../format";
import Poster from "../Poster";
import { trackEvent } from "../telemetry";
import WorkDrawer from "./WorkDrawer";

const TRENDING_LIMIT = 15;

function looksLikeLinkOrId(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return true;
  if (/https?:\/\//i.test(trimmed)) return true;
  if (/[a-z0-9-]+\.[a-z]{2,}\//i.test(trimmed)) return true;
  if (/^[a-z][a-z0-9_-]*:[a-z0-9_-]{3,}$/i.test(trimmed)) return true;
  if (/\b\d{6,30}\b/.test(trimmed)) return true;
  return false;
}

export default function LinkParse({
  active,
  authRevision,
  rows,
  onNavigate,
  onStarted,
  onRequireLogin,
}: {
  active: boolean;
  authed: boolean;
  authRevision: number;
  rows: DownloadRow[];
  onNavigate: (page: Page) => void;
  onStarted: (row: DownloadRow) => void;
  onRequireLogin: (reason?: string, afterLogin?: () => void) => void;
}) {
  const [platforms, setPlatforms] = useState<PlatformInfo[]>([]);
  const [shareUrl, setShareUrl] = useState("");
  const [parsedWork, setParsedWork] = useState<WorkDetail | null>(null);
  const [detail, setDetail] = useState<WorkDetail | null>(null);
  const [detailError, setDetailError] = useState<string | null>(null);
  const [linkError, setLinkError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  // Trending feed state (shown below the parser when no work is currently parsed)
  const [trendingPlatform, setTrendingPlatform] = useState("");
  const [trendingItems, setTrendingItems] = useState<CatalogHit[]>([]);
  const [trendingLoading, setTrendingLoading] = useState(true);
  const [trendingError, setTrendingError] = useState<string | null>(null);
  const [reloadTick, setReloadTick] = useState(0);
  const trendingCacheRef = useRef<Record<string, CatalogHit[]>>({});
  const trendingRequestRef = useRef(0);

  const drawerOpen =
    active && (detail !== null || detailError !== null || (busy !== null && busy !== "parseLink" && detail === null));

  const loadTrending = useCallback(
    async (platformInfo: PlatformInfo, force = false) => {
      const cached = trendingCacheRef.current[platformInfo.id];
      if (!force && cached) {
        setTrendingItems(cached);
        setTrendingError(null);
        setTrendingLoading(false);
        return;
      }

      const reqId = ++trendingRequestRef.current;
      const defaultCat =
        platformInfo.defaultCategory ||
        platformInfo.categories?.[0]?.slug ||
        (platformInfo.ranked ? "hot-drama" : "list");

      setTrendingLoading(true);
      setTrendingError(null);
      try {
        const res = await browseCatalog(platformInfo.id, defaultCat, "", 1, !force);
        if (reqId !== trendingRequestRef.current) return;
        const hits = (Array.isArray(res.results) ? res.results : []).slice(0, TRENDING_LIMIT);
        trendingCacheRef.current[platformInfo.id] = hits;
        setTrendingItems(hits);
      } catch (reason) {
        if (reqId !== trendingRequestRef.current) return;
        if (isAuthError(reason)) {
          setTrendingError(null);
          setTrendingItems([]);
        } else {
          setTrendingError(errorText(reason));
          setTrendingItems([]);
        }
      } finally {
        if (reqId === trendingRequestRef.current) {
          setTrendingLoading(false);
        }
      }
    },
    [],
  );

  useEffect(() => {
    let cancelled = false;
    trendingCacheRef.current = {};

    async function init() {
      const configured = await isServerConfigured().catch(() => false);
      if (cancelled) return;
      if (!configured) {
        setTrendingLoading(false);
        return;
      }
      try {
        const items = await listPlatforms();
        if (cancelled) return;
        setPlatforms(items);
        if (items.length > 0) {
          setTrendingPlatform(items[0].id);
          await loadTrending(items[0]);
        } else {
          setTrendingLoading(false);
        }
      } catch (reason) {
        if (cancelled) return;
        if (!isAuthError(reason)) {
          setTrendingError(errorText(reason));
        }
        setTrendingLoading(false);
      }
    }

    void init();
    return () => {
      cancelled = true;
    };
  }, [authRevision, reloadTick, loadTrending]);

  async function runParseLink() {
    const raw = shareUrl.trim();
    if (!raw || busy !== null) return;
    setLinkError(null);
    setDetailError(null);
    setParsedWork(null);
    setBusy("parseLink");

    try {
      const configured = await isServerConfigured();
      if (!configured) {
        throw new Error("未配置云端服务，无法解析分享链接");
      }
      const ref = await parseSourceUrl(raw);
      const work = await workDetail(ref.platform, ref.id);
      setParsedWork(work);
      setDetail(work);
      trackEvent("drama_parse_link", {
        eventType: "action",
        page: "link",
        target: "link.parse",
        label: work.title,
        props: {
          platform: work.platform,
          workId: work.id,
          title: work.title,
          episodeCount: work.episodes.length,
        },
      });
    } catch (reason) {
      if (isAuthError(reason)) {
        onRequireLogin("登录后即可解析短剧分享链接", () => void runParseLink());
      } else {
        setLinkError(errorText(reason));
      }
    } finally {
      setBusy(null);
    }
  }

  async function openTrendingWork(target: CatalogHit) {
    trackEvent("drama_open", {
      eventType: "action",
      page: "link",
      target: "link.trending_card",
      label: target.title,
      props: { platform: target.platform, workId: target.id, title: target.title, source: "link_trending" },
    });
    setDetail(null);
    setDetailError(null);
    setBusy(target.id);
    try {
      setDetail(await workDetail(target.platform, target.id));
    } catch (reason) {
      setDetail(null);
      if (isAuthError(reason)) {
        onRequireLogin("登录后即可查看短剧分集与下载", () => void openTrendingWork(target));
      } else {
        setDetailError(errorText(reason));
      }
    } finally {
      setBusy(null);
    }
  }

  const trimmedInput = shareUrl.trim();
  const maybeKeyword = trimmedInput.length > 0 && !looksLikeLinkOrId(trimmedInput);
  const currentTrendingPlatformInfo =
    platforms.find((p) => p.id === trendingPlatform) ?? platforms[0];

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">链接解析</h1>
          <p className="dm-page-subtitle">粘贴短剧分享链接或作品 ID，解析后直接选集下载。</p>
        </div>
      </div>

      <div className="dm-card">
        <Flex vertical gap={12}>
          <Flex gap={10}>
            <Input
              size="large"
              allowClear
              prefix={<LinkOutlined style={{ color: "var(--dm-text-muted)" }} />}
              value={shareUrl}
              placeholder="粘贴短剧分享链接或作品 ID"
              spellCheck={false}
              onChange={(event) => {
                setShareUrl(event.target.value);
                if (linkError) setLinkError(null);
              }}
              onPressEnter={() => void runParseLink()}
            />
            {parsedWork || shareUrl ? (
              <Button
                size="large"
                disabled={busy === "parseLink"}
                onClick={() => {
                  setShareUrl("");
                  setParsedWork(null);
                  setLinkError(null);
                }}
              >
                清空重置
              </Button>
            ) : null}
            <Button
              type="primary"
              size="large"
              icon={<CloudDownloadOutlined />}
              loading={busy === "parseLink"}
              disabled={busy !== null || !trimmedInput}
              onClick={() => void runParseLink()}
              style={{ minWidth: 112 }}
            >
              解析链接
            </Button>
          </Flex>

          {maybeKeyword ? (
            <Flex align="center" gap={8} wrap>
              <span className="dm-link-hint" style={{ margin: 0 }}>
                看起来像剧名或关键词？
              </span>
              <Button size="small" onClick={() => onNavigate("search")}>
                去片源搜索
              </Button>
            </Flex>
          ) : (
            <p className="dm-link-hint">
              支持直接粘贴分享文案、详情页链接或作品 ID
              {platforms.length > 0 ? `（支持 ${platforms.map((item) => item.label).join("、")}）` : ""}
            </p>
          )}
        </Flex>
      </div>

      {linkError ? (
        <Alert
          type="error"
          showIcon
          title={linkError}
          action={
            maybeKeyword ? (
              <Button size="small" onClick={() => onNavigate("search")}>
                改用片源搜索
              </Button>
            ) : undefined
          }
        />
      ) : null}

      {parsedWork ? (
        <div className="dm-card">
          <Flex gap={18} align="center" wrap>
            <Poster src={parsedWork.cover} alt={parsedWork.title} width={96} height={134} shadow radius={12} />
            <Flex vertical gap={8} style={{ flex: 1, minWidth: 220 }}>
              <div className="dm-badge-row">
                <span className="dm-chip is-accent">
                  {platforms.find((p) => p.id === parsedWork.platform)?.label ?? parsedWork.platform}
                </span>
                <span className="dm-chip tabular-nums">共 {parsedWork.episodes.length} 集</span>
              </div>
              <div
                style={{
                  fontFamily: "var(--dm-font-display)",
                  fontSize: 18,
                  fontWeight: 600,
                  letterSpacing: "-0.02em",
                  color: "var(--dm-text)",
                }}
              >
                {parsedWork.title}
              </div>
              {parsedWork.description ? (
                <Typography.Paragraph type="secondary" ellipsis={{ rows: 2 }} style={{ margin: 0, fontSize: 13 }}>
                  {parsedWork.description}
                </Typography.Paragraph>
              ) : null}
              <Flex gap={8} wrap>
                <Button
                  type="primary"
                  icon={<PlayCircleOutlined />}
                  onClick={() => {
                    setDetailError(null);
                    setDetail(parsedWork);
                  }}
                >
                  选择分集下载
                </Button>
                <Button
                  onClick={() => {
                    setParsedWork(null);
                    setShareUrl("");
                    setLinkError(null);
                  }}
                >
                  返回热门短剧
                </Button>
              </Flex>
            </Flex>
          </Flex>
        </div>
      ) : (
        <Flex vertical gap={14}>
          <div className="dm-section-head" style={{ flexWrap: "wrap", gap: 10 }}>
            <h2 className="dm-section-title" style={{ margin: 0 }}>
              热门短剧
            </h2>
            <Flex align="center" gap={10} wrap>
              {platforms.length > 1 ? (
                <Segmented
                  size="small"
                  aria-label="切换热门短剧平台"
                  value={trendingPlatform}
                  options={platforms.map((item) => ({ value: item.id, label: item.label }))}
                  onChange={(value) => {
                    const next = platforms.find((item) => item.id === String(value));
                    if (!next) return;
                    setTrendingPlatform(next.id);
                    void loadTrending(next);
                  }}
                />
              ) : null}
              <Button
                type="link"
                size="small"
                style={{ paddingInline: 4 }}
                onClick={() => onNavigate("feed")}
              >
                查看全部榜单 <ArrowRightOutlined />
              </Button>
            </Flex>
          </div>

          {trendingLoading ? (
            <div className="dm-poster-grid" aria-busy="true" aria-label="正在加载热门短剧">
              {Array.from({ length: 10 }, (_, idx) => (
                <div key={idx} className="dm-drama-card-skeleton" aria-hidden="true">
                  <div className="dm-skeleton-block dm-skeleton-cover" />
                  <div className="dm-skeleton-copy">
                    <div className="dm-skeleton-block dm-skeleton-title" />
                    <div className="dm-skeleton-block dm-skeleton-line" style={{ width: "58%", height: 12 }} />
                  </div>
                </div>
              ))}
            </div>
          ) : trendingError ? (
            <div className="dm-card">
              <Empty description={trendingError} style={{ padding: "18px 0" }}>
                <Flex gap={10} justify="center" wrap>
                  <Button
                    type="primary"
                    onClick={() => {
                      if (currentTrendingPlatformInfo) {
                        void loadTrending(currentTrendingPlatformInfo, true);
                      } else {
                        setTrendingError(null);
                        setTrendingLoading(true);
                        setReloadTick((n) => n + 1);
                      }
                    }}
                  >
                    重新加载
                  </Button>
                </Flex>
              </Empty>
            </div>
          ) : trendingItems.length === 0 ? (
            <div className="dm-card">
              <Empty description="当前平台暂无热门短剧" style={{ padding: "18px 0" }}>
                <Button onClick={() => onNavigate("feed")}>前往热播推荐</Button>
              </Empty>
            </div>
          ) : (
            <div className="dm-poster-grid">
              {trendingItems.map((item, idx) => (
                <DramaCard
                  key={`${item.platform}:${item.id}:${idx}`}
                  item={item}
                  rankNum={item.rank > 0 ? item.rank : idx + 1}
                  isSelected={detail?.id === item.id && detail?.platform === item.platform}
                  disabled={busy !== null}
                  onClick={() => void openTrendingWork(item)}
                />
              ))}
            </div>
          )}
        </Flex>
      )}

      <WorkDrawer
        open={drawerOpen}
        work={detail}
        loading={busy !== null && busy !== "parseLink" && detail === null}
        error={detailError}
        rows={rows}
        onClose={() => {
          setDetail(null);
          setDetailError(null);
        }}
        onStarted={onStarted}
        onNavigate={onNavigate}
      />
    </Flex>
  );
}
