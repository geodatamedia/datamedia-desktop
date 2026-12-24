import { ArrowRightOutlined, SearchOutlined } from "@ant-design/icons";
import { Alert, Button, Empty, Flex, Input, Segmented, Spin, type InputRef } from "antd";
import { useEffect, useRef, useState } from "react";

import {
  isAuthError,
  listHotKeywords,
  listPlatforms,
  searchWorks,
  workDetail,
  type DownloadRow,
  type Page,
  type PlatformInfo,
  type WorkDetail,
  type WorkHit,
} from "../api";
import { errorText } from "../format";
import Poster from "../Poster";
import { trackEvent } from "../telemetry";
import WorkDrawer from "./WorkDrawer";

export default function SearchDownload({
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
  const [hotKeywords, setHotKeywords] = useState<string[]>([]);
  const [platform, setPlatform] = useState("");
  const [loadingSources, setLoadingSources] = useState(true);
  const [sourceError, setSourceError] = useState<string | null>(null);
  const [keyword, setKeyword] = useState("");
  const [hits, setHits] = useState<WorkHit[]>([]);
  const [detail, setDetail] = useState<WorkDetail | null>(null);
  const [detailError, setDetailError] = useState<string | null>(null);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const searchInputRef = useRef<InputRef>(null);

  const drawerOpen =
    active &&
    (detail !== null ||
      detailError !== null ||
      (busy !== null && hits.some((hit) => hit.id === busy) && detail === null));

  const loadSources = () => {
    setLoadingSources(true);
    setSourceError(null);
    void listPlatforms()
      .then((items) => {
        const searchable = items.filter((item) => item.searchable !== false);
        setPlatforms(searchable);
        if (searchable.length) {
          setPlatform((prev) =>
            prev && searchable.some((i) => i.id === prev) ? prev : searchable[0].id,
          );
        } else {
          setSourceError("暂无可用检索片源");
        }
      })
      .catch((reason) => {
        if (isAuthError(reason)) {
          setSourceError("登录后即可加载检索片源");
        } else {
          setSourceError(errorText(reason));
        }
      })
      .finally(() => setLoadingSources(false));
  };

  useEffect(() => {
    loadSources();
    void listHotKeywords()
      .then((items) => setHotKeywords(Array.isArray(items) ? items.map((item) => item.trim()).filter(Boolean) : []))
      .catch(() => setHotKeywords([]));
  }, [authRevision]);

  async function executeSearch(query: string) {
    if (!platform) return;
    setSearchError(null);
    setDetail(null);
    setDetailError(null);
    setBusy("search");
    try {
      const page = await searchWorks(platform, query, 1);
      const results = Array.isArray(page.results) ? page.results : [];
      setHits(results);
      trackEvent("drama_search", {
        eventType: "action",
        page: "search",
        target: "search.submit",
        label: query,
        props: { platform, keyword: query, resultCount: results.length },
      });
      if (!results.length) setSearchError("没有找到匹配的作品，试试换个关键词或切换其他片源");
    } catch (reason) {
      setHits([]);
      if (isAuthError(reason)) {
        onRequireLogin("登录后即可搜索云端片源", () => void executeSearch(query));
      } else {
        setSearchError(errorText(reason));
      }
    } finally {
      setBusy(null);
    }
  }

  async function runSearch() {
    const query = keyword.trim();
    if (!query || !platform || busy !== null) return;
    await executeSearch(query);
  }

  async function openDetail(hit: WorkHit) {
    trackEvent("drama_open", {
      eventType: "action",
      page: "search",
      target: "search.result_card",
      label: hit.title,
      props: { platform: hit.platform, workId: hit.id, title: hit.title, source: "search" },
    });
    setSearchError(null);
    setDetail(null);
    setDetailError(null);
    setBusy(hit.id);
    try {
      setDetail(await workDetail(hit.platform, hit.id));
    } catch (reason) {
      if (isAuthError(reason)) {
        onRequireLogin("登录后即可查看短剧分集与下载", () => void openDetail(hit));
      } else {
        setDetailError(errorText(reason));
      }
    } finally {
      setBusy(null);
    }
  }

  function selectPlatform(id: string) {
    setPlatform(id);
    searchInputRef.current?.focus();
  }

  const platformLabel = platforms.find((p) => p.id === platform)?.label ?? (platform || "云端片源");

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">片源搜索</h1>
        </div>
        <Button type="link" icon={<ArrowRightOutlined />} iconPlacement="end" onClick={() => onNavigate("feed")}>
          去片源推荐看看
        </Button>
      </div>

      {loadingSources ? (
        <div className="dm-card">
          <Flex vertical align="center" gap={12} style={{ padding: "40px 16px" }}>
            <Spin />
            <span style={{ fontSize: 13, color: "var(--dm-text-secondary)" }}>正在加载云端数据源…</span>
          </Flex>
        </div>
      ) : sourceError ? (
        <div className="dm-card">
          <Empty description={sourceError} style={{ padding: "20px 0" }}>
            <Flex gap={10} justify="center">
              <Button type="primary" onClick={loadSources}>
                重新加载
              </Button>
              <Button onClick={() => onNavigate("link")}>分享链接解析</Button>
            </Flex>
          </Empty>
        </div>
      ) : (
        <div className="dm-card">
          <Flex vertical gap={14}>
            <Flex align="center" gap={10} wrap>
              <span style={{ fontSize: 13, fontWeight: 600, color: "var(--dm-text-secondary)" }}>片源平台</span>
              <Segmented
                value={platform}
                options={platforms.map((item) => ({ label: item.label, value: item.id }))}
                onChange={(value) => selectPlatform(String(value))}
              />
            </Flex>

            <Flex gap={10}>
              <Input
                ref={searchInputRef}
                size="large"
                allowClear
                prefix={<SearchOutlined style={{ color: "var(--dm-text-muted)" }} />}
                value={keyword}
                placeholder={`在 ${platformLabel} 中搜索剧名或关键词...`}
                onChange={(event) => setKeyword(event.target.value)}
                onPressEnter={() => void runSearch()}
              />
              <Button
                type="primary"
                size="large"
                loading={busy === "search"}
                disabled={busy !== null || !keyword.trim()}
                onClick={() => void runSearch()}
                style={{ minWidth: 96 }}
              >
                搜索
              </Button>
            </Flex>

            {hits.length === 0 && !searchError && hotKeywords.length > 0 ? (
              <div className="dm-search-suggest">
                <span className="dm-search-suggest-label">热门搜索</span>
                {hotKeywords.map((item) => (
                  <button
                    key={item}
                    type="button"
                    className="dm-pill-btn"
                    disabled={busy !== null}
                    onClick={() => {
                      setKeyword(item);
                      void executeSearch(item);
                    }}
                  >
                    {item}
                  </button>
                ))}
              </div>
            ) : null}
          </Flex>
        </div>
      )}

      {searchError ? <Alert type="warning" showIcon title={searchError} /> : null}

      {hits.length > 0 ? (
        <Flex vertical gap={12}>
          <div className="dm-section-head">
            <h3 className="dm-section-title">搜索结果</h3>
            <span className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-muted)" }}>
              共 {hits.length} 部匹配作品
            </span>
          </div>

          <div className="dm-poster-grid">
            {hits.map((hit) => (
              <button
                key={`${hit.platform}:${hit.id}`}
                type="button"
                className="dm-drama-card"
                disabled={busy !== null}
                onClick={() => void openDetail(hit)}
              >
                <div className="dm-drama-media">
                  <Poster src={hit.cover} alt={hit.title} fluid />
                  <div className="dm-drama-media-scrim" aria-hidden="true" />
                  <div className="dm-drama-media-meta">
                    <span className="tabular-nums">
                      {hit.episodeCount ? `${hit.episodeCount} 集` : "集数未知"}
                    </span>
                  </div>
                  <div className="dm-drama-hover-cta" aria-hidden="true">
                    <span className="dm-drama-hover-pill">查看分集</span>
                  </div>
                </div>
                <div className="dm-drama-body">
                  <div className="dm-drama-title">{hit.title}</div>
                  <div className="dm-drama-sub">{hit.description || "点击查看详情与分集"}</div>
                </div>
              </button>
            ))}
          </div>
        </Flex>
      ) : null}

      <WorkDrawer
        open={drawerOpen}
        work={detail}
        loading={busy !== null && detail === null && !detailError && hits.some((hit) => hit.id === busy)}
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
