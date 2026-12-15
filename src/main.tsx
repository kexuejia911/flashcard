import React from "react";
import ReactDOM from "react-dom/client";
// 英文用的两种字体（都是 OFL 开源字体，打包在本地，不联网），在设置里选：
// Literata 可变字重 + 光学尺寸，只要正体；Andika 只有 400 和 700 两种字重
import "@fontsource-variable/literata/opsz.css";
import "@fontsource/andika/400.css";
import "@fontsource/andika/700.css";
import App from "./App";
import { applyEnFont } from "./api";

applyEnFont();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
