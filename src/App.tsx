import { useCallback, useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { reviewQueue } from "./api";
import Review from "./Review";
import StatsPage from "./Stats";
import WordList from "./WordList";
import "./App.css";

type Tab = "words" | "review" | "stats";

/** 界面按 1100×820 设计；窗口更大（比如最大化）时整体等比放大，最多 1.6 倍 */
function useAutoZoom() {
  useEffect(() => {
    let zoom = 1;
    const fit = () => {
      // innerWidth 是缩放后的尺寸，乘回去得到窗口实际大小
      const w = window.innerWidth * zoom;
      const h = window.innerHeight * zoom;
      const raw = Math.min(Math.max(Math.min(w / 1100, h / 820), 1), 1.6);
      const next = Math.round(raw * 20) / 20;
      if (next !== zoom) {
        zoom = next;
        getCurrentWebview().setZoom(next).catch(() => {});
      }
    };
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, []);
}

function App() {
  // 打开软件先进复习页：每天来就是为了复习
  const [tab, setTab] = useState<Tab>("review");
  const [dueCount, setDueCount] = useState<number | null>(null);
  useAutoZoom();

  const refreshCount = useCallback(() => {
    reviewQueue()
      .then((q) => setDueCount(q.length))
      .catch(() => setDueCount(null));
  }, []);

  useEffect(refreshCount, [refreshCount, tab]);

  return (
    <div className="shell">
      <header className="topbar">
        <div className="topbar-inner">
          <span className="brand">Flashcard</span>
          <nav className="tabs">
            <button className={tab === "review" ? "tab active" : "tab"} onClick={() => setTab("review")}>
              复习
              {dueCount !== null && dueCount > 0 && <span className="badge">{dueCount}</span>}
            </button>
            <button className={tab === "words" ? "tab active" : "tab"} onClick={() => setTab("words")}>
              单词
            </button>
            <button className={tab === "stats" ? "tab active" : "tab"} onClick={() => setTab("stats")}>
              统计
            </button>
          </nav>
        </div>
      </header>

      <main className={`page page-${tab}`}>
        {tab === "words" && <WordList onChanged={refreshCount} />}
        {tab === "review" && <Review onChanged={refreshCount} />}
        {tab === "stats" && <StatsPage onChanged={refreshCount} />}
      </main>
    </div>
  );
}

export default App;
