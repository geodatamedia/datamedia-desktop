import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Page =
  | "link"
  | "feed"
  | "search"
  | "live"
  | "douyin-accounts"
  | "transcribe"
  | "media-parse"
  | "media-transcribe"
  | "media-local"
  | "list"
  | "profile"
  | "settings";

export interface Settings {
  downloadDir: string;
  proxyMode: "none" | "system" | "manual";
  proxyType: "http" | "socks5";
  proxyHost: string;
  proxyPort: string;
  proxyUsername: string;
  proxyPassword: string;
  maxConnections: number;
  apiBase: string;
  account: string;
  accessToken: string;
  refreshToken: string;
  useCloudRelay: boolean;
  deviceId: string;
  effectiveProxy: string;
  dataDir: string;
  clientPlatform?: string;
  clientArch?: string;
}

export type SaveSettingsInput = Omit<
  Settings,
  "effectiveProxy" | "dataDir" | "clientPlatform" | "clientArch" | "deviceId"
> & {
  deviceId?: string;
};

export interface DownloadRow {
  id: string;
  url: string;
  filename: string;
  dest: string;
  status: "downloading" | "paused" | "completed" | "failed" | string;
  totalBytes: number;
  completedBytes: number;
  error: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface ProbeInfo {
  url: string;
  finalUrl: string;
  filename: string;
  totalBytes: number | null;
  resumable: boolean;
  contentType: string | null;
}

export interface HeaderPair {
  name: string;
  value: string;
}

export interface DownloadFallback {
  url: string;
  headers?: HeaderPair[];
}

export type DownloadEvent =
  | {
      kind: "progress";
      id: string;
      completed: number;
      total: number;
      speed: number;
      connections: number;
    }
  | { kind: "status"; row: DownloadRow }
  | { kind: "removed"; id: string };

export const isDesktop =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function getSettings(): Promise<Settings> {
  return invoke("get_settings");
}

export interface UserProfile {
  user: {
    id: number;
    username: string | null;
    phone?: string;
    role?: string;
  };
  membership: {
    is_vip: boolean;
    plan_code?: string;
    level: number;
    expires_at?: string;
  };
  credits?: number;
}

export class AuthRequiredError extends Error {
  constructor(message = "请先登录账号") {
    super(message);
    this.name = "AuthRequiredError";
  }
}

export function isAuthError(reason: unknown): boolean {
  if (reason instanceof AuthRequiredError) return true;
  const text = reason instanceof Error ? reason.message : String(reason ?? "");
  return /请先登录|在设置中登录|登录已过期|登录已失效|未登录/.test(text);
}

const authListeners = new Set<() => void>();
const authPromptListeners = new Set<(reason?: string) => void>();

export function onAuthChange(listener: () => void): () => void {
  authListeners.add(listener);
  return () => authListeners.delete(listener);
}

export function onAuthRequired(listener: (reason?: string) => void): () => void {
  authPromptListeners.add(listener);
  return () => authPromptListeners.delete(listener);
}

function notifyAuthChange() {
  for (const fn of authListeners) fn();
}

export function notifyAuthRequired(reason?: string) {
  for (const fn of authPromptListeners) fn(reason);
}

export async function saveSettings(
  settings: SaveSettingsInput,
): Promise<Settings> {
  const prevToken = session?.accessToken ?? "";
  const prevAccount = session?.account ?? "";
  const next = await invoke<Settings>("save_settings", {
    settings: {
      ...settings,
      deviceId: settings.deviceId ?? session?.deviceId ?? "",
    },
  });
  session = next;
  if (next.accessToken !== prevToken || next.account !== prevAccount) {
    notifyAuthChange();
  }
  return next;
}

export function pickDirectory(): Promise<string | null> {
  return invoke("pick_directory");
}

export function probeUrl(url: string, headers: HeaderPair[]): Promise<ProbeInfo> {
  return invoke("probe_url", { url, headers });
}

export function startDownload(
  url: string,
  filename: string | null,
  headers: HeaderPair[],
  contentKey: string | null = null,
  fallbacks: DownloadFallback[] = [],
): Promise<DownloadRow> {
  return invoke("start_download", {
    url,
    filename,
    headers,
    fallbacks,
    contentKey,
  });
}

export function pauseDownload(id: string): Promise<void> {
  return invoke("pause_download", { id });
}

export function resumeDownload(id: string): Promise<void> {
  return invoke("resume_download", { id });
}

export function removeDownload(id: string, deleteFile: boolean): Promise<void> {
  return invoke("remove_download", { id, deleteFile });
}

export function listDownloads(): Promise<DownloadRow[]> {
  return invoke("list_downloads");
}

export function revealPath(path: string): Promise<void> {
  return invoke("reveal_path", { path });
}

export function onDownloadEvent(
  handler: (event: DownloadEvent) => void,
): Promise<UnlistenFn> {
  return listen<DownloadEvent>("download://event", (event) =>
    handler(event.payload),
  );
}

export interface PlatformCategory {
  slug: string;
  label: string;
  kind?: "ranking" | "catalog" | string;
}

export interface PlatformInfo {
  id: string;
  label: string;
  ranked: boolean;
  searchable?: boolean;
  defaultCategory?: string;
  categories?: PlatformCategory[];
}

export interface ParsedWorkRef {
  platform: string;
  id: string;
}

export interface WorkHit {
  platform: string;
  id: string;
  title: string;
  cover: string;
  episodeCount: number;
  description: string;
  pageUrl: string;
}

export interface SearchPageResult {
  platform: string;
  keyword: string;
  page: number;
  total: number;
  hasMore: boolean;
  results: WorkHit[];
}

export interface Episode {
  id: string;
  index: number;
  title: string;
  locked?: boolean;
}

export interface WorkDetail {
  platform: string;
  id: string;
  title: string;
  cover: string;
  description: string;
  episodeCount: number;
  episodes: Episode[];
}

export interface CatalogGenre {
  slug: string;
  label: string;
}

export interface CatalogHit {
  platform: string;
  id: string;
  title: string;
  cover: string;
  episodeCount: number;
  description: string;
  pageUrl: string;
  tags: string[];
  rank: number;
  heat: string;
  episodeLabel: string;
}

export interface CatalogPage {
  platform: string;
  category: string;
  page: number;
  total: number;
  totalPages: number;
  hasMore: boolean;
  sourceUrl: string;
  genres: CatalogGenre[];
  results: CatalogHit[];
}

export function browseCatalog(
  platform: string,
  category: string,
  genre = "",
  page = 1,
  useCache = true,
): Promise<CatalogPage> {
  const query = new URLSearchParams({
    category,
    genre,
    page: String(page),
    cache: useCache ? "1" : "0",
  });
  return apiSend<CatalogPage>(
    `/drama/sources/${encodeURIComponent(platform)}/catalog?${query}`,
  );
}

export interface MediaVariant {
  definition: string;
  width: number;
  height: number;
  codec: string;
  bitrate: number;
  url: string;
  backupUrl?: string;
  proxyUrl?: string;
  contentKey: string | null;
}

export interface MediaPlan {
  url: string;
  backupUrl?: string;
  proxyUrl?: string;
  filename: string;
  headers: HeaderPair[];
  contentKey: string | null;
  variants: MediaVariant[];
}

export interface PickedVariant {
  url: string;
  backupUrl?: string;
  proxyUrl?: string;
  contentKey: string | null;
  definition: string;
}

export function variantKey(variant: MediaVariant): string {
  return [
    variant.definition,
    variant.codec,
    String(variant.width),
    String(variant.height),
  ].join("|");
}

export function variantLabel(variant: MediaVariant): string {
  const parts = [variant.definition || "默认"];
  if (variant.width > 0 && variant.height > 0)
    parts.push(`${variant.width}×${variant.height}`);
  if (variant.codec) parts.push(variant.codec);
  return parts.join(" · ");
}

export function resolveProxyDownloadUrl(rawProxyUrl?: string): string {
  const trimmed = (rawProxyUrl || "").trim();
  if (!trimmed) return "";
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  const base = resolveApiBase(session?.apiBase);
  try {
    return new URL(trimmed, base).toString();
  } catch {
    return trimmed;
  }
}

export function pickVariant(
  plan: MediaPlan,
  qualityKey: string,
): PickedVariant {
  const variants = plan.variants ?? [];
  const wantedDef = qualityKey ? qualityKey.split("|")[0] : "";
  const chosen =
    variants.find((item) => variantKey(item) === qualityKey) ??
    (wantedDef ? variants.find((item) => item.definition === wantedDef) : undefined) ??
    variants[0];
  if (!chosen) {
    return {
      url: plan.url,
      backupUrl: plan.backupUrl,
      proxyUrl: plan.proxyUrl,
      contentKey: plan.contentKey,
      definition: "",
    };
  }
  return {
    url: chosen.url,
    backupUrl: chosen.backupUrl,
    proxyUrl: chosen.proxyUrl || plan.proxyUrl,
    contentKey: chosen.contentKey ?? plan.contentKey,
    definition: chosen.definition,
  };
}

/**
 * 桌面端下载优先级：
 * 1. 直连地址 `url` + 服务端下发的 `headers`（优先直连，不消耗代理流量）
 * 2. 备用直连地址 `backupUrl` + `headers`（若存在）
 * 3. 服务端签名代理地址 `proxyUrl`（不重复透传上游 headers，由代理端按签名载荷处理）
 */
export function resolvePlanDownloadSources(
  plan: MediaPlan,
  picked: PickedVariant,
): {
  url: string;
  headers: HeaderPair[];
  fallbacks: DownloadFallback[];
} {
  const directUrl = (picked.url || "").trim();
  const backupUrl = (picked.backupUrl || "").trim();
  const proxyUrl = resolveProxyDownloadUrl(picked.proxyUrl);
  const directHeaders = plan.headers ?? [];

  if (!directUrl && proxyUrl) {
    return { url: proxyUrl, headers: [], fallbacks: [] };
  }

  const fallbacks: DownloadFallback[] = [];
  if (backupUrl && backupUrl !== directUrl) {
    fallbacks.push({ url: backupUrl, headers: directHeaders });
  }
  if (proxyUrl && proxyUrl !== directUrl && proxyUrl !== backupUrl) {
    fallbacks.push({ url: proxyUrl, headers: [] });
  }
  return {
    url: directUrl,
    headers: directHeaders,
    fallbacks,
  };
}

export function episodeDownloadName(
  title: string,
  index: number,
  definition: string,
): string {
  const base = `${title}-第${index}集`;
  return definition ? `${base}-${definition}.mp4` : `${base}.mp4`;
}

export function listPlatforms(): Promise<PlatformInfo[]> {
  return apiSend<PlatformInfo[]>("/drama/sources");
}

export function listHotKeywords(): Promise<string[]> {
  return apiSend<string[]>("/drama/hot-keywords");
}

export function parseSourceUrl(url: string): Promise<ParsedWorkRef> {
  return apiSend<ParsedWorkRef>("/drama/sources/parse-url", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ url }),
  });
}

