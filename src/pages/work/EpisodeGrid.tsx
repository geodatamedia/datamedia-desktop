import { CheckOutlined, DownloadOutlined, LoadingOutlined, LockOutlined } from "@ant-design/icons";
import { Button, Checkbox, Flex, Tag, Tooltip, Typography } from "antd";

import type { DownloadRow, Episode } from "../../api";
import { getEpisodeQueueStatus } from "./episodeUtils";

export default function EpisodeGrid({
  episodes,
  dramaTitle,
  numericGrid,
  selectedIds,
  statusByFilename,
  isQueueing,
  quickBusyId,
  onToggleEpisode,
  onQuickDownload,
}: {
  episodes: Episode[];
  dramaTitle: string;
  numericGrid: boolean;
  selectedIds: Set<string>;
  statusByFilename: Map<string, DownloadRow["status"]>;
  isQueueing: boolean;
  quickBusyId: string | null;
  onToggleEpisode: (ep: Episode, shiftKey: boolean) => void;
  onQuickDownload: (ep: Episode) => void;
}) {
  if (numericGrid) {
    return (
      <div className="dm-ep-num-grid">
        {episodes.map((episode) => {
          const isSelected = selectedIds.has(episode.id);
          const status = getEpisodeQueueStatus(statusByFilename, dramaTitle, episode.index);
          const isQuickBusy = quickBusyId === episode.id;
          const tip = episode.locked
            ? `${episode.title}（锁定）`
            : status === "completed"
              ? `${episode.title}（已下载）`
              : status === "active"
                ? `${episode.title}（队列中）`
                : episode.title;

          return (
            <Tooltip key={episode.id} title={tip} mouseEnterDelay={0.45}>
              <div
                role="checkbox"
                aria-checked={isSelected}
                aria-disabled={episode.locked || isQueueing}
                tabIndex={episode.locked || isQueueing ? -1 : 0}
                className={`dm-ep-cell tabular-nums${isSelected ? " is-selected" : ""}`}
                style={episode.locked ? { opacity: 0.42, cursor: "not-allowed" } : undefined}
                onClick={(event) => onToggleEpisode(episode, event.shiftKey)}
                onKeyDown={(event) => {
                  if (event.key === " " || event.key === "Enter") {
                    event.preventDefault();
                    onToggleEpisode(episode, event.shiftKey);
                  }
                }}
              >
                {status ? (
                  <span
                    className={`dm-ep-status-dot ${status === "completed" ? "is-completed" : "is-active"}`}
                    aria-hidden="true"
                  />
                ) : null}

                <span>{episode.index}</span>

                {episode.locked ? (
                  <LockOutlined style={{ fontSize: 10, marginLeft: 4, opacity: 0.65 }} />
                ) : isSelected ? (
                  <CheckOutlined className="dm-ep-check" />
                ) : null}

                {!episode.locked && !isQueueing ? (
                  <button
                    type="button"
                    className="dm-ep-quick-dl"
                    aria-label={`直接下载${episode.title}`}
                    onClick={(event) => {
                      event.stopPropagation();
                      onQuickDownload(episode);
                    }}
                  >
                    {isQuickBusy ? <LoadingOutlined /> : <DownloadOutlined />}
                  </button>
                ) : null}
              </div>
            </Tooltip>
          );
        })}
      </div>
    );
  }

  return (
    <Flex vertical gap={8}>
      {episodes.map((episode) => {
        const isSelected = selectedIds.has(episode.id);
        const status = getEpisodeQueueStatus(statusByFilename, dramaTitle, episode.index);
        return (
          <div
            key={episode.id}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              padding: "9px 12px",
              borderRadius: 10,
              background: isSelected ? "var(--dm-accent-soft)" : "var(--dm-surface-elevated)",
              border: `1px solid ${isSelected ? "var(--dm-accent-border)" : "var(--dm-border)"}`,
              cursor: episode.locked ? "not-allowed" : "pointer",
            }}
            onClick={(event) => onToggleEpisode(episode, event.shiftKey)}
          >
            <Flex align="center" gap={10} style={{ minWidth: 0, flex: 1 }}>
              <Checkbox checked={isSelected} disabled={episode.locked || isQueueing} />
              <Typography.Text ellipsis style={{ fontWeight: 500 }}>
                {episode.title}
              </Typography.Text>
              {status === "completed" ? <Tag color="success">已下载</Tag> : null}
              {status === "active" ? <Tag color="processing">队列中</Tag> : null}
            </Flex>

            <Button
              size="small"
              type="text"
              icon={
                quickBusyId === episode.id ? (
                  <LoadingOutlined />
                ) : episode.locked ? (
                  <LockOutlined />
                ) : (
                  <DownloadOutlined />
                )
              }
              disabled={episode.locked || isQueueing || quickBusyId !== null}
              onClick={(event) => {
                event.stopPropagation();
                onQuickDownload(episode);
              }}
            >
              {episode.locked ? "锁定" : "单集下"}
            </Button>
          </div>
        );
      })}
    </Flex>
  );
}
