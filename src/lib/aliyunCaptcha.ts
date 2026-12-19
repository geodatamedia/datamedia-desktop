export type AliyunCaptchaConfig = {
  region: string;
  prefix: string;
  sceneId: string;
};

export type CaptchaCallbackResult = {
  captchaResult: boolean;
  bizResult: boolean;
  message?: string;
};

type PendingRun = {
  send: (captchaVerifyParam: string) => Promise<CaptchaCallbackResult>;
  resolve: (value: CaptchaCallbackResult) => void;
  reject: (err: Error) => void;
  message: string;
};

declare global {
  interface Window {
    AliyunCaptchaConfig?: { region: string; prefix: string };
    initAliyunCaptcha?: (options: Record<string, unknown>) => void;
  }
}

const SCRIPT_URL = "https://o.alicdn.com/captcha-frontend/aliyunCaptcha/AliyunCaptcha.js";
const MIN_GAP_MS = 2000;

let readyKey = "";
let readyPromise: Promise<void> | null = null;
let readyAt = 0;
let pending: PendingRun | null = null;

function ensureDom(): void {
  if (!document.getElementById("aliyun-captcha-trigger")) {
    const button = document.createElement("button");
    button.id = "aliyun-captcha-trigger";
    button.type = "button";
    button.tabIndex = -1;
    button.setAttribute("aria-hidden", "true");
    button.style.cssText =
      "position:fixed;left:0;top:0;width:320px;height:40px;opacity:0;z-index:-1;pointer-events:none;";
    document.body.appendChild(button);
  }
  if (!document.getElementById("aliyun-captcha-element")) {
    const element = document.createElement("div");
    element.id = "aliyun-captcha-element";
    document.body.appendChild(element);
  }
}

function waitForInit(timeoutMs = 8000): Promise<void> {
  if (window.initAliyunCaptcha) return Promise.resolve();
  return new Promise<void>((resolve, reject) => {
    const started = Date.now();
    const timer = window.setInterval(() => {
      if (window.initAliyunCaptcha) {
        window.clearInterval(timer);
        resolve();
      } else if (Date.now() - started > timeoutMs) {
        window.clearInterval(timer);
        reject(new Error("人机验证组件未能正确加载"));
      }
    }, 50);
  });
}

function loadScript(config: AliyunCaptchaConfig): Promise<void> {
  window.AliyunCaptchaConfig = { region: config.region || "cn", prefix: config.prefix };
  if (window.initAliyunCaptcha) return Promise.resolve();
  if (document.querySelector(`script[src="${SCRIPT_URL}"]`)) {
    return waitForInit();
  }
  return new Promise<void>((resolve, reject) => {
    const script = document.createElement("script");
    script.src = SCRIPT_URL;
    script.async = true;
    script.onload = () => waitForInit().then(resolve, reject);
    script.onerror = () => reject(new Error("人机验证脚本加载失败"));
    document.head.appendChild(script);
  });
}

function initWidget(config: AliyunCaptchaConfig): void {
  ensureDom();
  const rem = window.innerWidth < 360 ? Math.floor((window.innerWidth / 360) * 100) / 100 : 1;
  window.initAliyunCaptcha?.({
    SceneId: config.sceneId,
    mode: "popup",
    element: "#aliyun-captcha-element",
    button: "#aliyun-captcha-trigger",
    captchaVerifyCallback: async (captchaVerifyParam: string) => {
      const current = pending;
      if (!current) return { captchaResult: false, bizResult: false };
      try {
        const result = await current.send(captchaVerifyParam);
        current.message = result.message || "";
        return { captchaResult: result.captchaResult, bizResult: result.bizResult };
      } catch (err) {
        current.message = err instanceof Error ? err.message : "发送失败";
        return { captchaResult: true, bizResult: false };
      }
    },
    onBizResultCallback: (bizResult: boolean) => {
      const current = pending;
      pending = null;
      if (!current) return;
      if (bizResult) {
        current.resolve({ captchaResult: true, bizResult: true, message: current.message });
      } else {
        current.reject(new Error(current.message || "发送失败"));
      }
    },
    onClose: (reason: string) => {
      if (reason !== "userDismiss" || !pending) return;
      const current = pending;
      pending = null;
      current.reject(new Error("已取消验证"));
    },
    getInstance: () => undefined,
    slideStyle: { width: 360, height: 40 },
    language: "cn",
    rem,
  });
  readyAt = Date.now();
}

export function prepareDesktopAliyunCaptcha(config: AliyunCaptchaConfig): Promise<void> {
  if (typeof window === "undefined") return Promise.resolve();
  const key = `${config.region}:${config.prefix}:${config.sceneId}`;
  if (!readyPromise || readyKey !== key) {
    readyKey = key;
    readyPromise = loadScript(config)
      .then(() => {
        initWidget(config);
      })
      .catch((err: unknown) => {
        readyPromise = null;
        throw err;
      });
  }
  return readyPromise;
}

export async function runDesktopAliyunCaptcha(
  config: AliyunCaptchaConfig,
  send: (captchaVerifyParam: string) => Promise<CaptchaCallbackResult>,
): Promise<CaptchaCallbackResult> {
  await prepareDesktopAliyunCaptcha(config);
  const wait = MIN_GAP_MS - (Date.now() - readyAt);
  if (wait > 0) {
    await new Promise<void>((resolve) => window.setTimeout(resolve, wait));
  }
  if (pending) throw new Error("验证进行中，请稍候");

  return new Promise<CaptchaCallbackResult>((resolve, reject) => {
    const timer = window.setTimeout(() => {
      if (!pending) return;
      pending = null;
      reject(new Error("人机验证超时，请重试"));
    }, 120_000);

    pending = {
      send,
      message: "",
      resolve: (value) => {
        window.clearTimeout(timer);
        resolve(value);
      },
      reject: (err) => {
        window.clearTimeout(timer);
        reject(err);
      },
    };

    const button = document.getElementById("aliyun-captcha-trigger");
    if (!button) {
      pending = null;
      window.clearTimeout(timer);
      reject(new Error("人机验证组件未能正确加载"));
      return;
    }
    button.click();
  });
}
