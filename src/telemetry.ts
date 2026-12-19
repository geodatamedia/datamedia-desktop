import {
  getSettings,
  getTelemetryMeta,
  isDesktop,
  postActionLogBatch,
  type ActionLogEventItem,
  type Page,
} from "./api";

const QUEUE_STORAGE_KEY = "datamedia.action_log.queue";
const DESKTOP_PLATFORM = "datamedia_desktop";
const MAX_QUEUE_SIZE = 200;
const BATCH_SIZE = 10;
const FLUSH_INTERVAL_MS = 5000;

const INTERACTIVE_SELECTOR = [
  "[data-track]",
  "button",
  "a[href]",
  "[role='button']",
  "[role='tab']",
  "[role='radio']",
  ".ant-segmented-item",
  ".ant-radio-button-wrapper",
  ".dm-drama-card",
  ".dm-nav-item",
  ".dm-ws-shortcut",
  ".dm-ws-gallery-card",
  ".dm-ws-recent-card",
  ".dm-ep-cell",
  ".dm-pill-btn",
].join(", ");

const SESSION_ID = (() => {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 12)
      : Math.random().toString(36).slice(2, 14);
  return `sess-${Date.now().toString(36)}-${rand}`;
})();

interface BufferedEvent {
  event_name: string;
  event_type: "click" | "page_view" | "action" | "lifecycle" | "error";
  page: string;
  target: string;
  label: string;
  props?: Record<string, unknown>;
  occurred_at_ms: number;
}

let queue: BufferedEvent[] = [];
let appVersion = "0.1.0";
let currentPageGetter: () => Page = () => "link";
let flushTimer: number | null = null;
let flushing = false;
let initialized = false;
let lastClickEl: WeakRef<Element> | null = null;
let lastClickTs = 0;

function loadPersistedQueue(): BufferedEvent[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(QUEUE_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.slice(-MAX_QUEUE_SIZE);
  } catch {
    return [];
  }
}

function persistQueue() {
  if (typeof window === "undefined") return;
  try {
    if (queue.length === 0) {
      window.localStorage.removeItem(QUEUE_STORAGE_KEY);
    } else {
      window.localStorage.setItem(
        QUEUE_STORAGE_KEY,
        JSON.stringify(queue.slice(-MAX_QUEUE_SIZE)),
      );
    }
  } catch {
    // ignore storage quota errors
  }
}

function cleanText(raw: string | null | undefined, maxLen = 80): string {
  if (!raw) return "";
  const compact = raw.replace(/\s+/g, " ").trim();
  if (compact.length <= maxLen) return compact;
  return compact.slice(0, maxLen);
}

function buildTargetName(el: Element): string {
  const explicit = el.getAttribute("data-track")?.trim();
  if (explicit) return explicit.slice(0, 120);

  const tag = el.tagName.toLowerCase();
  const id = el.getAttribute("id")?.trim();
  if (id) return `${tag}#${id}`.slice(0, 120);

  const classList = Array.from(el.classList).filter(
    (cls) =>
      cls.startsWith("dm-") ||
      cls === "ant-btn-primary" ||
      cls === "ant-segmented-item" ||
      cls === "ant-radio-button-wrapper",
  );
  if (classList.length > 0) {
    return `${tag}.${classList.slice(0, 2).join(".")}`.slice(0, 120);
  }
  return tag;
}

function extractClickLabel(el: Element): string {
  const explicit = el.getAttribute("data-track-label")?.trim();
  if (explicit) return cleanText(explicit, 120);

  const aria = el.getAttribute("aria-label")?.trim();
  if (aria) return cleanText(aria, 120);

  const title = el.getAttribute("title")?.trim();
  if (title) return cleanText(title, 120);

  // Never read raw form input values.
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
    return cleanText(el.name || el.type || el.tagName.toLowerCase(), 60);
  }

  const text = (el as HTMLElement).innerText || el.textContent || "";
  return cleanText(text, 80);
}

function extractClickProps(el: Element): Record<string, unknown> | undefined {
  const props: Record<string, unknown> = {
    tag: el.tagName.toLowerCase(),
  };
  const raw = el.getAttribute("data-track-props");
  if (raw) {
    try {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        Object.assign(props, parsed);
      }
    } catch {
      // ignore invalid JSON
    }
  }
  return props;
}

export function setTelemetryVersion(version: string) {
  if (version.trim()) {
    appVersion = version.trim();
  }
}

