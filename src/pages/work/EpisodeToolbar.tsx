import { Button, Flex, InputNumber } from "antd";

import type { EpisodeChunk } from "./episodeUtils";

export default function EpisodeToolbar({
  chunks,
  safeChunkIndex,
  selectedIds,
  unlockedCount,
  allVisibleSelected,
  allEpisodesSelected,
  isQueueing,
  rangeStart,
  rangeEnd,
  maxIndex,
  onToggleVisibleChunk,
  onToggleAll,
  onClearSelection,
  onChangeRangeStart,
  onChangeRangeEnd,
  onApplyRange,
  onSelectChunk,
}: {
  chunks: EpisodeChunk[];
  safeChunkIndex: number;
  selectedIds: Set<string>;
  unlockedCount: number;
  allVisibleSelected: boolean;
  allEpisodesSelected: boolean;
  isQueueing: boolean;
  rangeStart: number | null;
  rangeEnd: number | null;
  maxIndex: number;
  onToggleVisibleChunk: () => void;
  onToggleAll: () => void;
  onClearSelection: () => void;
  onChangeRangeStart: (val: number | null) => void;
  onChangeRangeEnd: (val: number | null) => void;
  onApplyRange: () => void;
  onSelectChunk: (index: number) => void;
}) {
  return (
    <div className="dm-drawer-toolbar">
      <Flex align="center" justify="space-between" gap={8} wrap>
        <Flex gap={6} wrap>
          {chunks.length > 1 ? (
            <Button size="small" disabled={isQueueing} onClick={onToggleVisibleChunk}>
              {allVisibleSelected ? "取消本段" : "全选本段"}
            </Button>
          ) : null}
          <Button size="small" disabled={isQueueing || unlockedCount === 0} onClick={onToggleAll}>
            {allEpisodesSelected ? "取消全选" : chunks.length > 1 ? `全选 ${unlockedCount} 集` : "全选"}
          </Button>
          {selectedIds.size > 0 ? (
            <Button size="small" type="text" disabled={isQueueing} onClick={onClearSelection}>
              清空
            </Button>
          ) : null}
        </Flex>

        <Flex align="center" gap={6}>
          <span style={{ fontSize: 12, color: "var(--dm-text-muted)" }}>区间</span>
          <InputNumber
            size="small"
            min={1}
            max={maxIndex}
            value={rangeStart}
            onChange={onChangeRangeStart}
            style={{ width: 62 }}
            disabled={isQueueing}
          />
          <span style={{ fontSize: 12, color: "var(--dm-text-muted)" }}>-</span>
          <InputNumber
            size="small"
            min={1}
            max={maxIndex}
            value={rangeEnd}
            onChange={onChangeRangeEnd}
            style={{ width: 62 }}
            disabled={isQueueing}
          />
          <Button size="small" disabled={isQueueing} onClick={onApplyRange}>
            选区
          </Button>
        </Flex>
      </Flex>

      {chunks.length > 1 ? (
        <div className="dm-pill-strip" role="tablist" aria-label="分集分段">
          {chunks.map((chunk, idx) => {
            const selectedInChunk = chunk.episodes.filter((ep) => selectedIds.has(ep.id)).length;
            return (
              <button
                key={chunk.label}
                type="button"
                role="tab"
                aria-selected={safeChunkIndex === idx}
                className={`dm-pill-btn tabular-nums${safeChunkIndex === idx ? " is-active" : ""}`}
                onClick={() => onSelectChunk(idx)}
              >
                {chunk.label}
                {selectedInChunk > 0 ? ` (${selectedInChunk})` : ""}
              </button>
            );
          })}
        </div>
      ) : null}

      <Flex align="center" justify="space-between" style={{ fontSize: 11.5, color: "var(--dm-text-muted)" }}>
        <span>点击勾选多集（按住 Shift 可连选），悬停右下角图标可单集直下</span>
      </Flex>
    </div>
  );
}
