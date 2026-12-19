import { FireFilled, LeftOutlined, PlayCircleOutlined, RightOutlined } from "@ant-design/icons";
import { Button, Flex } from "antd";

import type { CatalogHit } from "../../api";
import { cleanCatalogTitle } from "../../components/DramaCard";
import Poster from "../../Poster";

export default function SpotlightHero({
  item,
  index,
  total,
  busyId,
  onOpenWork,
  onPrev,
  onNext,
}: {
  item: CatalogHit;
  index: number;
  total: number;
  busyId: string | null;
  onOpenWork: () => void;
  onPrev: () => void;
  onNext: () => void;
}) {
  const rank = item.rank > 0 ? item.rank : index + 1;
  const title = cleanCatalogTitle(item);
  const episodes = item.episodeLabel || (item.episodeCount > 0 ? `${item.episodeCount} 集` : "");
  const tags = Array.isArray(item.tags) ? item.tags : [];

  return (
    <section className="dm-spotlight" aria-label="精选推荐">
      {item.cover ? (
        <div className="dm-spotlight-backdrop" style={{ backgroundImage: `url(${item.cover})` }} aria-hidden="true" />
      ) : null}
      <div className="dm-spotlight-scrim" aria-hidden="true" />

      <div className="dm-spotlight-body">
        <div className="dm-spotlight-poster-wrap">
          <Poster src={item.cover} alt={title} width={156} height={218} shadow radius={12} />
          <span className={`dm-rank-badge${rank <= 3 ? ` rank-${rank}` : ""}`}>TOP {rank}</span>
        </div>

        <div className="dm-spotlight-info">
          <div className="dm-badge-row">
            <span className={`dm-chip${rank <= 3 ? " is-gold" : ""}`}>
              {item.rank > 0 ? `榜单第 ${item.rank} 名` : `片单第 ${index + 1} 部`}
            </span>
            {item.heat ? (
              <span className="dm-chip is-accent">
                <FireFilled />
                <span className="tabular-nums">{item.heat}</span>
              </span>
            ) : null}
            {episodes ? <span className="dm-chip tabular-nums">{episodes}</span> : null}
            {tags.slice(0, 4).map((tag) => (
              <span key={tag} className="dm-chip">
                {tag}
              </span>
            ))}
          </div>

          <h2 className="dm-spotlight-title">{title}</h2>
          <p className="dm-spotlight-desc">
            {item.description || "点击下方按钮查看完整分集列表，支持单集快速解析与高速下载。"}
          </p>

          <Flex align="center" justify="space-between" gap={12} wrap style={{ marginTop: 4 }}>
            <Button
              type="primary"
              size="large"
              icon={<PlayCircleOutlined />}
              loading={busyId === item.id}
              disabled={busyId !== null}
              onClick={onOpenWork}
            >
              查看分集
            </Button>

            <Flex align="center" gap={8}>
              <Button icon={<LeftOutlined />} disabled={index === 0 || busyId !== null} onClick={onPrev} aria-label="上一部">
                上一部
              </Button>
              <span
                className="tabular-nums"
                style={{ minWidth: 56, textAlign: "center", fontSize: 13, color: "var(--dm-text-secondary)", fontWeight: 500 }}
              >
                {index + 1} / {total}
              </span>
              <Button
                icon={<RightOutlined />}
                iconPlacement="end"
                disabled={index === total - 1 || busyId !== null}
                onClick={onNext}
                aria-label="下一部"
              >
                下一部
              </Button>
            </Flex>
          </Flex>
        </div>
      </div>
    </section>
  );
}
