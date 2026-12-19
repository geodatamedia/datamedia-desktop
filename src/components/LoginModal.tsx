import { LockOutlined, MailOutlined, MobileOutlined, UserOutlined } from "@ant-design/icons";
import { Alert, App, Button, Divider, Flex, Input, Modal, Segmented } from "antd";
import { useEffect, useRef, useState } from "react";

import {
  cancelGoogleLogin,
  getPublicAuthConfig,
  getSettings,
  isDesktop,
  loginAccount,
  loginWithGoogle,
  sendEmailCode,
  sendSmsCode,
  type Settings,
} from "../api";
import { errorText } from "../format";
import {
  prepareDesktopAliyunCaptcha,
  runDesktopAliyunCaptcha,
  type AliyunCaptchaConfig,
} from "../lib/aliyunCaptcha";
import {
  RecaptchaField,
  RECAPTCHA_SITE_KEY,
  type RecaptchaFieldHandle,
} from "./RecaptchaField";

function detectCodeChannel(raw: string): "phone" | "email" | null {
  const v = raw.trim();
  if (/^1[3-9]\d{9}$/.test(v)) return "phone";
  if (/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(v)) return "email";
  return null;
}

function requiresGoogleForEmail(email: string): boolean {
  const domain = email.trim().toLowerCase().split("@")[1] || "";
  return domain === "gmail.com" || domain === "googlemail.com";
}

function GoogleIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true" style={{ display: "block" }}>
      <path
        fill="#4285F4"
        d="M23.49 12.27c0-.79-.07-1.54-.19-2.27H12v4.51h6.47c-.29 1.48-1.14 2.73-2.4 3.58v3h3.86c2.26-2.09 3.56-5.17 3.56-8.82z"
      />
      <path
        fill="#34A853"
        d="M12 24c3.24 0 5.95-1.08 7.93-2.91l-3.86-3c-1.08.72-2.45 1.16-4.07 1.16-3.13 0-5.78-2.11-6.73-4.96H1.29v3.09C3.26 21.3 7.31 24 12 24z"
      />
      <path
        fill="#FBBC05"
        d="M5.27 14.29c-.25-.72-.38-1.49-.38-2.29s.14-1.57.38-2.29V6.62H1.29C.47 8.24 0 10.06 0 12s.47 3.76 1.29 5.38l3.98-3.09z"
      />
      <path
        fill="#EA4335"
        d="M12 4.75c1.77 0 3.35.61 4.6 1.8l3.42-3.42C17.95 1.19 15.24 0 12 0 7.31 0 3.26 2.7 1.29 6.62l3.98 3.09C6.22 6.86 8.87 4.75 12 4.75z"
      />
    </svg>
  );
}

