import { useCallback, useEffect, useState } from "react";
import { reviewQueue } from "./api";
import Review from "./Review";
import StatsPage from "./Stats";
import WordList from "./WordList";
import "./App.css";

type Tab = "words" | "review" | "stats";

function App() {
  const [tab, setTab] = useState<Tab>("words");
  const [dueCount, setDueCount] = useState<number | null>(null);

  const refreshCount = useCallback(() => {
    reviewQueue()
      .then((q) => setDueCount(q.length))
      .catch(() => setDueCount(null));
  }, []);

  useEffect(refreshCount, [refreshCount, tab]);

  return (
    <main className="app">
      <nav className="tabs">
        <button className={tab === "words" ? "tab active" : "tab"} onClick={() => setTab("words")}>
          单词
        </button>
        <button className={tab === "review" ? "tab active" : "tab"} onClick={() => setTab("review")}>
          复习
          {dueCount !== null && dueCount > 0 && <span className="badge">{dueCount}</span>}
        </button>
        <button className={tab === "stats" ? "tab active" : "tab"} onClick={() => setTab("stats")}>
          统计
        </button>
      </nav>

      {tab === "words" && <WordList onChanged={refreshCount} />}
      {tab === "review" && <Review onChanged={refreshCount} />}
      {tab === "stats" && <StatsPage onChanged={refreshCount} />}
    </main>
  );
}

export default App;
