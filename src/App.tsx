import { getVersion } from "@tauri-apps/api/app";
import { Alert, App as AntApp } from "antd";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  fetchMe,
  getSettings,
  isDesktop,
  listDownloads,
  logoutAccount,
  onAuthChange,
  onAuthRequired,
  onDownloadEvent,
  type DownloadRow,
  type Page,
  type UserProfile,
} from "./api";
import LoginModal from "./components/LoginModal";
import Sidebar from "./components/Sidebar";
import UpdateModal from "./components/UpdateModal";
import { errorText } from "./format";
import { batchDownloadQueue } from "./lib/batchDownloadQueue";
import { transcribeQueue } from "./lib/transcribeQueue";
import DownloadList from "./pages/DownloadList";
import DouyinAccounts from "./pages/DouyinAccounts";
import Feed from "./pages/Feed";
import LinkParse from "./pages/LinkParse";
import LiveMonitor from "./pages/LiveMonitor";
import Profile from "./pages/Profile";
import SearchDownload from "./pages/SearchDownload";
import Settings, { type SettingsTab } from "./pages/Settings";
import CreditHistoryDrawer from "./pages/settings/CreditHistoryDrawer";
import TranscribeCenter from "./pages/TranscribeCenter";
import LocalMediaToolsPage from "./pages/tools/LocalMediaToolsPage";
import MediaParsePage from "./pages/tools/MediaParsePage";
import MediaTranscribePage from "./pages/tools/MediaTranscribePage";
import type { ThemeMode } from "./theme";
import { initTelemetry, setTelemetryVersion, trackEvent } from "./telemetry";
import { useUpdater, type CheckOutcome } from "./updater";

