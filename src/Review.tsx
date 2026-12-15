import { useCallback, useEffect, useRef, useState } from "react";
import { ReviewItem, formatDuration, playWord, reviewQueue, reviewWord } from "./api";

type Rating = 1 | 2 | 3 | 4;

const BUTTONS: { rating: Rating; label: string; className: string }[] = [
  { rating: 1, label: "重来", className: "again" },
  { rating: 2, label: "困难", className: "hard" },
  { rating: 3, label: "良好", className: "good" },
  { rating: 4, label: "简单", className: "easy" },
];

const AUTO_PLAY_KEY = "review.autoPlay";

export default function Review({ onChanged }: { onChanged: () => void }) {
  const [queue, setQueue] = useState<ReviewItem[] | null>(null);
  const [revealed, setRevealed] = useState(false);
  const [doneCount, setDoneCount] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [autoPlay, setAutoPlay] = useState(() => localStorage.getItem(AUTO_PLAY_KEY) !== "0");

  useEffect(() => {
    reviewQueue()
      .then(setQueue)
      .catch((e) => setError(String(e)));
  }, []);

  const current = queue?.[0] ?? null;

  // 每出现一张卡（包括因"重来"再次出现的同一个词）自动读一遍
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    if (current && autoPlay) playWord(current.word);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.word.id, turn]);

  const rate = useCallback(
    async (rating: Rating) => {
      if (!current || !revealed || busy) return;
      setBusy(true);
      setError(null);
      try {
        const updated = await reviewWord(current.word.id, rating);
        setQueue((q) => {
          const rest = (q ?? []).slice(1);
          // 选"重来"的词放到队尾，这次复习里再练一遍
          return rating === 1 ? [...rest, updated] : rest;
        });
        if (rating !== 1) setDoneCount((n) => n + 1);
        setRevealed(false);
        setTurn((t) => t + 1);
        onChanged();
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(false);
      }
    },
    [current, revealed, busy, onChanged],
  );

  // 键盘：空格/回车 翻面，1-4 评分，R 重听
  const handler = useRef<(e: KeyboardEvent) => void>(() => {});
  handler.current = (e: KeyboardEvent) => {
    if (!current || e.repeat) return;
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      if (!revealed) setRevealed(true);
    } else if (["1", "2", "3", "4"].includes(e.key)) {
      rate(Number(e.key) as Rating);
    } else if (e.key === "r" || e.key === "R") {
      playWord(current.word);
    }
  };
  useEffect(() => {
    const listener = (e: KeyboardEvent) => handler.current(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  function toggleAutoPlay() {
    const next = !autoPlay;
    setAutoPlay(next);
    localStorage.setItem(AUTO_PLAY_KEY, next ? "1" : "0");
  }

  if (queue === null) {
    return <p className="empty">{error ?? "加载中…"}</p>;
  }

  if (!current) {
    return (
      <div className="review-done">
        {doneCount > 0 ? (
          <>
            <div className="big">🎉</div>
            <p>今天的复习完成了，共复习 {doneCount} 个单词。</p>
          </>
        ) : (
          <p>现在没有要复习的单词。去「单词」页添加一些吧。</p>
        )}
      </div>
    );
  }

  const w = current.word;
  return (
    <div className="review">
      <div className="review-bar">
        <span>
          剩余 <b>{queue.length}</b> · 已完成 <b>{doneCount}</b>
        </span>
        <label className="auto-play">
          <input type="checkbox" checked={autoPlay} onChange={toggleAutoPlay} />
          自动发音
        </label>
      </div>

      <div className="card">
        <div className="card-status">
          {w.srs === null ? "新词" : `已复习 ${w.srs.reps} 次${w.srs.lapses ? ` · 忘记 ${w.srs.lapses} 次` : ""}`}
        </div>
        <div className="card-word">{w.word}</div>
        <button className="play big-play" title="重听（R）" onClick={() => playWord(w)}>
          🔊
        </button>

        {revealed ? (
          <div className="card-back">
            {w.pos && <div className="card-pos">{w.pos}</div>}
            {w.note ? (
              <div className="card-note">{w.note}</div>
            ) : (
              !w.pos && <div className="card-empty">（没有填写词性和备注）</div>
            )}
          </div>
        ) : (
          <button className="reveal" onClick={() => setRevealed(true)}>
            显示答案 <kbd>空格</kbd>
          </button>
        )}
      </div>

      {revealed && (
        <div className="ratings">
          {BUTTONS.map((b, i) => (
            <button
              key={b.rating}
              className={`rate ${b.className}`}
              disabled={busy}
              onClick={() => rate(b.rating)}
            >
              <span className="rate-label">{b.label}</span>
              <span className="rate-next">{formatDuration(current.previews[i])}</span>
              <kbd>{b.rating}</kbd>
            </button>
          ))}
        </div>
      )}

      {error && <p className="msg error">{error}</p>}
    </div>
  );
}
