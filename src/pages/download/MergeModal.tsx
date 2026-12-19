import { Checkbox, Flex, Input, Modal } from "antd";

import { formatBytes } from "../../format";
import { summarizeEpisodes, type MergeTarget } from "./groupUtils";

export default function MergeModal({
  mergeTarget,
  outputName,
  deleteSources,
  merging,
  onChangeName,
  onChangeDeleteSources,
  onCancel,
  onConfirm,
}: {
  mergeTarget: MergeTarget | null;
  outputName: string;
  deleteSources: boolean;
  merging: boolean;
  onChangeName: (value: string) => void;
  onChangeDeleteSources: (value: boolean) => void;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <Modal
      title={mergeTarget ? `合并剧集 · ${mergeTarget.drama}` : "合并剧集"}
      open={mergeTarget !== null}
      onCancel={onCancel}
      onOk={onConfirm}
      okText="开始无损合并"
      cancelText="取消"
      confirmLoading={merging}
      maskClosable={!merging}
    >
      {mergeTarget ? (
        <Flex vertical gap={14} style={{ paddingTop: 6 }}>
          <div
            style={{
              padding: "12px 14px",
              borderRadius: 12,
              background: "var(--dm-surface-elevated)",
              border: "1px solid var(--dm-border)",
            }}
          >
            <Flex vertical gap={6}>
              <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--dm-text)" }}>
                {summarizeEpisodes(mergeTarget.episodeNumbers) || `共 ${mergeTarget.rows.length} 个视频文件`}
              </div>
              <div className="tabular-nums" style={{ fontSize: 12.5, color: "var(--dm-text-secondary)" }}>
                预计输出大小：约 {formatBytes(mergeTarget.totalBytes)} · 无损极速拼接
              </div>
            </Flex>
          </div>

          <Flex vertical gap={6}>
            <span style={{ fontSize: 13, fontWeight: 500, color: "var(--dm-text)" }}>输出文件名</span>
            <Input
              value={outputName}
              placeholder="例如：剧名-全集.mp4"
              disabled={merging}
              onChange={(event) => onChangeName(event.target.value)}
              onPressEnter={onConfirm}
            />
          </Flex>

          <Checkbox checked={deleteSources} disabled={merging} onChange={(event) => onChangeDeleteSources(event.target.checked)}>
            <span style={{ fontSize: 13 }}>合并成功后自动清理所选单集文件与下载记录</span>
          </Checkbox>
        </Flex>
      ) : null}
    </Modal>
  );
}