export default function App({
  themeMode,
  onToggleTheme,
}: {
  themeMode: ThemeMode;
  onToggleTheme: () => void;
}) {
  const [page, setPage] = useState<Page>("link");
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [creditHistoryOpen, setCreditHistoryOpen] = useState(false);
  const [visited, setVisited] = useState<Page[]>(["link"]);
  const [rows, setRows] = useState<DownloadRow[]>([]);
  const [speeds, setSpeeds] = useState<Record<string, number>>({});
  const [bootError, setBootError] = useState<string | null>(null);
  const [version, setVersion] = useState("0.1.0");

  const [authed, setAuthed] = useState(false);
  const [account, setAccount] = useState("");
  const [profile, setProfile] = useState<UserProfile | null>(null);
  const [authRevision, setAuthRevision] = useState(0);
  const [loginOpen, setLoginOpen] = useState(false);
  const [loginReason, setLoginReason] = useState<string | null>(null);
  const pendingActionRef = useRef<(() => void) | null>(null);
  const pageRef = useRef<Page>(page);

  const { message } = AntApp.useApp();
  const updater = useUpdater();

  const openLoginPrompt = useCallback((reason?: string, afterLogin?: () => void) => {
    if (afterLogin) pendingActionRef.current = afterLogin;
    setLoginReason(reason ?? null);
    setLoginOpen(true);
    trackEvent("login_open", {
      eventType: "action",
      page: pageRef.current,
      target: "auth.login_modal",
      props: reason ? { reason } : undefined,
    });
  }, []);

  const handleToggleTheme = useCallback(() => {
    const next: ThemeMode = themeMode === "dark" ? "light" : "dark";
    trackEvent("theme_toggle", {
      eventType: "action",
      page: pageRef.current,
      target: "sidebar.theme",
      props: { from: themeMode, to: next },
    });
    onToggleTheme();
  }, [onToggleTheme, themeMode]);

  const syncAuth = useCallback(async () => {
    if (!isDesktop) return;
    try {
      const current = await getSettings();
      const hasToken = Boolean(current.accessToken);
      setAuthed(hasToken);
      setAccount(current.account || "");
      if (hasToken) {
        try {
          setProfile(await fetchMe());
        } catch {
          // fetchMe errors (401 clears token via apiSend)
        }
      } else {
        setProfile(null);
      }
    } catch {
      // ignore settings read errors
    }
  }, []);

  function reportUpdate(outcome: CheckOutcome) {
    if (outcome.ok && outcome.stale) return;
    if (!outcome.ok) {
      message.error(outcome.message);
      return;
    }
    if (!outcome.available) message.success("当前已是最新版本");
  }

  function openPage(next: Page) {
    if (next !== page) {
      trackEvent("page_view", {
        eventType: "page_view",
        page: next,
        target: `page.${next}`,
        props: { from: page, to: next },
      });
    }
    pageRef.current = next;
    setPage(next);
    setVisited((current) => (current.includes(next) ? current : [...current, next]));
  }

  const remember = useCallback((row: DownloadRow) => {
    setRows((current) => [row, ...current.filter((item) => item.id !== row.id)]);
  }, []);

  async function reload() {
    if (!isDesktop) {
      setBootError("请在桌面端运行：npm run desktop");
      return;
    }
    try {
      setRows(await listDownloads());
      setBootError(null);
    } catch (error) {
      setBootError(errorText(error));
    }
  }

  useEffect(() => {
    const stop = initTelemetry({
      version,
      getPage: () => pageRef.current,
    });
    trackEvent("app_open", {
      eventType: "lifecycle",
      page: pageRef.current,
      target: "app.launch",
      props: { theme: themeMode, desktop: isDesktop },
      immediate: true,
    });
    return stop;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    batchDownloadQueue.setOnRowStarted(remember);
    void reload();
    void syncAuth();
    if (!isDesktop) return;
    void transcribeQueue.init();
    void getVersion()
      .then((resolved) => {
        setVersion(resolved);
        setTelemetryVersion(resolved);
      })
      .catch(() => undefined);

    const unsubAuth = onAuthChange(() => {
      setAuthRevision((r) => r + 1);
      void syncAuth();
    });
    const unsubPrompt = onAuthRequired((reason) => {
      openLoginPrompt(reason);
    });

    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void onDownloadEvent((event) => {
      if (event.kind === "progress") {
        setRows((current) =>
          current.map((row) =>
            row.id === event.id
              ? { ...row, completedBytes: event.completed, totalBytes: event.total || row.totalBytes }
              : row,
          ),
        );
        setSpeeds((current) => ({ ...current, [event.id]: event.speed }));
        return;
      }
      if (event.kind === "status") {
        setRows((current) => {
          const index = current.findIndex((row) => row.id === event.row.id);
          if (index === -1) return [event.row, ...current];
          const next = current.slice();
          next[index] = event.row;
          return next;
        });
        if (event.row.status !== "downloading") {
          setSpeeds((current) => ({ ...current, [event.row.id]: 0 }));
        }
        return;
      }
      setRows((current) => current.filter((row) => row.id !== event.id));
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
      unsubAuth();
      unsubPrompt();
    };
  }, [openLoginPrompt, remember, syncAuth]);

  useEffect(() => {
    if (!isDesktop) return;
    void updater.checkForUpdate(false);
  }, [updater.checkForUpdate]);

  const activeRows = useMemo(() => rows.filter((row) => row.status === "downloading"), [rows]);
  const activeCount = activeRows.length;
  const totalSpeed = useMemo(
    () => activeRows.reduce((sum, row) => sum + (speeds[row.id] ?? 0), 0),
    [activeRows, speeds],
  );

  return (
    <div className="dm-shell">
      <Sidebar
        page={page}
        settingsTab={settingsTab}
        hasUpdate={updater.available !== null}
        activeCount={activeCount}
        totalSpeed={totalSpeed}
        themeMode={themeMode}
        authed={authed}
        account={account}
        profile={profile}
        onNavigate={openPage}
        onOpenSettingsTab={(tab) => {
          setSettingsTab(tab);
          openPage("settings");
        }}
        onToggleTheme={handleToggleTheme}
        onOpenLogin={() => openLoginPrompt()}
        onOpenCreditHistory={() => setCreditHistoryOpen(true)}
        onLogout={() => {
          trackEvent("logout", {
            eventType: "action",
            page: pageRef.current,
            target: "auth.logout",
            immediate: true,
          });
          void logoutAccount().then(() => message.success("已退出登录"));
        }}
      />
      <LoginModal
        open={loginOpen}
        reason={loginReason}
        onClose={() => {
          pendingActionRef.current = null;
          setLoginOpen(false);
          setLoginReason(null);
        }}
        onSuccess={() => {
          setLoginOpen(false);
          setLoginReason(null);
          setAuthRevision((r) => r + 1);
          void syncAuth();
          trackEvent("login_success", {
            eventType: "action",
            page: pageRef.current,
            target: "auth.login",
            immediate: true,
          });
          const nextAction = pendingActionRef.current;
          pendingActionRef.current = null;
          nextAction?.();
        }}
      />
      <UpdateModal
        open={updater.open}
        available={updater.available}
        installing={updater.installing}
        downloaded={updater.downloaded}
        total={updater.total}
        installError={updater.installError}
        onInstall={() => void updater.install()}
        onDismiss={updater.dismiss}
      />

      <CreditHistoryDrawer
        open={creditHistoryOpen}
        profile={profile}
        onClose={() => setCreditHistoryOpen(false)}
      />

      <main className="dm-main">
        {bootError ? <Alert type="error" showIcon title={bootError} /> : null}
        <div className="dm-page">
          {visited.map((id) => (
            <div key={id} style={{ display: page === id ? "block" : "none" }}>
              {id === "feed" ? (
                <Feed
                  active={page === "feed"}
                  authed={authed}
                  authRevision={authRevision}
                  rows={rows}
                  onNavigate={openPage}
                  onStarted={remember}
                  onRequireLogin={openLoginPrompt}
                />
              ) : null}
              {id === "search" ? (
                <SearchDownload
                  active={page === "search"}
                  authed={authed}
                  authRevision={authRevision}
                  rows={rows}
                  onNavigate={openPage}
                  onStarted={remember}
                  onRequireLogin={openLoginPrompt}
                />
              ) : null}
              {id === "link" ? (
                <LinkParse
                  active={page === "link"}
                  authed={authed}
                  authRevision={authRevision}
                  rows={rows}
                  onNavigate={openPage}
                  onStarted={remember}
                  onRequireLogin={openLoginPrompt}
                />
              ) : null}
              {id === "live" ? (
                <LiveMonitor
                  active={page === "live"}
                  profile={profile}
                  onNavigate={openPage}
                  onOpenEngineSettings={() => {
                    setSettingsTab("transcribe");
                    openPage("settings");
                  }}
                />
              ) : null}
              {id === "douyin-accounts" ? <DouyinAccounts active={page === "douyin-accounts"} /> : null}
              {id === "list" ? <DownloadList rows={rows} speeds={speeds} onNavigate={openPage} /> : null}
              {id === "profile" ? (
                <Profile
                  active={page === "profile"}
                  authed={authed}
                  account={account}
                  profile={profile}
                  onRefreshProfile={syncAuth}
                  onOpenLogin={() => openLoginPrompt()}
                  onLogout={() => {
                    trackEvent("logout", {
                      eventType: "action",
                      page: pageRef.current,
                      target: "auth.logout",
                      immediate: true,
                    });
                    void logoutAccount().then(() => message.success("已退出登录"));
                  }}
                  onOpenTranscribeSettings={() => {
                    setSettingsTab("transcribe");
                    openPage("settings");
                  }}
                />
              ) : null}
              {id === "transcribe" ? (
                <TranscribeCenter
                  active={page === "transcribe"}
                  onOpenEngineSettings={() => {
                    setSettingsTab("transcribe");
                    openPage("settings");
                  }}
                />
              ) : null}
              {id === "media-parse" ? (
                <MediaParsePage
                  authed={authed}
                  authRevision={authRevision}
                  onNavigate={openPage}
                  onStarted={remember}
                  onRequireLogin={openLoginPrompt}
                />
              ) : null}
              {id === "media-transcribe" ? (
                <MediaTranscribePage
                  authed={authed}
                  onRequireLogin={openLoginPrompt}
                />
              ) : null}
              {id === "media-local" ? <LocalMediaToolsPage /> : null}
              {id === "settings" ? (
                <Settings
                  version={version}
                  available={updater.available}
                  checked={updater.checked}
                  checking={updater.checking}
                  installing={updater.installing}
                  checkError={updater.checkError}
                  authRevision={authRevision}
                  profile={profile}
                  activeTab={settingsTab}
                  onTabChange={setSettingsTab}
                  onCheck={() => void updater.checkForUpdate(true).then(reportUpdate)}
                  onOpenUpdate={() => void updater.openDialog().then(reportUpdate)}
                  onOpenLogin={() => openLoginPrompt()}
                  onOpenCreditHistory={() => setCreditHistoryOpen(true)}
                />
              ) : null}
            </div>
          ))}
        </div>
      </main>
    </div>
  );
}
