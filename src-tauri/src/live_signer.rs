//! 单共享 WebView 签名器 + 抖音登录窗口：
//! 整个客户端只维护 1 个共享 WebView（加载 live.douyin.com 官方页面）：
//! - 平时隐藏运行，通过 window.byted_acrawler.frontierSign 为几百个 Rust 原生 WS 连接算 signature；
//! - 点击「登录抖音」时将其显示出来供扫码登录，关闭或同步时直接通过 cookies_for_url 提取完整 Cookie（含 HttpOnly sessionid/ttwid）。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dm_live::{LiveMonitorHub, SignFuture, WsSigner};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

pub const SIGNER_WINDOW_LABEL: &str = "live_signer";

const OK_PREFIX: &str = "__DM_SIG_OK__:";
const ERR_PREFIX: &str = "__DM_SIG_ERR__:";

// 静音并阻止隐藏签名/登录窗口自动播放抖音首页推荐直播流（既消除杂音又省 CPU/带宽）
const SILENCE_MEDIA_SCRIPT: &str = r#"
(function() {
  if (window.__DM_MEDIA_SILENCED__) return;
  window.__DM_MEDIA_SILENCED__ = true;
  try {
    const muteEl = (el) => {
      if (!el) return;
      try {
        el.muted = true;
        el.volume = 0;
        el.autoplay = false;
        if (!el.paused && typeof el.pause === 'function') el.pause();
      } catch (_) {}
    };
    const origPlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function() {
      muteEl(this);
      try {
        return Promise.resolve();
      } catch (_) {
        return origPlay.apply(this, arguments);
      }
    };
    const origResume = (window.AudioContext || window.webkitAudioContext)?.prototype?.resume;
    if (origResume) {
      const AC = window.AudioContext || window.webkitAudioContext;
      AC.prototype.resume = function() {
        try { this.suspend(); } catch (_) {}
        return Promise.resolve();
      };
      const origDest = Object.getOwnPropertyDescriptor(BaseAudioContext.prototype, 'destination');
      if (origDest && origDest.get) {
        // 保持 AudioContext 静音
      }
    }
    const sweep = () => {
      document.querySelectorAll('video, audio').forEach(muteEl);
    };
    document.addEventListener('play', (e) => muteEl(e.target), true);
    document.addEventListener('loadeddata', (e) => muteEl(e.target), true);
    setInterval(sweep, 1000);
  } catch (_) {}
})();
"#;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DouyinLoginStatus {
    pub logged_in: bool,
    pub has_ttwid: bool,
    pub cookie_count: usize,
}

pub struct TauriLiveSigner {
    app: AppHandle,
    hub: LiveMonitorHub,
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<Result<String, String>>>>>,
    sign_lock: Arc<tokio::sync::Mutex<()>>,
    seq: AtomicU64,
}

impl TauriLiveSigner {
    pub fn new(app: AppHandle, hub: LiveMonitorHub) -> Self {
        Self {
            app,
            hub,
            pending: Arc::new(Mutex::new(HashMap::new())),
            sign_lock: Arc::new(tokio::sync::Mutex::new(())),
            seq: AtomicU64::new(1),
        }
    }

