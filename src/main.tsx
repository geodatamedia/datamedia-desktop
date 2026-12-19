import { App as AntApp, ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";

import App from "./App";
import "antd/dist/reset.css";
import "./global.css";
import { buildAntTheme, getInitialTheme, persistTheme, type ThemeMode } from "./theme";

function Root() {
  const [mode, setMode] = useState<ThemeMode>(() => getInitialTheme());

  useEffect(() => {
    persistTheme(mode);
  }, [mode]);

  return (
    <ConfigProvider locale={zhCN} theme={buildAntTheme(mode)}>
      <AntApp style={{ height: "100%" }}>
        <App themeMode={mode} onToggleTheme={() => setMode((prev) => (prev === "dark" ? "light" : "dark"))} />
      </AntApp>
    </ConfigProvider>
  );
}

const root = document.getElementById("root");
if (!root) {
  throw new Error("缺少 #root");
}
createRoot(root).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