export function searchWorks(
  platform: string,
  keyword: string,
  page = 1,
): Promise<SearchPageResult> {
  const query = new URLSearchParams({ keyword, page: String(page) });
  return apiSend<SearchPageResult>(
    `/drama/sources/${encodeURIComponent(platform)}/search?${query}`,
  );
}

export function workDetail(
  platform: string,
  id: string,
): Promise<WorkDetail> {
  return apiSend<WorkDetail>(
    `/drama/sources/${encodeURIComponent(platform)}/works/${encodeURIComponent(id)}`,
  );
}

export function resolveMedia(
  platform: string,
  workId: string,
  episodeId: string,
): Promise<MediaPlan> {
  return apiSend<MediaPlan>(
    `/drama/sources/${encodeURIComponent(platform)}/works/${encodeURIComponent(workId)}/episodes/${encodeURIComponent(episodeId)}/resolve`,
    { method: "POST" },
    true,
  );
}

const DEFAULT_API_BASE = (
  import.meta.env.VITE_API_BASE || "http://127.0.0.1:3030/api"
)
  .trim()
  .replace(/\/+$/, "");

function resolveApiBase(raw = ""): string {
  const cleaned = raw.trim().replace(/\/+$/, "");
  if (!cleaned || cleaned === "http://127.0.0.1:3020") return DEFAULT_API_BASE;
  return cleaned;
}

