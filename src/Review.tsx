import { useCallback, useEffect, useRef, useState } from "react";
import {
  ReviewItem,
  Stats,
  formatDuration,
  getNewLimit,
  playWord,
  reviewQueue,
  reviewStats,
  reviewWord,
  speak,
} from "./api";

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

  // 队列空了再取一次统计，用来说明"新词名额用完了"
  const [stats, setStats] = useState<Stats | null>(null);
  const empty = queue !== null && queue.length === 0;
  useEffect(() => {
    if (empty) reviewStats().then(setStats, () => {});
  }, [empty]);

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

  // 键盘：空格/回车 翻面，1-4 评分，R 重听单词，E 朗读例句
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
    } else if ((e.key === "e" || e.key === "E") && revealed && current.word.example) {
      speak(current.word.example);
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
    const waiting = stats?.newWords ?? 0;
    return (
      <div className="review-done">
        {doneCount > 0 && (
          <>
            <div className="big">🎉</div>
            <p>今天的复习完成了，共复习 {doneCount} 个单词。</p>
          </>
        )}
        {waiting > 0 ? (
          <p className="hint">
            今天的新词名额（{getNewLimit()} 个）已经用完，还有 {waiting} 个新词明天再学。
            <br />
            想多学一些，可以在「统计」页调高每日新词上限。
          </p>
        ) : (
          doneCount === 0 && stats && <p>现在没有要复习的单词。去「单词」页添加一些吧。</p>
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
            {w.meaning ? (
              <div className="card-meaning">{w.meaning}</div>
            ) : (
              w.pos && <div className="card-pos">{w.pos}</div>
            )}
            {w.example && (
              <div className="card-example">
                <div className="card-example-en">
                  <span>
                    <Highlight text={w.example} word={w.word} />
                  </span>
                  <button className="mini-play" title="朗读例句（E）" onClick={() => speak(w.example)}>
                    🔊
                  </button>
                </div>
                {w.exampleZh && <div className="card-example-zh">{w.exampleZh}</div>}
              </div>
            )}
            {w.note && <div className="card-note">备注：{w.note}</div>}
            {!w.meaning && !w.pos && !w.example && !w.note && (
              <div className="card-empty">（还没有释义和例句，可以在「单词」页点「联网补全」）</div>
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

/** 例句里把单词（含 -s/-ed/-ing 等变形，粗略匹配词头）加粗 */
function Highlight({ text, word }: { text: string; word: string }) {
  const w = word.trim();
  const cut = w.replace(/e$/i, "");
  const stem = cut.length >= 3 ? cut : w;
  if (stem.length < 2) return <>{text}</>;
  const escaped = stem.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const parts = text.split(new RegExp(`(\\b${escaped}[a-z]*)`, "gi"));
  return (
    <>
      {parts.map((p, i) => (i % 2 === 1 ? <b key={i}>{p}</b> : p))}
    </>
  );
}
