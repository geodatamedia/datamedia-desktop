import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { useCallback, useRef, useState } from "react";

import { getSettings, isDesktop } from "./api";
import { errorText } from "./format";

const DISMISS_KEY = "datamedia.update.dismissed";

export interface AvailableUpdate {
  version: string;
  currentVersion: string;
  notes: string;
  publishedAt: string | null;
}

export type CheckOutcome =
  | { ok: true; available: boolean; stale?: boolean }
  | { ok: false; message: string };

function readDismissed(): string | null {
  try {
    return localStorage.getItem(DISMISS_KEY);
  } catch {
    return null;
  }
}

function writeDismissed(version: string) {
  try {
    localStorage.setItem(DISMISS_KEY, version);
  } catch {
    // 写不进本地存储时，下次启动再提示。
  }
}

function explain(error: unknown): string {
  const text = errorText(error);
  if (/development|debug build|dev mode|not available in dev/i.test(text)) {
    return "开发模式下不会连接更新服务器，安装包运行后才会检查新版本。";
  }
  if (/plugin\s+updater\s+not\s+found|updater.*not\s+configured|unknown\s+plugin/i.test(text)) {
    return "当前构建未配置自动更新源（社区自编译版），请前往发布页获取新版本。";
  }
  return text;
}

function describe(update: Update): AvailableUpdate {
  return {
    version: update.version,
    currentVersion: update.currentVersion,
    notes: update.body?.trim() ?? "",
    publishedAt: update.date ?? null,
  };
}

async function proxyUrl(): Promise<string | undefined> {
  try {
    const settings = await getSettings();
    const proxy = settings.effectiveProxy.trim();
    // 更新插件的 HTTP 客户端没有打开 SOCKS，只转发 http 代理。
    return proxy.startsWith("http://") || proxy.startsWith("https://") ? proxy : undefined;
  } catch {
    return undefined;
  }
}

export function useUpdater() {
  const updateRef = useRef<Update | null>(null);
  const requestRef = useRef(0);
  const busyRef = useRef(false);
  const [available, setAvailable] = useState<AvailableUpdate | null>(null);
  const [checked, setChecked] = useState(false);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [downloaded, setDownloaded] = useState(0);
  const [total, setTotal] = useState(0);
  const [open, setOpen] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  const retain = useCallback(async (next: Update | null) => {
    const previous = updateRef.current;
    updateRef.current = next;
    setAvailable(next ? describe(next) : null);
    if (previous && previous !== next) await previous.close().catch(() => undefined);
  }, []);

  const checkForUpdate = useCallback(
    async (interactive: boolean): Promise<CheckOutcome> => {
      if (busyRef.current) {
        setOpen(true);
        return { ok: true, available: updateRef.current !== null };
      }
      if (!isDesktop) {
        const message = "请在桌面端运行后再检查更新。";
        if (interactive) setCheckError(message);
        return { ok: false, message };
      }
      const requestId = ++requestRef.current;
      setChecking(true);
      if (interactive) setCheckError(null);
      try {
        const proxy = await proxyUrl();
        const found = await check(proxy ? { proxy, timeout: 20000 } : { timeout: 20000 });
        if (requestId !== requestRef.current) {
          if (found) await found.close().catch(() => undefined);
          return { ok: true, available: updateRef.current !== null, stale: true };
        }
        await retain(found);
        setChecked(true);
        if (!found) {
          if (interactive) setOpen(false);
          return { ok: true, available: false };
        }
        setCheckError(null);
        if (interactive || readDismissed() !== found.version) setOpen(true);
        return { ok: true, available: true };
      } catch (error) {
        if (requestId !== requestRef.current) {
          return { ok: true, available: updateRef.current !== null, stale: true };
        }
        const message = explain(error);
        if (interactive) setCheckError(message);
        return { ok: false, message };
      } finally {
        if (requestId === requestRef.current) setChecking(false);
      }
    },
    [retain],
  );

  const openDialog = useCallback(async (): Promise<CheckOutcome> => {
    if (updateRef.current) {
      setOpen(true);
      return { ok: true, available: true };
    }
    return checkForUpdate(true);
  }, [checkForUpdate]);

  const dismiss = useCallback(() => {
    const version = updateRef.current?.version;
    if (version) writeDismissed(version);
    setOpen(false);
  }, []);

  const install = useCallback(async () => {
    const update = updateRef.current;
    if (!update || busyRef.current) return;
    busyRef.current = true;
    setInstalling(true);
    setInstallError(null);
    setDownloaded(0);
    setTotal(0);
    setOpen(true);
    try {
      let received = 0;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          setTotal(event.data.contentLength ?? 0);
          received = 0;
          setDownloaded(0);
          return;
        }
        if (event.event === "Progress") {
          received += event.data.chunkLength;
          setDownloaded(received);
        }
      });
      await relaunch();
    } catch (error) {
      busyRef.current = false;
      setInstalling(false);
      setInstallError(explain(error));
    }
  }, []);

  return {
    available,
    checked,
    checking,
    installing,
    downloaded,
    total,
    open,
    checkError,
    installError,
    checkForUpdate,
    openDialog,
    dismiss,
    install,
  };
}
