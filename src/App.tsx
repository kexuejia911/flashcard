import { useCallback, useEffect, useState } from "react";
import { reviewQueue } from "./api";
import Review from "./Review";
import WordList from "./WordList";
import "./App.css";

type Tab = "words" | "review";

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
      </nav>

      {tab === "words" ? <WordList onChanged={refreshCount} /> : <Review onChanged={refreshCount} />}
    </main>
  );
}

export default App;
