import { DownOutlined, LoadingOutlined, UpOutlined } from "@ant-design/icons";
import { useEffect, useRef, useState } from "react";

import type { CatalogGenre } from "../../api";

function genreLabel(item: CatalogGenre): string {
  if (!isOpaqueGenreID(item.label)) return item.label;
  return decodeOpaqueGenreID(item.label) ?? decodeOpaqueGenreID(item.slug) ?? item.label;
}

function isOpaqueGenreID(value: string): boolean {
  return decodeOpaqueGenreID(value) !== null;
}

// Decode opaque "<id>-<utf8-hex>" genre slugs into readable labels when display labels are omitted.
function decodeOpaqueGenreID(value: string): string | null {
  const matched = /^(\d+)-([0-9a-fA-F]+)$/.exec(value.trim());
  if (!matched || matched[2].length < 2 || matched[2].length % 2 !== 0) return null;
  const bytes = new Uint8Array(matched[2].length / 2);
  for (let index = 0; index < bytes.length; index += 1) {
    const byte = Number.parseInt(matched[2].slice(index * 2, index * 2 + 2), 16);
    if (Number.isNaN(byte)) return null;
    bytes[index] = byte;
  }
  let text = "";
  try {
    text = new TextDecoder("utf-8", { fatal: true }).decode(bytes).trim();
  } catch {
    return null;
  }
  if (!text || !/[^\u0000-\u007f]/.test(text)) return null;
  return text;
}

export default function GenreStrip({
  genres,
  value,
  source,
  category,
  busy,
  onChange,
}: {
  genres: CatalogGenre[];
  value: string;
  source: string;
  category: string;
  busy: boolean;
  onChange: (slug: string) => void;
}) {
  const listRef = useRef<HTMLDivElement>(null);
  const [expanded, setExpanded] = useState(false);
  const [canExpand, setCanExpand] = useState(false);

  useEffect(() => {
    setExpanded(false);
  }, [source, category]);

  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    const measure = () => setCanExpand(el.scrollHeight > 34);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [genres]);

  return (
    <div className="dm-genre-row">
      <div
        ref={listRef}
        className={`dm-genre-row-list${expanded ? "" : " is-collapsed"}`}
        role="group"
        aria-label="题材筛选"
      >
        <button
          type="button"
          className={`dm-pill-btn${value === "" ? " is-active" : ""}`}
          onClick={() => onChange("")}
        >
          {busy && value === "" ? <LoadingOutlined spin /> : null}
          全部题材
        </button>
        {genres.map((item) => (
          <button
            key={item.slug}
            type="button"
            className={`dm-pill-btn${value === item.slug ? " is-active" : ""}`}
            onClick={() => onChange(item.slug)}
          >
            {busy && value === item.slug ? <LoadingOutlined spin /> : null}
            {genreLabel(item)}
          </button>
        ))}
      </div>
      {canExpand || expanded ? (
        <button
          type="button"
          className="dm-genre-expand"
          aria-expanded={expanded}
          onClick={() => setExpanded((prev) => !prev)}
        >
          <span>{expanded ? "收起" : "展开全部"}</span>
          {expanded ? <UpOutlined /> : <DownOutlined />}
        </button>
      ) : null}
    </div>
  );
}