export async function isServerConfigured(): Promise<boolean> {
  try {
    const current = await currentSettings();
    return resolveApiBase(current.apiBase).length > 0;
  } catch {
    return DEFAULT_API_BASE.length > 0;
  }
}

interface Envelope<T> {
  code: number;
  message: string;
  success: boolean;
  data: T;
}

let session: Settings | null = null;

const WEB_DEVICE_ID_KEY = "datamedia.device_id";

function fallbackWebDeviceId(): string {
  if (typeof window === "undefined") return "dm-web-unknown";
  try {
    const existing = window.localStorage.getItem(WEB_DEVICE_ID_KEY)?.trim();
    if (existing && existing.length >= 6) return existing;
    const generated =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? `dm-${crypto.randomUUID()}`
        : `dm-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`;
    window.localStorage.setItem(WEB_DEVICE_ID_KEY, generated);
    return generated;
  } catch {
    return "dm-web-ephemeral";
  }
}

function detectBrowserPlatform(): string {
  if (typeof navigator === "undefined") return "unknown";
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes("mac")) return "macos";
  if (ua.includes("win")) return "windows";
  if (ua.includes("linux")) return "linux";
  return "web";
}

function withoutView(settings: Settings): SaveSettingsInput {
  return {
    downloadDir: settings.downloadDir,
    proxyMode: settings.proxyMode,
    proxyType: settings.proxyType,
    proxyHost: settings.proxyHost,
    proxyPort: settings.proxyPort,
    proxyUsername: settings.proxyUsername,
    proxyPassword: settings.proxyPassword,
    maxConnections: settings.maxConnections,
    apiBase: settings.apiBase,
    account: settings.account,
    accessToken: settings.accessToken,
    refreshToken: settings.refreshToken,
    useCloudRelay: settings.useCloudRelay,
    deviceId: settings.deviceId,
  };
}

async function currentSettings(): Promise<Settings> {
  if (!session) {
    if (!isDesktop) {
      session = {
        downloadDir: "",
        proxyMode: "none",
        proxyType: "http",
        proxyHost: "",
        proxyPort: "",
        proxyUsername: "",
        proxyPassword: "",
        maxConnections: 4,
        apiBase: DEFAULT_API_BASE,
        account: "",
        accessToken: "",
        refreshToken: "",
        useCloudRelay: false,
        deviceId: fallbackWebDeviceId(),
        effectiveProxy: "",
        dataDir: "",
        clientPlatform: detectBrowserPlatform(),
        clientArch: "",
      };
    } else {
      const loaded = await getSettings();
      session = {
        ...loaded,
        apiBase: resolveApiBase(loaded.apiBase),
        deviceId: loaded.deviceId?.trim() || fallbackWebDeviceId(),
      };
    }
  }
  return session;
}

export interface ActionLogEventItem {
  module_name: string;
  action_name: string;
  data_name?: string;
  business_id?: string;
  remark?: string;
  refer?: string;
  content?: Record<string, unknown>;
  occurred_at_ms: number;
}

export interface ActionLogBatchPayload {
  visitor_id: string;
  version: string;
  platform: string;
  events: ActionLogEventItem[];
}

export async function getTelemetryMeta(): Promise<{
  deviceId: string;
  osName: string;
  osArch: string;
}> {
  const current = await currentSettings();
  return {
    deviceId: current.deviceId?.trim() || fallbackWebDeviceId(),
    osName: current.clientPlatform || detectBrowserPlatform(),
    osArch: current.clientArch || "",
  };
}

export async function postActionLogBatch(
  payload: ActionLogBatchPayload,
  keepalive = false,
): Promise<boolean> {
  const current = await currentSettings();
  const base = resolveApiBase(current.apiBase);
  if (!base) return false;

  const headers: Record<string, string> = {
    "content-type": "application/json",
    "x-device-id": payload.visitor_id,
    "x-client-version": payload.version,
    "x-client-platform": payload.platform,
  };
  if (current.accessToken) {
    headers.authorization = `Bearer ${current.accessToken}`;
  }

  try {
    const response = await fetch(`${base}/log/action`, {
      method: "POST",
      headers,
      body: JSON.stringify(payload),
      keepalive,
    });
    return response.ok;
  } catch {
    return false;
  }
}

export interface PublicAuthConfig {
  googleClientId: string;
  recaptchaSiteKey: string;
  captcha: {
    region: string;
    prefix: string;
    sceneId: string;
  } | null;
}

export async function getPublicAuthConfig(
  apiBase = "",
): Promise<PublicAuthConfig> {
  const base = resolveApiBase(apiBase);
  if (!base) return { googleClientId: "", recaptchaSiteKey: "", captcha: null };
  try {
    const response = await fetch(`${base}/config/public`);
    if (!response.ok) return { googleClientId: "", recaptchaSiteKey: "", captcha: null };
    const body = (await response.json()) as Envelope<{
      google?: { clientId?: string };
      recaptcha?: { siteKey?: string };
      captcha?: { region?: string; prefix?: string; sceneId?: string };
    }>;
    const prefix = body.data?.captcha?.prefix?.trim() || "";
    const sceneId = body.data?.captcha?.sceneId?.trim() || "";
    const region = body.data?.captcha?.region?.trim() || "cn";
    return {
      googleClientId: body.data?.google?.clientId?.trim() || "",
      recaptchaSiteKey: body.data?.recaptcha?.siteKey?.trim() || "",
      captcha: prefix && sceneId ? { region, prefix, sceneId } : null,
    };
  } catch {
    return { googleClientId: "", recaptchaSiteKey: "", captcha: null };
  }
}

export interface SendCodeResult {
  message: string;
  captchaResult: boolean;
  bizResult: boolean;
}

export type SendSmsCodeResult = SendCodeResult;

