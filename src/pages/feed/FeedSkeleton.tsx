import { Flex } from "antd";
import { useEffect, useState } from "react";

const CARD_COUNT = 12;

export function useDelayedLoading(active: boolean, delayMs = 120): boolean {
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (!active) {
      setVisible(false);
      return;
    }
    const timer = window.setTimeout(() => {
      setVisible(true);
    }, delayMs);
    return () => {
      window.clearTimeout(timer);
    };
  }, [active, delayMs]);

  return visible;
}

export default function FeedSkeleton() {
  return (
    <>
      <section className="dm-spotlight" aria-hidden="true">
        <div className="dm-spotlight-body">
          <div className="dm-skeleton-block dm-skeleton-poster" />
          <div className="dm-spotlight-info">
            <div className="dm-badge-row">
              <span className="dm-skeleton-block dm-skeleton-chip" style={{ width: 88 }} />
              <span className="dm-skeleton-block dm-skeleton-chip" style={{ width: 96 }} />
              <span className="dm-skeleton-block dm-skeleton-chip" style={{ width: 64 }} />
            </div>
            <span className="dm-skeleton-block dm-skeleton-line" style={{ width: "46%", height: 26 }} />
            <span className="dm-skeleton-block dm-skeleton-line" style={{ width: "78%" }} />
            <span className="dm-skeleton-block dm-skeleton-line" style={{ width: "56%" }} />
            <Flex align="center" justify="space-between" gap={12} style={{ marginTop: 4 }}>
              <span className="dm-skeleton-block dm-skeleton-btn" style={{ width: 120 }} />
              <span className="dm-skeleton-block dm-skeleton-btn" style={{ width: 228, height: 36 }} />
            </Flex>
          </div>
        </div>
      </section>

      <Flex vertical gap={12}>
        <div className="dm-section-head">
          <h3 className="dm-section-title">全部榜单</h3>
          <span style={{ fontSize: 12.5, color: "var(--dm-text-muted)" }}>点击卡片立即打开分集抽屉</span>
        </div>
        <div className="dm-poster-grid" aria-busy="true" aria-label="正在加载榜单">
          {Array.from({ length: CARD_COUNT }, (_, idx) => (
            <div key={idx} className="dm-drama-card-skeleton" aria-hidden="true">
              <div className="dm-skeleton-block dm-skeleton-cover" />
              <div className="dm-skeleton-copy">
                <div className="dm-skeleton-block dm-skeleton-title" />
                <div className="dm-skeleton-block dm-skeleton-line" style={{ width: "58%", height: 12 }} />
              </div>
            </div>
          ))}
        </div>
      </Flex>
    </>
  );
}
