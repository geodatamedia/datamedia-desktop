import { forwardRef, useEffect, useImperativeHandle, useRef } from "react";

const SCRIPT_SRC =
  "https://www.recaptcha.net/recaptcha/api.js?onload=__dmRecaptchaOnLoad&render=explicit";

export const RECAPTCHA_SITE_KEY = (
  (import.meta.env.VITE_RECAPTCHA_SITE_KEY as string | undefined) ?? ""
).trim();

type Grecaptcha = {
  render: (
    el: HTMLElement,
    options: {
      sitekey: string;
      size: "invisible";
      badge: "inline";
      callback: (token: string) => void;
      "expired-callback": () => void;
      "error-callback": () => void;
    },
  ) => number;
  execute: (widgetId?: number) => void;
  reset: (widgetId?: number) => void;
};

declare global {
  interface Window {
    grecaptcha?: Grecaptcha;
    __dmRecaptchaOnLoad?: () => void;
  }
}

export type RecaptchaFieldHandle = {
  execute: () => Promise<string>;
  reset: () => void;
};

function loadRecaptcha(): Promise<void> {
  if (window.grecaptcha?.render) return Promise.resolve();
  return new Promise<void>((resolve) => {
    const previous = window.__dmRecaptchaOnLoad;
    window.__dmRecaptchaOnLoad = () => {
      previous?.();
      resolve();
    };
    if (!document.querySelector("script[data-dm-recaptcha]")) {
      const script = document.createElement("script");
      script.src = SCRIPT_SRC;
      script.async = true;
      script.dataset.dmRecaptcha = "1";
      document.head.appendChild(script);
    }
  });
}

export const RecaptchaField = forwardRef<RecaptchaFieldHandle, { siteKey: string }>(
  function RecaptchaField({ siteKey }, ref) {
    const host = useRef<HTMLDivElement>(null);
    const widgetId = useRef<number | null>(null);
    const resolveToken = useRef<((token: string) => void) | null>(null);
    const rejectToken = useRef<((error: Error) => void) | null>(null);

    useImperativeHandle(
      ref,
      () => ({
        execute() {
          if (!siteKey) return Promise.resolve("");
          return new Promise<string>((resolve, reject) => {
            if (widgetId.current == null || !window.grecaptcha) {
              reject(new Error("人机验证还没准备好"));
              return;
            }
            resolveToken.current = resolve;
            rejectToken.current = reject;
            window.grecaptcha.execute(widgetId.current);
          });
        },
        reset() {
          if (widgetId.current != null) window.grecaptcha?.reset(widgetId.current);
          resolveToken.current = null;
          rejectToken.current = null;
        },
      }),
      [siteKey],
    );

    useEffect(() => {
      if (!siteKey) return;
      let cancelled = false;
      void loadRecaptcha().then(() => {
        if (cancelled || !host.current || !window.grecaptcha || widgetId.current != null) return;
        widgetId.current = window.grecaptcha.render(host.current, {
          sitekey: siteKey,
          size: "invisible",
          badge: "inline",
          callback: (token) => {
            resolveToken.current?.(token);
            resolveToken.current = null;
            rejectToken.current = null;
          },
          "expired-callback": () => {
            rejectToken.current?.(new Error("人机验证已过期"));
            resolveToken.current = null;
            rejectToken.current = null;
          },
          "error-callback": () => {
            rejectToken.current?.(new Error("人机验证未通过"));
            resolveToken.current = null;
            rejectToken.current = null;
          },
        });
      });
      return () => {
        cancelled = true;
        widgetId.current = null;
      };
    }, [siteKey]);

    return <div ref={host} />;
  },
);
