import { LoadingOutlined, ReloadOutlined } from "@ant-design/icons";
import { Alert, Button, Empty, Flex, Segmented, Select } from "antd";
import { useEffect, useRef, useState } from "react";

import {
  browseCatalog,
  isAuthError,
  listPlatforms,
  workDetail,
  type CatalogGenre,
  type CatalogHit,
  type DownloadRow,
  type Page,
  type PlatformInfo,
  type WorkDetail,
} from "../api";
import DramaCard from "../components/DramaCard";
import { errorText } from "../format";
import { trackEvent } from "../telemetry";
import FeedSkeleton, { useDelayedLoading } from "./feed/FeedSkeleton";
import GenreStrip from "./feed/GenreStrip";
import SpotlightHero from "./feed/SpotlightHero";
import WorkDrawer from "./WorkDrawer";

type FeedLoad = "init" | "source" | "category" | "genre" | "refresh";

export default function Feed({
  active,
  authed,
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
  const [source, setSource] = useState("");
  const [category, setCategory] = useState("list");
  const [genres, setGenres] = useState<CatalogGenre[]>([]);
  const [genre, setGenre] = useState("");
  const [items, setItems] = useState<CatalogHit[]>([]);
  const [index, setIndex] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadingKind, setLoadingKind] = useState<FeedLoad | null>(null);
  const [detail, setDetail] = useState<WorkDetail | null>(null);
  const [detailError, setDetailError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const request = useRef(0);

  const selectedPlatform = platforms.find((item) => item.id === source);
  const ranked = selectedPlatform?.ranked ?? false;
  const categories = selectedPlatform?.categories ?? [];
  const selectedCategory = categories.find((item) => item.slug === category);
  const visibleGenres =
    selectedCategory?.kind === "ranking"
      ? []
      : genres.filter((item) => !categories.some((cat) => cat.slug === item.slug || cat.slug === item.label));
  const selected = items[index];
  const drawerOpen = active && (detail !== null || detailError !== null || (busy !== null && detail === null));
  const showInitialSkeleton = loading && items.length === 0 && !error;
  const showSwitchSkeleton = useDelayedLoading(loading && items.length > 0, 120);
  const showSkeleton = showInitialSkeleton || showSwitchSkeleton;
  const categoryBusy = loadingKind === "init" || loadingKind === "category";

  async function load(
    nextSource: string,
    nextCategory: string,
    nextRanked: boolean,
    nextGenre = "",
    kind: FeedLoad = "refresh",
  ) {
    if (!nextSource) return;
    const id = ++request.current;
    const hadItems = items.length > 0;
    setLoading(true);
    setLoadingKind(kind);
    setError(null);
    try {
      const page = await browseCatalog(nextSource, nextCategory || (nextRanked ? "hot-drama" : "list"), nextGenre, 1);
      if (id !== request.current) return;
      const results = Array.isArray(page.results) ? page.results : [];
      setItems(results);
      setGenres(Array.isArray(page.genres) ? page.genres : []);
      setIndex(0);
      if (!results.length) setError(nextRanked ? "这个榜单暂时没有作品" : "这个来源暂时没有作品");
    } catch (reason) {
      if (id !== request.current) return;
      if (isAuthError(reason)) {
        setError(null);
        onRequireLogin("登录后即可查看热播短剧榜单");
        return;
      }
      setError(hadItems ? `片单未更新：${errorText(reason)}` : errorText(reason));
    } finally {
      if (id === request.current) {
        setLoading(false);
        setLoadingKind(null);
      }
    }
  }

  async function initFeed() {
    setLoading(true);
    setError(null);
    try {
      const entries = await listPlatforms();
      setPlatforms(entries);
      if (!entries.length) {
        setError("服务端暂未返回可用片源。");
        setLoading(false);
        return;
      }
      const first = entries[0];
      const defaultCat = first.defaultCategory || first.categories?.[0]?.slug || "list";
      setSource(first.id);
      setCategory(defaultCat);
      await load(first.id, defaultCat, first.ranked, "", "init");
    } catch (reason) {
      if (isAuthError(reason)) {
        setError(null);
        onRequireLogin("登录后即可查看热播短剧榜单");
      } else {
        setError(errorText(reason));
      }
      setLoading(false);
    }
  }

  useEffect(() => {
    void initFeed();
  }, [authRevision]);

  function switchSource(next: string) {
    const info = platforms.find((item) => item.id === next);
    const nextRanked = info?.ranked ?? false;
    const nextCategory = info?.defaultCategory || info?.categories?.[0]?.slug || "list";
    setSource(next);
    setCategory(nextCategory);
    setGenre("");
    setGenres([]);
    trackEvent("feed_source_switch", {
      eventType: "action",
      page: "feed",
      target: "feed.source",
      label: info?.label || next,
      props: { platform: next, category: nextCategory },
    });
    void load(next, nextCategory, nextRanked, "", "source");
  }

  async function openWork(target: CatalogHit, targetIndex?: number) {
    if (typeof targetIndex === "number") setIndex(targetIndex);
    trackEvent("drama_open", {
      eventType: "action",
      page: "feed",
      target: "feed.drama_card",
      label: target.title,
      props: { platform: target.platform, workId: target.id, title: target.title, source: "feed" },
    });
    setDetail(null);
    setDetailError(null);
    setBusy(target.id);
    try {
      setDetail(await workDetail(target.platform, target.id));
    } catch (reason) {
      setDetail(null);
      if (isAuthError(reason)) {
        onRequireLogin("登录后即可查看短剧分集与下载", () => void openWork(target, targetIndex));
      } else {
        setDetailError(errorText(reason));
      }
    } finally {
      setBusy(null);
    }
  }

  return (
    <Flex vertical gap={20}>
      <div className="dm-page-header">
        <div>
          <h1 className="dm-page-title">片源推荐</h1>
          <p className="dm-page-subtitle">
            {ranked
              ? "自定义云端榜单数据源，点击任意海报即可查看分集并下载。"
              : "自定义云端片单数据源，点击海报即可选集下载。"}
          </p>
        </div>

        <Flex gap={10} align="center" wrap>
          {platforms.length > 0 ? (
            platforms.length <= 4 ? (
              <Segmented
                aria-label="推荐来源"
                value={source}
                options={platforms.map((item) => ({ value: item.id, label: item.label }))}
                onChange={(value) => switchSource(String(value))}
              />
            ) : (
              <Select
                aria-label="推荐来源"
                value={source}
                style={{ width: 150 }}
                options={platforms.map((item) => ({ value: item.id, label: item.label }))}
                onChange={switchSource}
              />
            )
          ) : null}
          <Button
            icon={<ReloadOutlined spin={loading && items.length > 0} />}
            disabled={loading && items.length === 0}
            onClick={() => (source ? void load(source, category, ranked, genre) : void initFeed())}
          >
            刷新
          </Button>
        </Flex>
      </div>

      {categories.length > 0 || genres.length > 0 ? (
        <Flex vertical gap={10}>
          {categories.length > 0 ? (
            <Flex align="center" justify="space-between" gap={12} wrap>
              <Segmented
                aria-label="选择推荐方式"
                value={category}
                options={categories.map((item) => ({
                  value: item.slug,
                  label:
                    categoryBusy && category === item.slug ? (
                      <span className="dm-tab-loading">
                        <LoadingOutlined spin />
                        <span>{item.label}</span>
                      </span>
                    ) : (
                      item.label
                    ),
                }))}
                onChange={(value) => {
                  const next = String(value);
                  const nextKind = categories.find((item) => item.slug === next)?.kind;
                  setCategory(next);
                  setGenre("");
                  if (nextKind === "ranking") setGenres([]);
                  void load(source, next, ranked, "", "category");
                }}
              />
              {items.length > 0 && !showSkeleton ? (
                <span className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-muted)" }}>
                  共 {items.length} 部作品
                </span>
              ) : null}
            </Flex>
          ) : null}

          {visibleGenres.length > 0 ? (
            <GenreStrip
              genres={visibleGenres}
              value={genre}
              source={source}
              category={category}
              busy={loadingKind === "genre"}
              onChange={(slug) => {
                setGenre(slug);
                void load(source, category, ranked, slug, "genre");
              }}
            />
          ) : null}
        </Flex>
      ) : null}

      {showSkeleton ? <FeedSkeleton /> : null}

      {!loading && error && items.length === 0 ? (
        <div className="dm-card">
          <Empty description={error} style={{ padding: "24px 0" }}>
            <Flex gap={10} justify="center" wrap>
              <Button type="primary" onClick={() => (source ? void load(source, category, ranked, genre) : void initFeed())}>
                重新加载
              </Button>
              <Button onClick={() => onNavigate("link")}>分享链接解析</Button>
              {!authed ? (
                <Button onClick={() => onRequireLogin("登录后查看热播推荐片单")}>登录账号</Button>
              ) : null}
            </Flex>
          </Empty>
        </div>
      ) : null}

      {!loading && !error && !authed && items.length === 0 ? (
        <div className="dm-card">
          <Empty description="登录后即可查看最新热播短剧榜单并一键批量下载" style={{ padding: "24px 0" }}>
            <Flex gap={10} justify="center">
              <Button type="primary" onClick={() => onRequireLogin("登录后查看热播推荐片单")}>
                立即登录 / 注册
              </Button>
            </Flex>
          </Empty>
        </div>
      ) : null}

      {error && items.length > 0 ? <Alert type="warning" showIcon title={error} /> : null}

      {!showSkeleton && selected ? (
        <>
          <SpotlightHero
            item={selected}
            index={index}
            total={items.length}
            busyId={busy}
            onOpenWork={() => void openWork(selected)}
            onPrev={() => setIndex(index - 1)}
            onNext={() => setIndex(index + 1)}
          />

          {items.length > 1 ? (
            <Flex vertical gap={12}>
              <div className="dm-section-head">
                <h3 className="dm-section-title">全部榜单</h3>
                <span style={{ fontSize: 12.5, color: "var(--dm-text-muted)" }}>点击卡片立即打开分集抽屉</span>
              </div>

              <div className="dm-poster-grid">
                {items.map((item, itemIndex) => (
                  <DramaCard
                    key={`${item.platform}:${item.id}:${itemIndex}`}
                    item={item}
                    rankNum={item.rank > 0 ? item.rank : itemIndex + 1}
                    isSelected={itemIndex === index}
                    disabled={busy !== null}
                    onClick={() => void openWork(item, itemIndex)}
                  />
                ))}
              </div>
            </Flex>
          ) : null}
        </>
      ) : null}

      <WorkDrawer
        open={drawerOpen}
        work={detail}
        loading={busy !== null && detail === null && !detailError}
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
