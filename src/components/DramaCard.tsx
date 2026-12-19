import { FireFilled } from "@ant-design/icons";

import type { CatalogHit } from "../api";
import Poster from "../Poster";

export function cleanCatalogTitle(item: CatalogHit): string {
  const title = (item.title || "").trim();
  if (item.rank <= 0) return title;
  const prefix = String(item.rank);
  if (!title.startsWith(prefix)) return title;
  const rest = title.slice(prefix.length).replace(/^[\s.、:：-]+/, "");
  if (!rest || /^\d/.test(rest)) return title;
  return rest;
}

export default function DramaCard({
  item,
  rankNum,
  isSelected,
  disabled,
  onClick,
}: {
  item: CatalogHit;
  rankNum: number;
  isSelected: boolean;
  disabled: boolean;
  onClick: () => void;
}) {
  const titleText = cleanCatalogTitle(item);
  const epText = item.episodeLabel || (item.episodeCount > 0 ? `${item.episodeCount}集` : "");
  const tags = Array.isArray(item.tags) ? item.tags : [];
  const subText = tags.length > 0 ? tags.slice(0, 3).join(" · ") : item.description || "公开片单";

  return (
    <button
      type="button"
      className={`dm-drama-card${isSelected ? " is-selected" : ""}`}
      disabled={disabled}
      onClick={onClick}
    >
      <div className="dm-drama-media">
        <Poster src={item.cover} alt={titleText} fluid />
        <span className={`dm-rank-badge${rankNum <= 3 ? ` rank-${rankNum}` : ""}`}>{rankNum}</span>
        <div className="dm-drama-media-scrim" aria-hidden="true" />
        <div className="dm-drama-media-meta">
          <span className="tabular-nums" style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
            {item.heat ? (
              <>
                <FireFilled style={{ color: "var(--dm-coral)", fontSize: 11 }} />
                {item.heat}
              </>
            ) : null}
          </span>
          {epText ? <span className="tabular-nums">{epText}</span> : null}
        </div>
        <div className="dm-drama-hover-cta" aria-hidden="true">
          <span className="dm-drama-hover-pill">查看分集</span>
        </div>
      </div>
      <div className="dm-drama-body">
        <div className="dm-drama-title">{titleText}</div>
        <div className="dm-drama-sub">{subText}</div>
      </div>
    </button>
  );
}