export function trackEvent(
  eventName: string,
  options: {
    eventType?: "click" | "page_view" | "action" | "lifecycle" | "error";
    page?: Page | string;
    target?: string;
    label?: string;
    props?: Record<string, unknown>;
    immediate?: boolean;
  } = {},
) {
  const name = eventName.trim().toLowerCase();
  if (!name) return;

  const item: BufferedEvent = {
    event_name: name,
    event_type: options.eventType ?? "action",
    page: String(options.page ?? currentPageGetter()),
    target: (options.target ?? "").slice(0, 128),
    label: cleanText(options.label, 200),
    props: options.props,
    occurred_at_ms: Date.now(),
  };

  queue.push(item);
  if (queue.length > MAX_QUEUE_SIZE) {
    queue = queue.slice(-MAX_QUEUE_SIZE);
  }
  persistQueue();

  if (options.immediate || queue.length >= BATCH_SIZE) {
    void flushTelemetry();
  }
}

function toActionLogItem(
  item: BufferedEvent,
  meta: { deviceId: string; osName: string; osArch: string },
): ActionLogEventItem {
  const page = item.page || "link";
  const workId =
    item.props && typeof item.props.workId === "string" && item.props.workId.trim()
      ? item.props.workId.trim()
      : "";
  return {
    module_name: `desktop_${page}`,
    action_name: item.event_name,
    data_name: (item.target || item.label || item.event_name).slice(0, 128),
    business_id: workId || SESSION_ID,
    remark: cleanText(item.label || item.target, 200),
    refer: `desktop://${page}`,
    content: {
      event_type: item.event_type,
      page,
      target: item.target,
      label: item.label,
      session_id: SESSION_ID,
      device_id: meta.deviceId,
      os_name: meta.osName,
      os_arch: meta.osArch,
      ...(item.props ? { props: item.props } : {}),
    },
    occurred_at_ms: item.occurred_at_ms,
  };
}

export async function flushTelemetry(keepalive = false): Promise<void> {
  if (flushing || queue.length === 0) return;
  flushing = true;
  const batch = queue.slice(0, 50);
  try {
    const meta = await getTelemetryMeta();
    if (!meta.deviceId) {
      return;
    }
    const ok = await postActionLogBatch(
      {
        visitor_id: meta.deviceId,
        version: appVersion,
        platform: DESKTOP_PLATFORM,
        events: batch.map((item) => toActionLogItem(item, meta)),
      },
      keepalive,
    );
    if (ok) {
      queue = queue.slice(batch.length);
      persistQueue();
    }
  } catch {
    // Telemetry must never surface errors to users.
  } finally {
    flushing = false;
  }
}

function handleDocumentClick(event: MouseEvent) {
  const rawTarget = event.target;
  if (!(rawTarget instanceof Element)) return;

  const interactive = rawTarget.closest(INTERACTIVE_SELECTOR);
  if (!interactive) return;

  // Dedupe rapid synthetic/bubbled duplicate click on identical node.
  const now = Date.now();
  if (lastClickEl?.deref() === interactive && now - lastClickTs < 120) {
    return;
  }
  lastClickEl = new WeakRef(interactive);
  lastClickTs = now;

  if (interactive.getAttribute("data-track-ignore") === "true") {
    return;
  }

  trackEvent("ui_click", {
    eventType: "click",
    page: currentPageGetter(),
    target: buildTargetName(interactive),
    label: extractClickLabel(interactive),
    props: extractClickProps(interactive),
  });
}

export function initTelemetry(opts: {
  version?: string;
  getPage: () => Page;
}): () => void {
  if (opts.version) setTelemetryVersion(opts.version);
  currentPageGetter = opts.getPage;

  if (initialized) {
    return () => undefined;
  }
  initialized = true;
  queue = [...loadPersistedQueue(), ...queue].slice(-MAX_QUEUE_SIZE);

  // Warm settings cache so deviceId is immediately available for first flush.
  if (isDesktop) {
    void getSettings().catch(() => undefined);
  }

  document.addEventListener("click", handleDocumentClick, true);

  const onVisibility = () => {
    if (document.visibilityState === "hidden") {
      void flushTelemetry(true);
    }
  };
  const onUnload = () => {
    void flushTelemetry(true);
  };

  document.addEventListener("visibilitychange", onVisibility);
  window.addEventListener("pagehide", onUnload);
  window.addEventListener("beforeunload", onUnload);

  flushTimer = window.setInterval(() => {
    void flushTelemetry(false);
  }, FLUSH_INTERVAL_MS);

  // Flush any buffered events from previous run.
  if (queue.length > 0) {
    void flushTelemetry(false);
  }

  return () => {
    initialized = false;
    document.removeEventListener("click", handleDocumentClick, true);
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("pagehide", onUnload);
    window.removeEventListener("beforeunload", onUnload);
    if (flushTimer !== null) {
      window.clearInterval(flushTimer);
      flushTimer = null;
    }
    void flushTelemetry(true);
  };
}
