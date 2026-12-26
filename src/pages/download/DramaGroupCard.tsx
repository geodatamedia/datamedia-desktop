import { DownOutlined, FileTextOutlined, MergeCellsOutlined, RightOutlined } from "@ant-design/icons";
import { Button, Checkbox, Flex } from "antd";

import type { DownloadRow } from "../../api";
import { formatSpeed } from "../../format";
import type { DramaGroup } from "./groupUtils";
import { DownloadRowActions, DownloadRowMeta, statusBadgeClass, statusIcon } from "./RowItem";

export default function DramaGroupCard({
  group,
  isCollapsed,
  selectedIds,
  speeds,
  deleteFile,
  onToggleCollapse,
  onToggleSelectRow,
  onToggleSelectAll,
  onOpenMerge,
  onTranscribeGroup,
  onTranscribeRow,
  onPause,
  onResume,
  onReveal,
  onRemove,
}: {
  group: DramaGroup;
  isCollapsed: boolean;
  selectedIds: string[];
  speeds: Record<string, number>;
  deleteFile: boolean;
  onToggleCollapse: () => void;
  onToggleSelectRow: (rowId: string, shiftKey: boolean) => void;
  onToggleSelectAll: () => void;
  onOpenMerge: () => void;
  onTranscribeGroup: () => void;
  onTranscribeRow: (row: DownloadRow) => void;
  onPause: (id: string) => void;
  onResume: (id: string) => void;
  onReveal: (dest: string) => void;
  onRemove: (id: string) => void;
}) {
  const completedCount = group.items.filter((item) => item.row.status === "completed").length;
  const activeSpeed = group.items
    .filter((item) => item.row.status === "downloading")
    .reduce((sum, item) => sum + (speeds[item.row.id] ?? 0), 0);
  const selectedSet = new Set(
    selectedIds.filter((id) => group.items.some((item) => item.row.id === id && item.row.status === "completed")),
  );
  const selectedCount = selectedSet.size;
  const allCompletedSelected = completedCount > 0 && selectedCount === completedCount;
  const canMerge = group.isDrama && completedCount >= 2;

  return (
    <section className="dm-group-card">
      <div className="dm-group-head">
        <button type="button" className="dm-group-toggle" onClick={onToggleCollapse} aria-expanded={!isCollapsed}>
          <span style={{ fontSize: 12, color: "var(--dm-text-muted)" }}>
            {isCollapsed ? <RightOutlined /> : <DownOutlined />}
          </span>
          <span style={{ fontFamily: "var(--dm-font-caption)", fontSize: 15.5, fontWeight: 700 }}>{group.title}</span>
          <span className="dm-chip tabular-nums">
            已完成 {completedCount} / {group.items.length} 集
          </span>
          {activeSpeed > 0 ? <span className="dm-chip is-accent tabular-nums">{formatSpeed(activeSpeed)}</span> : null}
        </button>

        {completedCount >= 1 ? (
          <Flex align="center" gap={8} wrap>
            {canMerge ? (
              <Button size="small" onClick={onToggleSelectAll}>
                {allCompletedSelected ? "取消全选" : `全选已下 (${completedCount})`}
              </Button>
            ) : null}
            <Button size="small" icon={<FileTextOutlined />} onClick={onTranscribeGroup}>
              {selectedCount >= 1
                ? `转文本 (已选${selectedCount}集)`
                : group.isDrama
                  ? `整剧转文本 (${completedCount}集)`
                  : `批量转文本 (${completedCount}个)`}
            </Button>
            {canMerge ? (
              <Button
                type="primary"
                size="small"
                icon={<MergeCellsOutlined />}
                disabled={selectedCount === 1}
                onClick={onOpenMerge}
              >
                {selectedCount >= 2
                  ? `合并已选 (${selectedCount}集)`
                  : selectedCount === 1
                    ? "请至少选 2 集"
                    : `一键合并全部 (${completedCount}集)`}
              </Button>
            ) : null}
          </Flex>
        ) : null}
      </div>

      {!isCollapsed ? (
        <div className="dm-group-body">
          {group.items.map(({ row }: { row: DownloadRow }) => {
            const canSelect = group.isDrama && row.status === "completed";
            return (
              <div key={row.id} className="dm-group-item">
                {group.isDrama ? (
                  <Checkbox
                    checked={selectedSet.has(row.id)}
                    disabled={!canSelect}
                    onClick={(event) => {
                      if (canSelect) onToggleSelectRow(row.id, event.shiftKey);
                    }}
                    aria-label={`选择 ${row.filename}`}
                  />
                ) : null}
                <div className={`dm-file-badge ${statusBadgeClass(row.status)}`} aria-hidden="true">
                  {statusIcon(row.status)}
                </div>
                <DownloadRowMeta row={row} speed={speeds[row.id] ?? 0} compact />
                <DownloadRowActions
                  row={row}
                  deleteFile={deleteFile}
                  onPause={onPause}
                  onResume={onResume}
                  onReveal={onReveal}
                  onRemove={onRemove}
                  onTranscribe={onTranscribeRow}
                />
              </div>
            );
          })}
        </div>
      ) : null}
    </section>
  );
}
