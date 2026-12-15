import { useCallback, useEffect, useRef, useState } from "react";
import {
  Word,
  endOfToday,
  Stats,
  getAutoPlay,
  getNewLimit,
  isLeech,
  playWord,
  reviewQueue,
  reviewStats,
  reviewWord,
  setWordFlags,
  shownMeaning,
  speak,
  undoReview,
} from "./api";
import { plural, t, trError } from "./i18n";
import MeaningSwitch, { useMeaningLang } from "./MeaningSwitch";

type Rating = 1 | 2 | 3 | 4;

const BUTTONS: { rating: Rating; label: () => string; className: string }[] = [
  { rating: 1, label: () => t("重来", "Again"), className: "again" },
  { rating: 2, label: () => t("困难", "Hard"), className: "hard" },
  { rating: 3, label: () => t("良好", "Good"), className: "good" },
  { rating: 4, label: () => t("简单", "Easy"), className: "easy" },
];

/** 一步操作的记录，撤销用：评分（记下评分前的单词、评分后是否放回了本轮队尾）或暂停 */
type Rated = { kind: "rate"; before: Word; requeued: boolean } | { kind: "suspend"; before: Word };

export default function Review({ onChanged }: { onChanged: () => void }) {
  const [queue, setQueue] = useState<Word[] | null>(null);
  const [revealed, setRevealed] = useState(false);
  const [doneCount, setDoneCount] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 本次复习里的评分记录，可以一步步撤销
  const [history, setHistory] = useState<Rated[]>([]);
  const [meaningLang, setMeaningLang] = useMeaningLang();

  useEffect(() => {
    reviewQueue()
      .then(setQueue)
      .catch((e) => setError(trError(e)));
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
    if (current && getAutoPlay()) playWord(current);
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
        setHistory((h) => [...h, { kind: "rate", before: current, requeued: again }]);
        setRevealed(false);
        setTurn((t) => t + 1);
        onChanged();
      } catch (e) {
        setError(trError(e));
      } finally {
        setBusy(false);
      }
    },
    [current, revealed, busy, onChanged],
  );

  /** 撤销上一步（评分或暂停）：恢复原状，这个词回到队首重新作答 */
  const undo = useCallback(async () => {
    const last = history[history.length - 1];
    if (!last || busy) return;
    setBusy(true);
    setError(null);
    try {
      const restored =
        last.kind === "rate"
          ? await undoReview(last.before)
          : await setWordFlags(last.before.id, { suspended: false });
      const requeued = last.kind === "rate" && last.requeued;
      setHistory((h) => h.slice(0, -1));
      setQueue((q) => {
        let rest = q ?? [];
        // 评分后被放回队尾的那份要拿掉，不然会出现两次
        if (requeued) {
          const i = rest.findIndex((x) => x.id === restored.id);
          if (i >= 0) rest = [...rest.slice(0, i), ...rest.slice(i + 1)];
        }
        return [restored, ...rest];
      });
      if (last.kind === "rate" && !last.requeued) setDoneCount((n) => n - 1);
      setRevealed(false);
      setTurn((t) => t + 1);
      onChanged();
    } catch (e) {
      setError(trError(e));
    } finally {
      setBusy(false);
    }
  }, [history, busy, onChanged]);

  /** 星标 / 取消星标当前词，不影响复习 */
  const toggleFlag = useCallback(async () => {
    if (!current) return;
    try {
      const updated = await setWordFlags(current.id, { flagged: !current.flagged });
      setQueue((q) => (q ?? []).map((x) => (x.id === updated.id ? { ...x, flagged: updated.flagged } : x)));
      onChanged();
    } catch (e) {
      setError(trError(e));
    }
  }, [current, onChanged]);

  /** 暂停当前词：从这一轮里拿掉，以后也不再出现（可撤销，或在单词页恢复） */
  const suspend = useCallback(async () => {
    if (!current || busy) return;
    setBusy(true);
    setError(null);
    try {
      await setWordFlags(current.id, { suspended: true });
      setQueue((q) => (q ?? []).filter((x) => x.id !== current.id));
      setHistory((h) => [...h, { kind: "suspend", before: current }]);
      setRevealed(false);
      setTurn((t) => t + 1);
      onChanged();
    } catch (e) {
      setError(trError(e));
    } finally {
      setBusy(false);
    }
  }, [current, busy, onChanged]);

  // 键盘：空格/回车 翻面，1-4 评分，R 重听单词，E 朗读例句，M 星标，S 暂停，L 切换释义中英文，Ctrl+Z 撤销
  const handler = useRef<(e: KeyboardEvent) => void>(() => {});
  handler.current = (e: KeyboardEvent) => {
    if (e.repeat) return;
    if ((e.ctrlKey || e.metaKey) && (e.key === "z" || e.key === "Z")) {
      e.preventDefault();
      undo();
      return;
    }
    if (!current || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      if (!revealed) setRevealed(true);
    } else if (["1", "2", "3", "4"].includes(e.key)) {
      rate(Number(e.key) as Rating);
    } else if (e.key === "r" || e.key === "R") {
      playWord(current);
    } else if ((e.key === "e" || e.key === "E") && revealed && current.example) {
      speak(current.example);
    } else if (e.key === "m" || e.key === "M") {
      toggleFlag();
    } else if (e.key === "s" || e.key === "S") {
      suspend();
    } else if (e.key === "l" || e.key === "L") {
      setMeaningLang(meaningLang === "zh" ? "en" : "zh");
    }
  };
  useEffect(() => {
    const listener = (e: KeyboardEvent) => handler.current(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  if (queue === null) {
    return <p className="empty">{error ?? t("加载中…", "Loading…")}</p>;
  }

  if (!current) {
    const waiting = stats?.newWords ?? 0;
    return (
      <div className="review-done">
        {doneCount > 0 && (
          <>
            <div className="big">🎉</div>
            <p>
              {t(
                `今天的复习完成了，共复习 ${doneCount} 个单词。`,
                `All done for today! You reviewed ${plural(doneCount, "word")}.`,
              )}
            </p>
          </>
        )}
        {stats && stats.total === 0 && (
          <p>
            {t(
              "还没有单词。去「单词」页添加一些，或者批量导入吧。",
              "No words yet. Add some on the Words page, or import a list.",
            )}
          </p>
        )}
        {stats && stats.total > 0 && doneCount === 0 && (
          <p>{t("今天没有要复习的单词了。", "Nothing left to review today.")}</p>
        )}
        {waiting > 0 && (
          <p className="hint">
            {t(
              `今天的新词名额（${getNewLimit()} 个）已经用完，还有 ${waiting} 个新词明天再学。`,
              `Today's new-word limit (${getNewLimit()}) is used up; ${plural(waiting, "new word")} will come tomorrow.`,
            )}
            <br />
            {t(
              "想多学一些，可以在「设置」页调高每日新词上限。",
              "To learn more, raise the daily new-word limit on the Settings page.",
            )}
          </p>
        )}
        {stats && stats.forecast[1] > 0 && (
          <p className="hint">
            {t(
              `明天有 ${stats.forecast[1]} 个单词要复习。`,
              `${plural(stats.forecast[1], "word")} due tomorrow.`,
            )}
          </p>
        )}
        {history.length > 0 && (
          <button className="ghost" disabled={busy} onClick={undo}>
            {t("撤销上一步", "Undo")} <kbd>Ctrl+Z</kbd>
          </button>
        )}
      </div>
    );
  }

  const w = current;
  const meaning = shownMeaning(w, meaningLang);
  return (
    <div className="review">
      <div className="review-bar">
        <span>
          {t("剩余", "Left")} <b>{queue.length}</b> · {t("已完成", "Done")} <b>{doneCount}</b>
        </span>
        <div className="review-tools">
          <button
            className="ghost small"
            disabled={history.length === 0 || busy}
            title={t("撤销上一步（Ctrl+Z）", "Undo last step (Ctrl+Z)")}
            onClick={undo}
          >
            {t("撤销", "Undo")}
          </button>
          <MeaningSwitch lang={meaningLang} onChange={setMeaningLang} hint={t("（L）", " (L)")} />
        </div>
      </div>

      <div className="card">
        <div className="card-top">
          <div className="card-status">
            <CardStatus w={w} />
          </div>
          <div className="card-actions">
            <button
              className={w.flagged ? "star on" : "star"}
              title={w.flagged ? t("取消星标（M）", "Unstar (M)") : t("加星标（M）", "Star (M)")}
              onClick={toggleFlag}
            >
              {w.flagged ? "★" : "☆"}
            </button>
            <button
              className="ghost small"
              title={t("暂停这个词：以后不再出现在复习里（S）", "Suspend: stop showing this word in reviews (S)")}
              onClick={suspend}
            >
              {t("暂停", "Suspend")}
            </button>
          </div>
        </div>
        <div className="card-word">{w.word}</div>
        {w.phonetic && <div className="card-phonetic">/{w.phonetic}/</div>}
        <button className="play big-play" title={t("重听（R）", "Replay (R)")} onClick={() => playWord(w)}>
          🔊
        </button>

        {revealed ? (
          <div className="card-back">
            {meaning.text ? (
              <div className="card-meaning">
                {meaning.text}
                {meaning.fallback && (
                  <div className="meaning-fallback">{t("（词库里没有英文释义）", "(no English definition)")}</div>
                )}
              </div>
            ) : (
              w.pos && <div className="card-pos">{w.pos}</div>
            )}
            {w.example && (
              <div className="card-example">
                <div className="card-example-en">
                  <span>
                    <Highlight text={w.example} word={w.word} />
                  </span>
                  <button className="mini-play" title={t("朗读例句（E）", "Read example (E)")} onClick={() => speak(w.example)}>
                    🔊
                  </button>
                </div>
                {w.exampleZh && meaningLang === "zh" && <div className="card-example-zh">{w.exampleZh}</div>}
              </div>
            )}
            {w.note && (
              <div className="card-note">
                {t("备注：", "Note: ")}
                {w.note}
              </div>
            )}
            {isLeech(w) && (
              <div className="card-leech">
                {t(
                  `这个词已经忘了 ${w.srs?.lapses} 次。可以在「单词」页给它加个备注、换个好记的例句，或者先暂停。`,
                  `You've forgotten this word ${w.srs?.lapses} times. Try adding a note or a memorable example on the Words page, or suspend it for now.`,
                )}
              </div>
            )}
            {!meaning.text && !w.pos && !w.example && !w.note && (
              <div className="card-empty">
                {t("（还没有释义，可以在「单词」页编辑时自己填）", "(No definition yet — you can add one on the Words page)")}
              </div>
            )}
          </div>
        ) : (
          <button className="reveal" onClick={() => setRevealed(true)}>
            {t("显示答案", "Show answer")} <kbd>{t("空格", "Space")}</kbd>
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
            <span className="rate-label">{b.label()}</span>
            <kbd>{b.rating}</kbd>
          </button>
        ))}
      </div>

      {error && <p className="msg error">{error}</p>}
    </div>
  );
}

const PHASE_LABEL = {
  learning: () => t("学习中", "Learning"),
  review: () => t("复习", "Review"),
  relearning: () => t("重新学习", "Relearning"),
};

function CardStatus({ w }: { w: Word }) {
  if (w.srs === null) return <span className="phase new">{t("新词", "New")}</span>;
  const s = w.srs;
  return (
    <>
      <span className={`phase ${s.phase}`}>{PHASE_LABEL[s.phase]()}</span>
      {t(`已复习 ${s.reps} 次`, `Reviewed ${s.reps}×`)}
      {s.lapses ? t(` · 忘记 ${s.lapses} 次`, ` · forgotten ${s.lapses}×`) : ""}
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
