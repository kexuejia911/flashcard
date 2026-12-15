import { useCallback, useEffect, useRef, useState } from "react";
import {
  Word,
  endOfToday,
  Stats,
  getNewLimit,
  playWord,
  reviewQueue,
  reviewStats,
  reviewWord,
  speak,
  undoReview,
} from "./api";

type Rating = 1 | 2 | 3 | 4;

const BUTTONS: { rating: Rating; label: string; className: string }[] = [
  { rating: 1, label: "重来", className: "again" },
  { rating: 2, label: "困难", className: "hard" },
  { rating: 3, label: "良好", className: "good" },
  { rating: 4, label: "简单", className: "easy" },
];

const AUTO_PLAY_KEY = "review.autoPlay";

/** 一次评分的记录，撤销用：评分前的单词，以及评分后它是否被放回了本轮队尾 */
interface Rated {
  before: Word;
  requeued: boolean;
}

export default function Review({ onChanged }: { onChanged: () => void }) {
  const [queue, setQueue] = useState<Word[] | null>(null);
  const [revealed, setRevealed] = useState(false);
  const [doneCount, setDoneCount] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [autoPlay, setAutoPlay] = useState(() => localStorage.getItem(AUTO_PLAY_KEY) !== "0");
  // 本次复习里的评分记录，可以一步步撤销
  const [history, setHistory] = useState<Rated[]>([]);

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
    if (current && autoPlay) playWord(current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.id, turn]);

  const rate = useCallback(
    async (rating: Rating) => {
      if (!current || !revealed || busy) return;
      setBusy(true);
      setError(null);
      try {
        const updated = await reviewWord(current.id, rating);
        // 今天之内又到期的词（学习 / 重学步骤里的）放回队尾，这一轮里再练
        const again = updated.dueAt !== null && updated.dueAt <= endOfToday();
        setQueue((q) => {
          const rest = (q ?? []).slice(1);
          return again ? [...rest, updated] : rest;
        });
        if (!again) setDoneCount((n) => n + 1);
        setHistory((h) => [...h, { before: current, requeued: again }]);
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

  /** 撤销上一次评分：恢复调度状态，这个词回到队首重新作答 */
  const undo = useCallback(async () => {
    const last = history[history.length - 1];
    if (!last || busy) return;
    setBusy(true);
    setError(null);
    try {
      const restored = await undoReview(last.before);
      setHistory((h) => h.slice(0, -1));
      setQueue((q) => {
        let rest = q ?? [];
        // 评分后被放回队尾的那份要拿掉，不然会出现两次
        if (last.requeued) {
          const i = rest.findIndex((x) => x.id === restored.id);
          if (i >= 0) rest = [...rest.slice(0, i), ...rest.slice(i + 1)];
        }
        return [restored, ...rest];
      });
      if (!last.requeued) setDoneCount((n) => n - 1);
      setRevealed(false);
      setTurn((t) => t + 1);
      onChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [history, busy, onChanged]);

  // 键盘：空格/回车 翻面，1-4 评分，R 重听单词，E 朗读例句，Ctrl+Z 撤销
  const handler = useRef<(e: KeyboardEvent) => void>(() => {});
  handler.current = (e: KeyboardEvent) => {
    if (e.repeat) return;
    if ((e.ctrlKey || e.metaKey) && (e.key === "z" || e.key === "Z")) {
      e.preventDefault();
      undo();
      return;
    }
    if (!current) return;
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      if (!revealed) setRevealed(true);
    } else if (["1", "2", "3", "4"].includes(e.key)) {
      rate(Number(e.key) as Rating);
    } else if (e.key === "r" || e.key === "R") {
      playWord(current);
    } else if ((e.key === "e" || e.key === "E") && revealed && current.example) {
      speak(current.example);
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
        {stats && stats.total === 0 && <p>还没有单词。去「单词」页添加一些，或者批量导入吧。</p>}
        {stats && stats.total > 0 && doneCount === 0 && <p>今天没有要复习的单词了。</p>}
        {waiting > 0 && (
          <p className="hint">
            今天的新词名额（{getNewLimit()} 个）已经用完，还有 {waiting} 个新词明天再学。
            <br />
            想多学一些，可以在「统计」页调高每日新词上限。
          </p>
        )}
        {stats && stats.forecast[1] > 0 && <p className="hint">明天有 {stats.forecast[1]} 个单词要复习。</p>}
        {history.length > 0 && (
          <button className="ghost" disabled={busy} onClick={undo}>
            撤销上一次评分 <kbd>Ctrl+Z</kbd>
          </button>
        )}
      </div>
    );
  }

  const w = current;
  return (
    <div className="review">
      <div className="review-bar">
        <span>
          剩余 <b>{queue.length}</b> · 已完成 <b>{doneCount}</b>
        </span>
        <div className="review-tools">
          <button
            className="ghost small"
            disabled={history.length === 0 || busy}
            title="撤销上一次评分（Ctrl+Z）"
            onClick={undo}
          >
            撤销
          </button>
          <label className="auto-play">
            <input type="checkbox" checked={autoPlay} onChange={toggleAutoPlay} />
            自动发音
          </label>
        </div>
      </div>

      <div className="card">
        <div className="card-status">
          <CardStatus w={w} />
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

      {/* 翻面前也占着位置（隐藏），翻面时卡片不会跳动 */}
      <div className={revealed ? "ratings" : "ratings hidden"} aria-hidden={!revealed}>
        {BUTTONS.map((b) => (
          <button
            key={b.rating}
            className={`rate ${b.className}`}
            disabled={busy || !revealed}
            tabIndex={revealed ? 0 : -1}
            onClick={() => rate(b.rating)}
          >
            <span className="rate-label">{b.label}</span>
            <kbd>{b.rating}</kbd>
          </button>
        ))}
      </div>

      {error && <p className="msg error">{error}</p>}
    </div>
  );
}

const PHASE_LABEL = {
  learning: "学习中",
  review: "复习",
  relearning: "重新学习",
};

function CardStatus({ w }: { w: Word }) {
  if (w.srs === null) return <span className="phase new">新词</span>;
  const s = w.srs;
  return (
    <>
      <span className={`phase ${s.phase}`}>{PHASE_LABEL[s.phase]}</span>
      已复习 {s.reps} 次{s.lapses ? ` · 忘记 ${s.lapses} 次` : ""}
    </>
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
  return <>{parts.map((p, i) => (i % 2 === 1 ? <b key={i}>{p}</b> : p))}</>;
}