    pub fn ensure_window(&self) -> Result<tauri::WebviewWindow, String> {
        if let Some(win) = self.app.get_webview_window(SIGNER_WINDOW_LABEL) {
            return Ok(win);
        }
        let url: url::Url = "https://live.douyin.com/"
            .parse()
            .map_err(|e: url::ParseError| e.to_string())?;
        let pending = Arc::clone(&self.pending);

        let win = WebviewWindowBuilder::new(&self.app, SIGNER_WINDOW_LABEL, WebviewUrl::External(url))
            .title("登录抖音直播（登录完成后直接关闭此窗口即可生效）")
            .inner_size(1080.0, 760.0)
            .visible(false)
            .skip_taskbar(true)
            .initialization_script(SILENCE_MEDIA_SCRIPT)
            .on_document_title_changed(move |_win, title| {
                if let Some(rest) = title.strip_prefix(OK_PREFIX) {
                    if let Some((req_id, sig)) = rest.split_once(':') {
                        if let Ok(mut map) = pending.lock() {
                            if let Some(tx) = map.remove(req_id) {
                                let _ = tx.send(Ok(sig.to_string()));
                            }
                        }
                    }
                } else if let Some(rest) = title.strip_prefix(ERR_PREFIX) {
                    if let Some((req_id, err)) = rest.split_once(':') {
                        if let Ok(mut map) = pending.lock() {
                            if let Some(tx) = map.remove(req_id) {
                                let _ = tx.send(Err(err.to_string()));
                            }
                        }
                    }
                }
            })
            .build()
            .map_err(|e| format!("创建抖音 WebView 失败: {e}"))?;

        // 用户关闭登录窗口时改为隐藏并自动同步 Cookie，保持签名器常驻
        let win_clone = win.clone();
        let hub_clone = self.hub.clone();
        win.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = win_clone.hide();
                if let Ok((cookie_header, _)) = extract_douyin_cookies(&win_clone) {
                    if !cookie_header.is_empty() {
                        let hub = hub_clone.clone();
                        tauri::async_runtime::spawn(async move {
                            hub.set_global_cookie(cookie_header).await;
                        });
                    }
                }
            }
        });

        Ok(win)
    }

    pub fn open_login_window(&self) -> Result<(), String> {
        let win = self.ensure_window()?;
        let _ = win.set_skip_taskbar(false);
        let _ = win.center();
        let _ = win.show();
        let _ = win.set_focus();
        Ok(())
    }

    pub async fn save_logged_in_account(
        &self,
        db: &dm_db::Database,
        account_id: Option<String>,
        nickname: String,
    ) -> Result<dm_db::DouyinAccountRow, String> {
        let win = self.ensure_window()?;
        let (cookie_header, status) = extract_douyin_cookies(&win)?;
        if !status.logged_in || cookie_header.is_empty() {
            return Err("未检测到已登录的抖音账号，请先在弹出的窗口中完成扫码登录".into());
        }
        let now = dm_db::now_ms();
        let existing = account_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .and_then(|id| db.get_douyin_account(id).ok().flatten());
        let id = existing
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| format!("dy-{now}"));
        let name = {
            let trimmed = nickname.trim();
            if !trimmed.is_empty() {
                trimmed.to_string()
            } else if let Some(prev) = &existing {
                prev.nickname.clone()
            } else {
                let count = db.list_douyin_accounts().map(|v| v.len()).unwrap_or(0);
                format!("抖音账号 {}", count + 1)
            }
        };
        let row = dm_db::DouyinAccountRow {
            id,
            nickname: name,
            cookie: cookie_header.clone(),
            status: "active".into(),
            created_at: existing.as_ref().map(|a| a.created_at).unwrap_or(now),
            updated_at: now,
        };
        db.upsert_douyin_account(&row).map_err(|e| e.to_string())?;
        self.hub.set_global_cookie(cookie_header).await;
        let _ = win.hide();
        Ok(row)
    }

    pub async fn sync_login_cookies(&self, hide_window: bool) -> Result<DouyinLoginStatus, String> {
        let win = self.ensure_window()?;
        let (cookie_header, status) = extract_douyin_cookies(&win)?;
        if !cookie_header.is_empty() {
            self.hub.set_global_cookie(cookie_header).await;
        }
        if hide_window {
            let _ = win.hide();
        }
        Ok(status)
    }

    pub async fn login_status(&self) -> DouyinLoginStatus {
        if let Some(win) = self.app.get_webview_window(SIGNER_WINDOW_LABEL) {
            if let Ok((cookie_header, status)) = extract_douyin_cookies(&win) {
                if !cookie_header.is_empty() && self.hub.global_cookie().await.is_empty() {
                    self.hub.set_global_cookie(cookie_header).await;
                }
                return status;
            }
        }
        let existing = self.hub.global_cookie().await;
        parse_cookie_status(&existing)
    }
}

