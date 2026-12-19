import { theme, type ThemeConfig } from "antd";

export type ThemeMode = "dark" | "light";

const STORAGE_KEY = "datamedia.theme";

export function getInitialTheme(): ThemeMode {
  if (typeof window === "undefined") return "light";
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === "light" || saved === "dark") return saved;
  } catch {
    // ignore storage errors
  }
  return "light";
}

export function persistTheme(mode: ThemeMode) {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", mode);
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(STORAGE_KEY, mode);
    } catch {
      // ignore storage errors
    }
  }
}

export function buildAntTheme(mode: ThemeMode): ThemeConfig {
  const isDark = mode === "dark";

  return {
    algorithm: isDark ? theme.darkAlgorithm : theme.defaultAlgorithm,
    token: {
      colorPrimary: isDark ? "#8792ff" : "#5934c5",
      colorInfo: isDark ? "#8792ff" : "#5934c5",
      colorSuccess: isDark ? "#43c5a9" : "#2c9d77",
      colorWarning: isDark ? "#f0ad58" : "#c9781b",
      colorError: isDark ? "#ff7893" : "#d54765",
      colorLink: isDark ? "#aab2ff" : "#5934c5",
      colorBgLayout: isDark ? "#0b1224" : "#f9f5f1",
      colorBgContainer: isDark ? "#111b32" : "#ffffff",
      colorBgElevated: isDark ? "#17233e" : "#ffffff",
      colorBorder: isDark ? "#273858" : "#e2d9d3",
      colorBorderSecondary: isDark ? "#20304f" : "#ebe3de",
      colorText: isDark ? "#edf3ff" : "#2e2a42",
      colorTextSecondary: isDark ? "#9aaaca" : "#685f70",
      colorTextTertiary: isDark ? "#7181a3" : "#8b828f",
      borderRadius: 12,
      borderRadiusLG: 18,
      borderRadiusSM: 8,
      fontFamily:
        '"Inter", "PingFang SC", "HarmonyOS Sans SC", "MiSans", "Noto Sans SC", "Hiragino Sans GB", "Microsoft YaHei UI", ui-sans-serif, system-ui, sans-serif',
      controlHeight: 36,
    },
    components: {
      Button: {
        borderRadius: 12,
        primaryShadow: isDark
          ? "0 8px 20px rgba(135, 146, 255, 0.25)"
          : "0 8px 20px rgba(89, 52, 197, 0.22)",
      },
      Card: {
        borderRadiusLG: 18,
        paddingLG: 20,
      },
      Segmented: {
        trackBg: isDark ? "#17233e" : "#f3eee9",
        itemSelectedBg: isDark ? "#24365b" : "#ffffff",
        itemSelectedColor: isDark ? "#edf3ff" : "#5934c5",
        itemColor: isDark ? "#9aaaca" : "#685f70",
        itemHoverColor: isDark ? "#edf3ff" : "#2e2a42",
        borderRadius: 10,
      },
      Input: {
        borderRadius: 10,
      },
      Select: {
        borderRadius: 10,
      },
      Drawer: {
        colorBgElevated: isDark ? "#111b32" : "#fffdfb",
      },
      Tag: {
        borderRadiusSM: 6,
      },
    },
  };
}
