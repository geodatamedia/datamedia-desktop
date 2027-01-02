import type { UserProfile } from "../api";

export interface LiveEntitlement {
  tierLabel: string;
  isVip: boolean;
  maxConcurrentRooms: number;
  webhookEnabled: boolean;
}

/**
 * 复用 dataclaw-cn 共享会员体系（profile.membership）计算桌面端直播监控权益：
 * - 免费用户：最多同时监控 2 个直播间（含开播录制、实时弹幕与 TinyASR 免费实时字幕）
 * - VIP（level <= 1）：最多同时监控 10 个直播间 + 解锁飞书/企微/钉钉 Webhook 推送告警
 * - 高级/团队 VIP（level >= 2）或管理员：最多同时监控 30 个直播间 + 全量告警权益
 */
export function resolveLiveEntitlement(profile: UserProfile | null | undefined): LiveEntitlement {
  const isAdmin = profile?.user?.role === "admin";
  const isVip = Boolean(profile?.membership?.is_vip);
  const level = profile?.membership?.level ?? 0;

  if (isAdmin) {
    return {
      tierLabel: "管理员",
      isVip: true,
      maxConcurrentRooms: 30,
      webhookEnabled: true,
    };
  }
  if (isVip && level >= 2) {
    return {
      tierLabel: "专业 VIP",
      isVip: true,
      maxConcurrentRooms: 30,
      webhookEnabled: true,
    };
  }
  if (isVip) {
    return {
      tierLabel: "VIP 会员",
      isVip: true,
      maxConcurrentRooms: 10,
      webhookEnabled: true,
    };
  }
  return {
    tierLabel: "免费版",
    isVip: false,
    maxConcurrentRooms: 2,
    webhookEnabled: false,
  };
}