fn extract_douyin_cookies(
    win: &tauri::WebviewWindow,
) -> Result<(String, DouyinLoginStatus), String> {
    let all_cookies = win
        .cookies()
        .map_err(|e| format!("读取抖音 Cookie 失败: {e}"))?;

    // 按域名优先级合并所有 *.douyin.com Cookie（live.douyin.com > .douyin.com > 其他子域）
    let mut best: HashMap<String, (u8, String)> = HashMap::new();
    for c in &all_cookies {
        let domain = c.domain().unwrap_or("").trim().to_ascii_lowercase();
        let clean_domain = domain.trim_start_matches('.');
        if clean_domain != "douyin.com" && !clean_domain.ends_with(".douyin.com") {
            continue;
        }
        let prio: u8 = if clean_domain == "live.douyin.com" {
            3
        } else if clean_domain == "douyin.com" {
            2
        } else {
            1
        };
        let name = c.name().to_string();
        let value = c.value().to_string();
        if value.is_empty() {
            continue;
        }
        best.entry(name)
            .and_modify(|(p, v)| {
                if prio >= *p {
                    *p = prio;
                    *v = value.clone();
                }
            })
            .or_insert((prio, value));
    }

    let mut pairs = Vec::with_capacity(best.len());
    let mut logged_in = false;
    let mut has_ttwid = false;

    for (name, (_, value)) in &best {
        if matches!(
            name.as_str(),
            "sessionid"
                | "sessionid_ss"
                | "sid_tt"
                | "sid_guard"
                | "uid_tt"
                | "uid_tt_ss"
                | "passport_auth_status"
                | "passport_auth_status_ss"
                | "LOGIN_STATUS"
        ) && !value.is_empty()
            && value != "0"
        {
            logged_in = true;
        }
        if name == "ttwid" && !value.is_empty() {
            has_ttwid = true;
        }
        pairs.push(format!("{name}={value}"));
    }

    let header = pairs.join("; ");
    let status = DouyinLoginStatus {
        logged_in,
        has_ttwid,
        cookie_count: best.len(),
    };
    Ok((header, status))
}

fn parse_cookie_status(cookie_header: &str) -> DouyinLoginStatus {
    let mut logged_in = false;
    let mut has_ttwid = false;
    let mut count = 0usize;
    for part in cookie_header.split(';') {
        if let Some((name, value)) = part.trim().split_once('=') {
            count += 1;
            let n = name.trim();
            let v = value.trim();
            if matches!(n, "sessionid" | "sessionid_ss" | "uid_tt" | "uid_tt_ss") && !v.is_empty() {
                logged_in = true;
            }
            if n == "ttwid" && !v.is_empty() {
                has_ttwid = true;
            }
        }
    }
    DouyinLoginStatus {
        logged_in,
        has_ttwid,
        cookie_count: count,
    }
}

impl WsSigner for TauriLiveSigner {
    fn sign<'a>(&'a self, x_ms_stub: &'a str) -> SignFuture<'a> {
        let stub = x_ms_stub.to_string();
        Box::pin(async move {
            let _guard = self.sign_lock.lock().await;
            let win = self.ensure_window()?;

            let req_id = format!("r{}", self.seq.fetch_add(1, Ordering::Relaxed));
            let (tx, rx) = oneshot::channel::<Result<String, String>>();
            {
                let mut map = self
                    .pending
                    .lock()
                    .map_err(|_| "签名器锁异常".to_string())?;
                map.insert(req_id.clone(), tx);
            }

            let req_json = serde_json::to_string(&req_id).unwrap_or_else(|_| "\"\"".into());
            let stub_json = serde_json::to_string(&stub).unwrap_or_else(|_| "\"\"".into());
            let script = format!(
                r#"(function() {{
  var reqId = {req_json};
  var stub = {stub_json};
  var deadline = Date.now() + 10000;
  function trySign() {{
    try {{
      var ac = window.byted_acrawler;
      if (ac && typeof ac.frontierSign === 'function') {{
        var res = ac.frontierSign({{ 'X-MS-STUB': stub }});
        var sig = '';
        if (typeof res === 'string') {{
          sig = res;
        }} else if (res && typeof res === 'object') {{
          sig = res['X-Bogus'] || res.signature || res.sig || '';
        }}
        if (sig) {{
          document.title = '{OK_PREFIX}' + reqId + ':' + sig;
          return;
        }}
      }}
      if (Date.now() < deadline) {{
        setTimeout(trySign, 200);
      }} else {{
        document.title = '{ERR_PREFIX}' + reqId + ':抖音签名模块(byted_acrawler)加载超时';
      }}
    }} catch (e) {{
      document.title = '{ERR_PREFIX}' + reqId + ':' + String(e && e.message ? e.message : e);
    }}
  }}
  trySign();
}})();"#
            );

            if let Err(e) = win.eval(&script) {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                return Err(format!("执行签名脚本失败: {e}"));
            }

            match tokio::time::timeout(Duration::from_secs(12), rx).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) => Err("签名通道已关闭".into()),
                Err(_) => {
                    if let Ok(mut map) = self.pending.lock() {
                        map.remove(&req_id);
                    }
                    Err("等待签名结果超时（12s）".into())
                }
            }
        })
    }
}