export default function LoginModal({
  open,
  reason,
  onClose,
  onSuccess,
}: {
  open: boolean;
  reason?: string | null;
  onClose: () => void;
  onSuccess: () => void;
}) {
  const { message } = App.useApp();
  const [mode, setMode] = useState<"code" | "password">("code");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [aliyunCaptcha, setAliyunCaptcha] = useState<AliyunCaptchaConfig | null>(null);
  const [recaptchaSiteKey, setRecaptchaSiteKey] = useState(RECAPTCHA_SITE_KEY);
  const [googleClientId, setGoogleClientId] = useState("");
  const [googleBusy, setGoogleBusy] = useState(false);
  const [account, setAccount] = useState("");
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [cooldown, setCooldown] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const captchaRef = useRef<RecaptchaFieldHandle>(null);

  useEffect(() => {
    if (!open) {
      cancelGoogleLogin();
      setGoogleBusy(false);
      return;
    }
    setError(null);
    setPassword("");
    setCode("");
    setGoogleBusy(false);
    void getSettings()
      .then((s) => {
        setSettings(s);
        setAccount((prev) => prev || s.account || "");
        void getPublicAuthConfig(s.apiBase).then((cfg) => {
          setGoogleClientId(cfg.googleClientId || "");
          if (cfg.captcha) {
            setAliyunCaptcha(cfg.captcha);
            void prepareDesktopAliyunCaptcha(cfg.captcha).catch(() => undefined);
          } else {
            setAliyunCaptcha(null);
          }
          if (cfg.recaptchaSiteKey) {
            setRecaptchaSiteKey(cfg.recaptchaSiteKey);
          }
        });
      })
      .catch((err) => setError(errorText(err)));
  }, [open]);

  useEffect(() => {
    if (cooldown <= 0) return;
    const timer = window.setInterval(() => {
      setCooldown((prev) => (prev <= 1 ? 0 : prev - 1));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [cooldown]);

  const detectedChannel = detectCodeChannel(account);

  async function handleSendCode() {
    const trimmedTarget = account.trim();
    const channel = detectCodeChannel(trimmedTarget);
    if (!trimmedTarget || !channel) {
      setError("请输入有效的 11 位手机号或邮箱");
      return;
    }
    if (channel === "email" && requiresGoogleForEmail(trimmedTarget)) {
      setError("Gmail 邮箱请直接点击下方「使用 Google 账号登录」");
      return;
    }
    const sendFn = channel === "phone" ? sendSmsCode : sendEmailCode;
    setBusy(true);
    setError(null);
    try {
      let sentMessage =
        channel === "phone" ? "短信验证码已发送到你的手机" : "验证码已发送到你的邮箱";
      if (aliyunCaptcha) {
        const outcome = await runDesktopAliyunCaptcha(aliyunCaptcha, async (captchaVerifyParam) =>
          sendFn(settings?.apiBase || "", trimmedTarget, { captchaVerifyParam }),
        );
        if (outcome.message) sentMessage = outcome.message;
      } else {
        let token = "";
        if (recaptchaSiteKey) {
          const captcha = captchaRef.current;
          if (!captcha) {
            throw new Error("人机验证尚未准备就绪，请稍候");
          }
          token = await captcha.execute();
        }
        const res = await sendFn(settings?.apiBase || "", trimmedTarget, {
          recaptchaToken: token,
        });
        if (!res.bizResult) {
          throw new Error(res.message || "验证码发送失败");
        }
        if (res.message) sentMessage = res.message;
      }
      message.success(sentMessage);
      setCooldown(60);
    } catch (reasonErr) {
      setError(errorText(reasonErr));
    } finally {
      captchaRef.current?.reset();
      setBusy(false);
    }
  }

  async function handleSubmit() {
    const trimmedAccount = account.trim();
    if (!trimmedAccount) {
      setError(mode === "code" ? "请输入手机号或邮箱" : "请输入手机号、邮箱或用户名");
      return;
    }
    let loginType: "sms" | "email" | "password" = "password";
    if (mode === "code") {
      const channel = detectCodeChannel(trimmedAccount);
      if (!channel) {
        setError("请输入有效的 11 位手机号或邮箱");
        return;
      }
      if (!/^\d{4}$|^\d{6}$/.test(code.trim())) {
        setError("请输入 4 位或 6 位验证码");
        return;
      }
      loginType = channel === "phone" ? "sms" : "email";
    } else if (!password) {
      setError("请输入登录密码");
      return;
    }

    setBusy(true);
    setError(null);
    try {
      const current = settings ?? (await getSettings());
      await loginAccount(
        {
          downloadDir: current.downloadDir,
          proxyMode: current.proxyMode,
          proxyType: current.proxyType,
          proxyHost: current.proxyHost,
          proxyPort: current.proxyPort,
          proxyUsername: current.proxyUsername,
          proxyPassword: current.proxyPassword,
          maxConnections: Number(current.maxConnections),
          apiBase: current.apiBase,
          account: trimmedAccount,
          accessToken: current.accessToken,
          refreshToken: current.refreshToken,
          useCloudRelay: current.useCloudRelay,
        },
        {
          loginType,
          password: loginType === "password" ? password : "",
          code: loginType === "password" ? "" : code.trim(),
        },
      );
      message.success("登录成功");
      onSuccess();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleGoogleLogin() {
    if (busy || googleBusy) return;
    setGoogleBusy(true);
    setError(null);
    try {
      const current = settings ?? (await getSettings());
      let clientId = googleClientId.trim();
      if (!clientId) {
        const cfg = await getPublicAuthConfig(current.apiBase);
        clientId = cfg.googleClientId.trim();
        if (clientId) setGoogleClientId(clientId);
      }
      if (!clientId) {
        setError("当前环境暂未配置 Google 登录");
        return;
      }
      await loginWithGoogle(
        {
          downloadDir: current.downloadDir,
          proxyMode: current.proxyMode,
          proxyType: current.proxyType,
          proxyHost: current.proxyHost,
          proxyPort: current.proxyPort,
          proxyUsername: current.proxyUsername,
          proxyPassword: current.proxyPassword,
          maxConnections: Number(current.maxConnections),
          apiBase: current.apiBase,
          account: current.account,
          accessToken: current.accessToken,
          refreshToken: current.refreshToken,
          useCloudRelay: current.useCloudRelay,
        },
        clientId,
      );
      message.success("Google 登录成功");
      onSuccess();
    } catch (err) {
      const text = errorText(err);
      if (text !== "已取消 Google 登录") {
        setError(text);
      }
    } finally {
      setGoogleBusy(false);
    }
  }

  function handleModalClose() {
    cancelGoogleLogin();
    onClose();
  }

  const accountIcon =
    mode === "code" ? (
      detectedChannel === "email" || account.includes("@") ? (
        <MailOutlined style={{ color: "var(--dm-text-muted)" }} />
      ) : (
        <MobileOutlined style={{ color: "var(--dm-text-muted)" }} />
      )
    ) : (
      <UserOutlined style={{ color: "var(--dm-text-muted)" }} />
    );

  return (
    <Modal
      open={open}
      onCancel={handleModalClose}
      footer={null}
      width={420}
      centered
      destroyOnHidden
      title={null}
    >
      <Flex vertical gap={16} style={{ paddingTop: 4 }}>
        <Flex align="center" gap={12}>
          <div className="dm-brand-logo" style={{ width: 38, height: 38 }} aria-hidden="true">
            <svg width="24" height="24" viewBox="0 0 32 32" fill="none">
              <defs>
                <linearGradient id="dmLoginGrad" x1="8" y1="10" x2="24" y2="22" gradientUnits="userSpaceOnUse">
                  <stop offset="0%" stopColor="#FFAC4B" />
                  <stop offset="52%" stopColor="#FF8373" />
                  <stop offset="100%" stopColor="#FF689D" />
                </linearGradient>
              </defs>
              <path
                d="M8 21.5 14.2 10l3.1 6.2L20.2 10 24 21.5"
                stroke="url(#dmLoginGrad)"
                strokeWidth="2.9"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </div>
          <div>
            <div style={{ fontSize: 17, fontWeight: 700, color: "var(--dm-text)", lineHeight: 1.25 }}>
              登录 DataMedia 账号
            </div>
            <div style={{ fontSize: 12.5, color: "var(--dm-text-secondary)", marginTop: 2 }}>
              {reason || "支持手机号与邮箱登录，登录后可批量下载与合并整剧"}
            </div>
          </div>
        </Flex>

        <Segmented
          block
          value={mode}
          onChange={(v) => {
            setMode(v as "code" | "password");
            setError(null);
          }}
          options={[
            { label: "验证码登录", value: "code" },
            { label: "账号密码登录", value: "password" },
          ]}
        />

        {error ? <Alert type="error" showIcon message={error} /> : null}

        <Flex vertical gap={12}>
          <Input
            size="large"
            prefix={accountIcon}
            placeholder={mode === "code" ? "请输入手机号或邮箱" : "请输入手机号 / 邮箱 / 用户名"}
            value={account}
            disabled={busy}
            onChange={(e) => setAccount(e.target.value)}
            onPressEnter={() => void handleSubmit()}
          />

          {mode === "code" ? (
            <>
              {!aliyunCaptcha && recaptchaSiteKey ? (
                <RecaptchaField ref={captchaRef} siteKey={recaptchaSiteKey} />
              ) : null}
              <Flex gap={8}>
                <Input
                  size="large"
                  inputMode="numeric"
                  maxLength={6}
                  placeholder={detectedChannel === "email" ? "请输入邮箱验证码" : "请输入验证码"}
                  value={code}
                  disabled={busy}
                  onChange={(e) => setCode(e.target.value)}
                  onPressEnter={() => void handleSubmit()}
                />
                <Button
                  size="large"
                  disabled={busy || cooldown > 0 || !account.trim()}
                  onClick={() => void handleSendCode()}
                  style={{ flexShrink: 0, minWidth: 112 }}
                >
                  {cooldown > 0 ? `${cooldown}s 后重试` : "获取验证码"}
                </Button>
              </Flex>
            </>
          ) : (
            <Input.Password
              size="large"
              prefix={<LockOutlined style={{ color: "var(--dm-text-muted)" }} />}
              placeholder="请输入登录密码"
              value={password}
              disabled={busy}
              onChange={(e) => setPassword(e.target.value)}
              onPressEnter={() => void handleSubmit()}
            />
          )}
        </Flex>

        <Button type="primary" size="large" block loading={busy} disabled={googleBusy} onClick={() => void handleSubmit()}>
          {mode === "code" ? "登录 / 注册" : "立即登录"}
        </Button>

        {isDesktop ? (
          <>
            <Divider plain style={{ margin: "2px 0", fontSize: 12, color: "var(--dm-text-muted)" }}>
              或
            </Divider>
            <Button
              size="large"
              block
              icon={<GoogleIcon />}
              loading={googleBusy}
              disabled={busy}
              onClick={() => void handleGoogleLogin()}
            >
              {googleBusy ? "请在浏览器中完成 Google 登录…" : "使用 Google 账号登录"}
            </Button>
          </>
        ) : null}

        <Flex justify="flex-end" align="center" style={{ fontSize: 12, color: "var(--dm-text-muted)" }}>
          <button
            type="button"
            onClick={handleModalClose}
            style={{
              border: 0,
              background: "transparent",
              padding: 0,
              color: "inherit",
              cursor: "pointer",
              fontSize: 12,
            }}
          >
            暂不登录
          </button>
        </Flex>
      </Flex>
    </Modal>
  );
}