async function sendAuthCode(
  apiBase: string,
  endpoint: "/sms/send-code" | "/email/send-code",
  field: "phone" | "email",
  target: string,
  defaultMessage: string,
  proof: string | { recaptchaToken?: string; captchaVerifyParam?: string } = "",
): Promise<SendCodeResult> {
  const base = resolveApiBase(apiBase);
  if (!base) throw new Error("请填写服务地址");
  const payload: Record<string, string> = {
    [field]: target.trim(),
  };
  if (typeof proof === "string") {
    if (proof.trim()) payload.recaptcha_token = proof.trim();
  } else {
    if (proof.captchaVerifyParam) {
      payload.captcha_verify_param = proof.captchaVerifyParam;
    } else if (proof.recaptchaToken?.trim()) {
      payload.recaptcha_token = proof.recaptchaToken.trim();
    }
  }
  const response = await fetch(`${base}${endpoint}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(payload),
  });
  const body = (await response.json()) as Envelope<{
    message?: string;
    captchaResult?: boolean;
    bizResult?: boolean;
  }>;
  if (!response.ok || !body.success) {
    throw new Error(body.message || "验证码发送失败");
  }
  return {
    message: body.data?.message || body.message || defaultMessage,
    captchaResult: body.data?.captchaResult ?? true,
    bizResult: body.data?.bizResult ?? true,
  };
}

export function sendSmsCode(
  apiBase: string,
  phone: string,
  proof: string | { recaptchaToken?: string; captchaVerifyParam?: string } = "",
): Promise<SendCodeResult> {
  return sendAuthCode(apiBase, "/sms/send-code", "phone", phone, "短信验证码已发送", proof);
}

export function sendEmailCode(
  apiBase: string,
  email: string,
  proof: string | { recaptchaToken?: string; captchaVerifyParam?: string } = "",
): Promise<SendCodeResult> {
  return sendAuthCode(apiBase, "/email/send-code", "email", email, "验证码已发送至你的邮箱", proof);
}

export async function loginAccount(
  draft: SaveSettingsInput,
  opts: {
    loginType: "sms" | "email" | "password";
    password?: string;
    code?: string;
  },
): Promise<Settings> {
  const base = resolveApiBase(draft.apiBase);
  if (!base) throw new Error("请填写服务地址");
  const account = draft.account.trim();
  const payload =
    opts.loginType === "sms"
      ? {
          loginType: "sms",
          phone: account,
          code: (opts.code || "").trim(),
          channel: "DESKTOP",
        }
      : opts.loginType === "email"
        ? {
            loginType: "email",
            email: account,
            code: (opts.code || "").trim(),
            channel: "DESKTOP",
          }
        : {
            loginType: "password",
            username: account,
            password: opts.password || "",
            channel: "DESKTOP",
          };
  const deviceId = draft.deviceId || session?.deviceId || fallbackWebDeviceId();
  const response = await fetch(`${base}/auth/login`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "x-device-id": deviceId,
    },
    body: JSON.stringify(payload),
  });
  const body = (await response.json()) as Envelope<{
    token: string;
    user?: {
      id: number;
      username?: string | null;
      phone?: string;
      email?: string;
    };
  }>;
  if (!response.ok || !body.success || !body.data?.token) {
    throw new Error(body.message || "登录失败");
  }
  const displayAccount =
    body.data.user?.phone || body.data.user?.email || body.data.user?.username || account;
  return saveSettings({
    ...draft,
    apiBase: base,
    account: displayAccount,
    accessToken: body.data.token,
    refreshToken: "",
  });
}

export async function loginWithGoogle(
  draft: SaveSettingsInput,
  clientId: string,
): Promise<Settings> {
  if (!isDesktop) {
    throw new Error("请在桌面端中使用 Google 登录");
  }
  const base = resolveApiBase(draft.apiBase);
  if (!base) throw new Error("请填写服务地址");
  let siteOrigin: string;
  try {
    const parsed = new URL(base);
    if (parsed.hostname === "127.0.0.1") {
      parsed.hostname = "localhost";
    }
    siteOrigin = parsed.origin;
  } catch {
    throw new Error("服务地址格式无效");
  }
  const result = await invoke<{ token: string; account: string }>(
    "google_oauth_login",
    {
      siteOrigin,
      clientId: clientId.trim(),
    },
  );
  if (!result?.token) {
    throw new Error("Google 登录未返回有效会话");
  }
  return saveSettings({
    ...draft,
    apiBase: base,
    account: result.account || draft.account || "Google 用户",
    accessToken: result.token,
    refreshToken: "",
  });
}

export function cancelGoogleLogin(): void {
  if (!isDesktop) return;
  void invoke("cancel_google_oauth_login").catch(() => undefined);
}

export async function logoutAccount(): Promise<Settings> {
  const current = await currentSettings();
  const base = resolveApiBase(current.apiBase);
  if (base && current.accessToken) {
    try {
      await fetch(`${base}/auth/logout`, {
        method: "POST",
        headers: { authorization: `Bearer ${current.accessToken}` },
      });
    } catch {
      // ignore remote logout network failure
    }
  }
  return saveSettings({
    ...withoutView(current),
    accessToken: "",
    refreshToken: "",
  });
}

export async function fetchMe(): Promise<UserProfile> {
  const meRes = await apiSend<
    | {
        user: {
          id: number;
          username: string | null;
          phone?: string;
          role?: string;
          membership_plan_code?: string;
          membership_expires_at?: string;
          credits?: number;
        };
      }
    | {
        id: number;
        username: string | null;
        phone?: string;
        role?: string;
        membership_plan_code?: string;
        membership_expires_at?: string;
        credits?: number;
      }
  >("/auth/me", {}, true);
  const raw = "user" in meRes && meRes.user ? meRes.user : (meRes as UserProfile["user"] & {
    membership_plan_code?: string;
    membership_expires_at?: string;
    credits?: number;
  });
  const planCode = (raw.membership_plan_code || "").trim();
  const isVip = Boolean(planCode && planCode.toLowerCase() !== "free");
  return {
    user: {
      id: raw.id,
      username: raw.username,
      phone: raw.phone,
      role: raw.role,
    },
    membership: {
      is_vip: isVip,
      plan_code: planCode || undefined,
      level: isVip ? 1 : 0,
      expires_at: raw.membership_expires_at || undefined,
    },
    credits: typeof raw.credits === "number" ? raw.credits : undefined,
  };
}

/** 查询云端语音转文本单价（积分/分钟），接口不可用时回落默认值 1 */
export async function fetchTranscribeCreditRate(): Promise<number> {
  try {
    const rules = await apiSend<Array<{ type_key: string; credit_amount: number }>>(
      "/auth/credit/rules",
      {},
      false,
    );
    if (Array.isArray(rules)) {
      const found = rules.find((r) => r.type_key === "video_transcript_deduct");
      if (found && Number.isFinite(Number(found.credit_amount))) {
        return Math.max(0, Number(found.credit_amount));
      }
    }
  } catch {
    // ignore and use fallback
  }
  return 1;
}

export interface CreditTypeOption {
  value: string;
  label: string;
}

export interface CreditRecordItem {
  id: number;
  change_before: number;
  change_after: number;
  change_credit: number;
  change_type: string;
  change_reason: string;
  source: string;
  created_at: string;
}

export interface CreditRecordPage {
  list: CreditRecordItem[];
  total: number;
  page: number;
  pageSize: number;
}

export async function fetchCreditTypes(): Promise<CreditTypeOption[]> {
  try {
    const list = await apiSend<CreditTypeOption[]>("/auth/credit/types", {}, false);
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

export async function fetchCreditRecords(params: {
  page?: number;
  pageSize?: number;
  changeType?: string;
}): Promise<CreditRecordPage> {
  const page = params.page ?? 1;
  const pageSize = params.pageSize ?? 20;
  const data = await apiSend<CreditRecordPage>(
    "/auth/credit/record",
    {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        page,
        pageSize,
        changeType: params.changeType ?? "",
      }),
    },
    true,
  );
  return {
    list: Array.isArray(data?.list) ? data.list : [],
    total: Number(data?.total ?? 0),
    page: Number(data?.page ?? page),
    pageSize: Number(data?.pageSize ?? pageSize),
  };
}

async function apiSend<T>(
  path: string,
  init: RequestInit = {},
  requireAuth = false,
): Promise<T> {
  const current = await currentSettings();
  const base = resolveApiBase(current.apiBase);
  if (!base) throw new Error("请先在「设置」中配置服务端地址");
  if (requireAuth && !current.accessToken) {
    notifyAuthRequired("请先登录账号");
    throw new AuthRequiredError("请先登录账号");
  }
  const headers = new Headers(init.headers);
  if (current.deviceId) {
    headers.set("x-device-id", current.deviceId);
  }
  if (current.accessToken) {
    headers.set("authorization", `Bearer ${current.accessToken}`);
  }
  const response = await fetch(`${base}${path}`, { ...init, headers });
  let body: Envelope<T> | null = null;
  try {
    body = (await response.json()) as Envelope<T>;
  } catch {
    body = null;
  }

  if (response.status === 401) {
    if (current.accessToken) {
      await saveSettings({
        ...withoutView(current),
        accessToken: "",
        refreshToken: "",
      });
    }
    const msg = "登录已过期，请重新登录";
    notifyAuthRequired(msg);
    throw new AuthRequiredError(msg);
  }

  if (!response.ok || !body?.success) {
    throw new Error(body?.message || `请求失败 (${response.status})`);
  }
  return body.data;
}

export interface MergeResult {
  outputPath: string;
  filename: string;
  fileSize: number;
  mergedCount: number;
}

export function mergeVideos(
  sourcePaths: string[],
  outputName: string,
  deleteSourceIds: string[],
): Promise<MergeResult> {
  return invoke("merge_videos", { sourcePaths, outputName, deleteSourceIds });
}

export interface MediaFileInfo {
  path: string;
  filename: string;
  fileSize: number;
}

export interface LocalConvertResult {
  outputPath: string;
  filename: string;
  fileSize: number;
}

export interface PreparedAudioResult {
  tempPath: string;
  filename: string;
  fileSize: number;
  contentType: string;
}

export function pickMediaFile(filters: string[] = []): Promise<MediaFileInfo | null> {
  return invoke("pick_media_file", { filters });
}

export function extractAudioLocal(
  inputPath: string,
  format: "mp3" | "m4a" | "wav",
): Promise<LocalConvertResult> {
  return invoke("extract_audio_local", { inputPath, format });
}

export function videoToGifLocal(
  inputPath: string,
  startSec: number,
  durationSec: number,
  fps: number,
  width: number,
): Promise<LocalConvertResult> {
  return invoke("video_to_gif_local", {
    inputPath,
    startSec,
    durationSec,
    fps,
    width,
  });
}

export function prepareAudioForTranscribe(
  inputPath: string,
): Promise<PreparedAudioResult> {
  return invoke("prepare_audio_for_transcribe", { inputPath });
}

export function uploadFileToPresignedUrl(
  filePath: string,
  uploadUrl: string,
  contentType: string,
  removeAfter = true,
): Promise<void> {
  return invoke("upload_file_to_presigned_url", {
    filePath,
    uploadUrl,
    contentType,
    removeAfter,
  });
}

export interface GatewayTaskInfo {
  task_id: string;
  title?: string;
  task_type: string;
  status: string;
  percent: number;
  error_message?: string | null;
  task_result?: Record<string, unknown>;
  created_at: string;
  completed_at?: string | null;
}

export function enqueueGatewayParse(
  url: string,
): Promise<{ task_id: string; status: string }> {
  return apiSend(
    "/gateway/parse",
    {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ url }),
    },
    true,
  );
}

export function enqueueGatewayTranscribe(payload: {
  url: string;
  source: "link" | "upload";
  benefit_code: "video_to_text_link" | "audio_to_text";
  duration_sec?: number;
  file_mb?: number;
}): Promise<{ task_id: string; status: string }> {
  return apiSend(
    "/gateway/transcribe",
    {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(payload),
    },
    true,
  );
}

export function createGatewayUploadUrl(
  key: string,
  contentType: string,
): Promise<{ url: string; public_url: string; key: string }> {
  return apiSend(
    "/gateway/upload-url",
    {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ key, content_type: contentType }),
    },
    true,
  );
}

export function getGatewayTask(taskId: string): Promise<GatewayTaskInfo> {
  return apiSend<GatewayTaskInfo>(
    `/gateway/tasks/${encodeURIComponent(taskId)}`,
    {},
    true,
  );
}

export async function pollGatewayTask(
  taskId: string,
  opts?: {
    signal?: AbortSignal;
    onProgress?: (task: GatewayTaskInfo) => void;
    intervalMs?: number;
    maxAttempts?: number;
  },
): Promise<GatewayTaskInfo> {
  const intervalMs = opts?.intervalMs ?? 1500;
  const maxAttempts = opts?.maxAttempts ?? 240;
  for (let i = 0; i < maxAttempts; i += 1) {
    if (opts?.signal?.aborted) {
      throw new Error("任务轮询已取消");
    }
    const info = await getGatewayTask(taskId);
    opts?.onProgress?.(info);
    if (info.status === "completed") {
      return info;
    }
    if (info.status === "failed") {
      throw new Error(info.error_message || "云端处理失败");
    }
    await new Promise<void>((resolve, reject) => {
      const timer = window.setTimeout(resolve, intervalMs);
      opts?.signal?.addEventListener(
        "abort",
        () => {
          window.clearTimeout(timer);
          reject(new Error("任务轮询已取消"));
        },
        { once: true },
      );
    });
  }
  throw new Error("任务处理超时，请稍后重试");
}

// ─── 多平台直播间监控与录制 ──────────────────────────────────────────────

export interface LiveRoomSnapshot {
  id: string;
  platform: "douyin" | "bilibili" | "kuaishou" | "huya" | "xiaohongshu" | "tiktok" | string;
  webRid: string;
  sourceUrl: string;
  roomId: string;
  anchorName: string;
  title: string;
  tag: string;
  keywords: string;
  minGiftDiamond: number;
  accountId: string;
  accountName: string;
  recordMode: "none" | "video" | "audio" | string;
  transcribeMode: "none" | "after_live" | "realtime" | string;
  recordQuality: "origin" | "hd" | "sd" | "ld" | string;
  segmentMinutes: number;
  recording: boolean;
  recordPath?: string | null;
  recordDurationSec: number;
  recordBytes: number;
  status: "idle" | "polling" | "connecting" | "live" | "offline" | "error" | string;
  error?: string | null;
  viewerCount: number;
  chatCount: number;
  giftCount: number;
  diamondTotal: number;
  likeTotal: number;
  alertCount: number;
  lastEventAt: number;
  createdAt: number;
}

export interface LiveDashboardSnapshot {
  rooms: LiveRoomSnapshot[];
  totalRooms: number;
  liveRooms: number;
  recordingRooms: number;
  pollingRooms: number;
  totalChats: number;
  totalDiamonds: number;
  totalAlerts: number;
  diskFreeBytes: number;
}

export interface LiveRecordingRow {
  id: string;
  roomKey: string;
  anchorName: string;
  title: string;
  filePath: string;
  recordMode: "video" | "audio" | string;
  quality: "origin" | "hd" | "sd" | "ld" | string;
  durationSec: number;
  fileSize: number;
  status: string;
  startedAt: number;
  endedAt: number;
}

export interface LiveRecordPrefs {
  saveDir: string;
  defaultQuality: "origin" | "hd" | "sd" | "ld" | string;
  defaultSegmentMinutes: number;
  safeTsRemux: boolean;
  minFreeGb: number;
  notifyDesktop: boolean;
  notifyWebhookUrl: string;
  notifyOnLive: boolean;
  notifyOnEnd: boolean;
}

export interface LiveEventRow {
  id: number;
  roomKey: string;
  eventType: "chat" | "gift" | "social" | "member" | "like" | string;
  userId: string;
  userName: string;
  content: string;
  giftId: string;
  giftName: string;
  giftCount: number;
  diamondCount: number;
  isAlert: boolean;
  createdAt: number;
}

export interface LiveEventPush {
  roomKey: string;
  anchorName: string;
  eventType: string;
  userId: string;
  userName: string;
  content: string;
  giftId: string;
  giftName: string;
  giftCount: number;
  diamondCount: number;
  isAlert: boolean;
  createdAt: number;
}

export function liveGetDashboard(): Promise<LiveDashboardSnapshot> {
  return invoke("live_get_dashboard");
}

export function liveAddRooms(params: {
  inputs: string[];
  tag?: string;
  keywords?: string;
  minGiftDiamond?: number;
  accountId?: string;
  recordMode?: "none" | "video" | "audio";
  transcribeMode?: "none" | "after_live" | "realtime";
  recordQuality?: "origin" | "hd" | "sd" | "ld";
  segmentMinutes?: number;
  autoStart?: boolean;
}): Promise<LiveRoomSnapshot[]> {
  return invoke("live_add_rooms", {
    inputs: params.inputs,
    tag: params.tag ?? "",
    keywords: params.keywords ?? "",
    minGiftDiamond: params.minGiftDiamond ?? 0,
    accountId: params.accountId ?? "",
    recordMode: params.recordMode ?? "none",
    transcribeMode: params.transcribeMode ?? "none",
    recordQuality: params.recordQuality ?? "origin",
    segmentMinutes: params.segmentMinutes ?? 30,
    autoStart: params.autoStart ?? true,
  });
}

export function liveRemoveRoom(id: string): Promise<void> {
  return invoke("live_remove_room", { id });
}

export function liveUpdateRoomRules(params: {
  id: string;
  tag: string;
  keywords: string;
  minGiftDiamond: number;
  accountId: string;
  recordMode: "none" | "video" | "audio";
  transcribeMode: "none" | "after_live" | "realtime";
  recordQuality: "origin" | "hd" | "sd" | "ld";
  segmentMinutes: number;
}): Promise<LiveRoomSnapshot | null> {
  return invoke("live_update_room_rules", params);
}

export function liveToggleRecording(
  id: string,
  enable: boolean,
  mode?: "video" | "audio",
): Promise<void> {
  return invoke("live_toggle_recording", { id, enable, mode: mode ?? null });
}

export function liveListRecordings(params?: {
  roomKey?: string;
  limit?: number;
}): Promise<LiveRecordingRow[]> {
  return invoke("live_list_recordings", {
    roomKey: params?.roomKey ?? null,
    limit: params?.limit ?? 300,
  });
}

export function liveDeleteRecording(id: string, deleteFile = false): Promise<void> {
  return invoke("live_delete_recording", { id, deleteFile });
}

export function liveGetRecordPrefs(): Promise<LiveRecordPrefs> {
  return invoke("live_get_record_prefs");
}

export function liveSaveRecordPrefs(prefs: LiveRecordPrefs): Promise<LiveRecordPrefs> {
  return invoke("live_save_record_prefs", { prefs });
}

export function liveTestWebhook(url: string): Promise<void> {
  return invoke("live_test_webhook", { url });
}

export function liveStartRoom(id: string): Promise<void> {
  return invoke("live_start_room", { id });
}

export function liveStopRoom(id: string): Promise<void> {
  return invoke("live_stop_room", { id });
}

export function liveStartAll(): Promise<void> {
  return invoke("live_start_all");
}

export function liveStopAll(): Promise<void> {
  return invoke("live_stop_all");
}

export function liveFocusRoom(id: string | null): Promise<void> {
  return invoke("live_focus_room", { id });
}

export function liveListEvents(params?: {
  roomKey?: string;
  eventType?: string;
  alertsOnly?: boolean;
  limit?: number;
}): Promise<LiveEventRow[]> {
  return invoke("live_list_events", {
    roomKey: params?.roomKey ?? null,
    eventType: params?.eventType ?? null,
    alertsOnly: params?.alertsOnly ?? false,
    limit: params?.limit ?? 200,
  });
}

export function liveClearEvents(roomKey?: string): Promise<number> {
  return invoke("live_clear_events", { roomKey: roomKey ?? null });
}

export function liveExportEventsCsv(params?: {
  roomKey?: string;
  eventType?: string;
  alertsOnly?: boolean;
}): Promise<string | null> {
  return invoke("live_export_events_csv", {
    roomKey: params?.roomKey ?? null,
    eventType: params?.eventType ?? null,
    alertsOnly: params?.alertsOnly ?? false,
  });
}

export function onLiveSnapshot(
  handler: (snapshot: LiveDashboardSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<LiveDashboardSnapshot>("live://snapshot", (event) => handler(event.payload));
}

export function onLiveEvent(
  handler: (event: LiveEventPush) => void,
): Promise<UnlistenFn> {
  return listen<LiveEventPush>("live://event", (event) => handler(event.payload));
}

export interface DouyinLoginStatus {
  loggedIn: boolean;
  hasTtwid: boolean;
  cookieCount: number;
}

export function liveOpenDouyinLogin(): Promise<void> {
  return invoke("live_open_douyin_login");
}

export function liveSyncDouyinLogin(hideWindow = true): Promise<DouyinLoginStatus> {
  return invoke("live_sync_douyin_login", { hideWindow });
}

export function liveGetDouyinLoginStatus(): Promise<DouyinLoginStatus> {
  return invoke("live_get_douyin_login_status");
}

export interface DouyinAccount {
  id: string;
  nickname: string;
  status: string;
  createdAt: number;
  updatedAt: number;
}

export function douyinListAccounts(): Promise<DouyinAccount[]> {
  return invoke("douyin_list_accounts");
}

export function douyinSaveAccount(params?: {
  accountId?: string;
  nickname?: string;
}): Promise<DouyinAccount> {
  return invoke("douyin_save_account", {
    accountId: params?.accountId ?? null,
    nickname: params?.nickname ?? "",
  });
}

export function douyinRenameAccount(id: string, nickname: string): Promise<DouyinAccount | null> {
  return invoke("douyin_rename_account", { id, nickname });
}

export function douyinDeleteAccount(id: string): Promise<void> {
  return invoke("douyin_delete_account", { id });
}

// ─── 本地转文本队列（短剧 / 直播 / 本地文件） ────────────────────────────

export interface LiveRecordReady {
  roomKey: string;
  anchorName: string;
  title: string;
  filePath: string;
  mode: "after_live" | "realtime" | string;
}

export function onLiveRecordReady(
  handler: (payload: LiveRecordReady) => void,
): Promise<UnlistenFn> {
  return listen<LiveRecordReady>("live://record-ready", (event) => handler(event.payload));
}

export interface TranscribeTaskRow {
  id: string;
  sourceType: "drama" | "live" | "local" | string;
  sourceRef: string;
  title: string;
  filePath: string;
  durationSec: number;
  status: "queued" | "preparing" | "uploading" | "transcribing" | "completed" | "failed" | string;
  percent: number;
  transcript: string;
  segmentsJson: string;
  error?: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface EnqueueTranscribeItem {
  sourceType: "drama" | "live" | "local";
  sourceRef?: string;
  title: string;
  filePath: string;
}

export function transcribeListTasks(): Promise<TranscribeTaskRow[]> {
  return invoke("transcribe_list_tasks");
}

export function transcribeEnqueueTasks(items: EnqueueTranscribeItem[]): Promise<TranscribeTaskRow[]> {
  return invoke("transcribe_enqueue_tasks", { items });
}

export function transcribeUpdateTask(params: {
  id: string;
  status: string;
  percent: number;
  durationSec?: number | null;
  transcript?: string | null;
  segmentsJson?: string | null;
  error?: string | null;
}): Promise<TranscribeTaskRow | null> {
  return invoke("transcribe_update_task", {
    id: params.id,
    status: params.status,
    percent: params.percent,
    durationSec: params.durationSec ?? null,
    transcript: params.transcript ?? null,
    segmentsJson: params.segmentsJson ?? null,
    error: params.error ?? null,
  });
}

export function transcribeRemoveTask(id: string): Promise<void> {
  return invoke("transcribe_remove_task", { id });
}

export function transcribeClearCompleted(): Promise<number> {
  return invoke("transcribe_clear_completed");
}

export function transcribeExportText(
  defaultName: string,
  content: string,
  ext: "txt" | "srt" = "txt",
): Promise<string | null> {
  return invoke("transcribe_export_text", { defaultName, content, ext });
}

// ─── 本地 Whisper 引擎与离线转文本 ──────────────────────────────────────

export type TranscribeProvider = "cloud" | "tinyasr" | "local";

export interface WhisperConfig {
  provider: TranscribeProvider;
  activeModel: string;
  language: "zh" | "auto" | "en" | string;
  mirror: "hf-mirror" | "huggingface" | string;
  customBinaryPath: string;
}

export interface WhisperModelInfo {
  id: string;
  name: string;
  filename: string;
  sizeLabel: string;
  sizeBytes: number;
  desc: string;
  recommended: boolean;
  installed: boolean;
  fileSize: number;
  filePath: string;
}

export interface WhisperStatus {
  config: WhisperConfig;
  engineInstalled: boolean;
  enginePath: string;
  engineSource: string;
  platform: string;
  hardwareHint: string;
  hasHomebrew: boolean;
  modelsDir: string;
  models: WhisperModelInfo[];
  ready: boolean;
}

export interface WhisperDownloadProgress {
  target: string;
  status: "downloading" | "extracting" | "installing" | "completed" | "cancelled" | "failed" | string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  message: string;
}

export interface WhisperTranscribeProgress {
  taskId: string;
  percent: number;
}

export interface LocalTranscribeResult {
  text: string;
  segmentsJson: string;
  durationSec: number;
}

export function whisperGetStatus(): Promise<WhisperStatus> {
  return invoke("whisper_get_status");
}

export function whisperSaveConfig(config: WhisperConfig): Promise<WhisperStatus> {
  return invoke("whisper_save_config", { config });
}

export function whisperInstallEngine(): Promise<WhisperStatus> {
  return invoke("whisper_install_engine");
}

export function whisperDownloadModel(
  modelId: string,
  mirror?: string,
): Promise<WhisperStatus> {
  return invoke("whisper_download_model", { modelId, mirror: mirror ?? null });
}

export function whisperCancelDownload(target: string): Promise<boolean> {
  return invoke("whisper_cancel_download", { target });
}

export function whisperDeleteModel(filename: string): Promise<WhisperStatus> {
  return invoke("whisper_delete_model", { filename });
}

export function whisperPickBinary(): Promise<WhisperStatus | null> {
  return invoke("whisper_pick_binary");
}

export function whisperImportModel(): Promise<WhisperStatus | null> {
  return invoke("whisper_import_model");
}

export function transcribeLocalWhisper(
  taskId: string,
  inputPath: string,
): Promise<LocalTranscribeResult> {
  return invoke("transcribe_local_whisper", { taskId, inputPath });
}

export function onWhisperDownloadProgress(
  handler: (payload: WhisperDownloadProgress) => void,
): Promise<UnlistenFn> {
  return listen<WhisperDownloadProgress>("whisper://download-progress", (event) =>
    handler(event.payload),
  );
}

export function onWhisperTranscribeProgress(
  handler: (payload: WhisperTranscribeProgress) => void,
): Promise<UnlistenFn> {
  return listen<WhisperTranscribeProgress>("whisper://transcribe-progress", (event) =>
    handler(event.payload),
  );
}

// ─── 内置 TinyASR 极速离线与实时流式转文本 ────────────────────────────────

export interface TinyAsrConfig {
  activeModel: string;
  language: string;
  mirror: "hf-mirror" | "huggingface" | string;
  threads: number;
}

export interface TinyAsrModelInfo {
  id: string;
  name: string;
  filename: string;
  gzFilename: string;
  defaultLang: string;
  langs: string[];
  sizeLabel: string;
  sizeBytes: number;
  desc: string;
  recommended: boolean;
  installed: boolean;
  fileSize: number;
  filePath: string;
}

export interface TinyAsrStatus {
  config: TinyAsrConfig;
  engineVersion: number;
  hardwareHint: string;
  vadInstalled: boolean;
  modelsDir: string;
  models: TinyAsrModelInfo[];
  ready: boolean;
}

export interface TinyAsrDownloadProgress {
  target: string;
  status: "downloading" | "extracting" | "completed" | "cancelled" | "failed" | string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  message: string;
}

export interface LiveAsrSegment {
  start: number;
  end: number;
  text: string;
}

export interface LiveAsrCaptionEvent {
  roomKey: string;
  taskId: string;
  anchorName: string;
  active: boolean;
  committedSegments: LiveAsrSegment[];
  partialText: string;
  durationSec: number;
  error?: string | null;
}

export function tinyasrGetStatus(): Promise<TinyAsrStatus> {
  return invoke("tinyasr_get_status");
}

export function tinyasrSaveConfig(config: TinyAsrConfig): Promise<TinyAsrStatus> {
  return invoke("tinyasr_save_config", { config });
}

export function tinyasrDownloadModel(
  modelId: string,
  mirror?: string,
): Promise<TinyAsrStatus> {
  return invoke("tinyasr_download_model", { modelId, mirror: mirror ?? null });
}

export function tinyasrCancelDownload(target: string): Promise<boolean> {
  return invoke("tinyasr_cancel_download", { target });
}

export function tinyasrDeleteModel(filename: string): Promise<TinyAsrStatus> {
  return invoke("tinyasr_delete_model", { filename });
}

export function tinyasrImportModel(): Promise<TinyAsrStatus | null> {
  return invoke("tinyasr_import_model");
}

export function transcribeLocalTinyAsr(
  taskId: string,
  inputPath: string,
): Promise<LocalTranscribeResult> {
  return invoke("transcribe_local_tinyasr", { taskId, inputPath });
}

export function tinyasrGetLiveCaptions(): Promise<LiveAsrCaptionEvent[]> {
  return invoke("tinyasr_get_live_captions");
}

export function onTinyAsrDownloadProgress(
  handler: (payload: TinyAsrDownloadProgress) => void,
): Promise<UnlistenFn> {
  return listen<TinyAsrDownloadProgress>("tinyasr://download-progress", (event) =>
    handler(event.payload),
  );
}

export function onLiveAsrCaption(
  handler: (payload: LiveAsrCaptionEvent) => void,
): Promise<UnlistenFn> {
  return listen<LiveAsrCaptionEvent>("live://asr-caption", (event) => handler(event.payload));
}

export function onTranscribeLiveUpdated(
  handler: (taskId: string) => void,
): Promise<UnlistenFn> {
  return listen<string>("transcribe://live-updated", (event) => handler(event.payload));
}
