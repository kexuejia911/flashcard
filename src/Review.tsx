import { FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { Check, CirclePause, Hourglass, LibraryBig, Plus, Star, StickyNote, TriangleAlert, Trophy, Undo2, Volume2, X } from "lucide-react";
import { DoneArt, EmptyArt, KIND_ICONS } from "./Art";
import {
  CardKind,
  MeaningLang,
  QueueItem,
  Book,
  BookScope,
  NO_BOOK,
  Stats,
  Word,
  cardKindLabel,
  cardOf,
  endOfToday,
  getAutoPlay,
  getNewLimit,
  getReviewScope,
  isLeech,
  lapses,
  listBooks,
  playWord,
  reviewQueue,
  reviewStats,
  reviewWord,
  setReviewScope,
  setWordFlags,
  shownMeaning,
  speak,
  undoReview,
  validScope,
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
type Rated = { kind: "rate"; before: QueueItem; requeued: boolean } | { kind: "suspend"; before: QueueItem };

const keyOf = (x: QueueItem) => `${x.word.id}:${x.card}`;
const nowSecs = () => Math.floor(Date.now() / 1000);

/** 学习 / 重学步骤里的卡（按分钟算的）要到时间才出；新卡和复习阶段的卡（按天算的）今天随时可以出 */
function isReady(x: QueueItem, now: number): boolean {
  const c = cardOf(x.word, x.card);
  return !c || c.srs.phase === "review" || c.dueAt <= now;
}

/** 等待页的倒计时，写成「3:05」 */
function formatClock(secs: number): string {
  const s = Math.max(0, secs);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** 拼写卡：看中文拼写、听发音拼写 */
const isSpelling = (k: CardKind) => k === 2 || k === 3;

/** 拼写比对：不分大小写，忽略首尾和多余空格，弯引号当直引号 */
const normalize = (s: string) =>
  s
    .trim()
    .toLowerCase()
    .replace(/[‘’]/g, "'")
    .replace(/\s+/g, " ");

/**
 * 复习页。没开始时是开始页：选单词本、看今天要复习几张，点「开始复习」/「继续复习」进入；
 * 开始后不能换单词本，要换先「结束」回到开始页。开没开始由 App 记着，切到别的页再回来还在复习中
 */
export default function Review({
  onChanged,
  started,
  onStart,
  onEnd,
  onGoWords,
}: {
  onChanged: () => void;
  started: boolean;
  onStart: () => void;
  onEnd: () => void;
  /** 还没有单词时去单词页添加 */
  onGoWords: () => void;
}) {
  const [queue, setQueue] = useState<QueueItem[] | null>(null);
  const [revealed, setRevealed] = useState(false);
  // 拼写卡：输入的内容，检查后的结果（null 表示还没检查）
  const [typed, setTyped] = useState("");
  const [spell, setSpell] = useState<{ typed: string; correct: boolean } | null>(null);
  const [doneCount, setDoneCount] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 本次复习里的评分记录，可以一步步撤销
  const [history, setHistory] = useState<Rated[]>([]);
  const [meaningLang, setMeaningLang] = useMeaningLang();
  // 刚掌握的词：弹一条庆祝提示，几秒后自己消失
  const [mastered, setMastered] = useState<Word | null>(null);
  useEffect(() => {
    if (!mastered) return;
    const id = setTimeout(() => setMastered(null), 4500);
    return () => clearTimeout(id);
  }, [mastered]);

  // 复习范围（按单词本），只在开始页能选。单词本列表只在打开复习页时取一次
  const [scope, setScope] = useState<BookScope>(getReviewScope);
  const [books, setBooks] = useState<Book[]>([]);

  const load = () =>
    reviewQueue()
      .then(setQueue)
      .catch((e) => setError(trError(e)));

  useEffect(() => {
    load();
    reviewStats().then(setStats, () => {});
    listBooks().then((all) => {
      setBooks(all);
      // 选的单词本已经删了：退回全部
      const s = getReviewScope();
      if (validScope(s, all) !== s) chooseScope(null);
    }, () => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** 换复习范围：重新取队列；撤销记录清掉（撤销的卡可能不在新范围里） */
  function chooseScope(s: BookScope) {
    setReviewScope(s);
    setScope(s);
    setQueue(null);
    setHistory([]);
    setStats(null);
    nextTurn();
    load();
    onChanged();
  }

  const scopePicker = books.length > 0 && (
    <label className="scope-picker" title={t("复习范围：选择要复习的单词本", "Review scope: choose a word list to review")}>
      <LibraryBig size={16} aria-hidden="true" />
      <select
        className={scope === null ? "scope-select" : "scope-select active"}
        value={scope === null ? "all" : String(scope)}
        onChange={(e) => chooseScope(e.target.value === "all" ? null : Number(e.target.value))}
      >
        <option value="all">{t("全部单词", "All words")}</option>
        {books.map((b) => (
          <option key={b.id} value={b.id}>
            {b.name}
            {b.due > 0 ? t(`（今日 ${b.due} 张）`, ` (${b.due} due)`) : t("（无待复习）", " (none due)")}
          </option>
        ))}
        <option value={NO_BOOK}>{t("未加入单词本", "Not in any list")}</option>
      </select>
    </label>
  );

  const scopeName =
    scope === null
      ? t("全部单词", "All words")
      : scope === NO_BOOK
        ? t("未加入单词本", "Not in any list")
        : (books.find((b) => b.id === scope)?.name ?? "");

  /** 开始 / 继续复习 */
  function start() {
    setHistory([]);
    setDoneCount(0);
    nextTurn();
    onStart();
  }

  /** 结束本次复习，回到开始页（已经评过分的都存好了）；重新取一次队列和统计 */
  function end() {
    setHistory([]);
    nextTurn();
    onEnd();
    load();
    reviewStats().then(setStats, () => {});
    onChanged();
  }

  // 当前这张卡。选定后记住它（curKey），别的卡中途到了时间也不会把它换掉；
  // 学习 / 重学步骤里的卡没到时间不出，都没到时间就显示等待页（force 是点了「不等了」）
  const [now, setNow] = useState(nowSecs);
  const [curKey, setCurKey] = useState<string | null>(null);
  const [force, setForce] = useState(false);
  let current: QueueItem | null = null;
  if (started && queue) {
    current =
      queue.find((x) => keyOf(x) === curKey) ??
      queue.find((x) => isReady(x, now)) ??
      (force && queue.length > 0
        ? queue.reduce((a, b) => ((cardOf(b.word, b.card)?.dueAt ?? 0) < (cardOf(a.word, a.card)?.dueAt ?? 0) ? b : a))
        : null);
  }
  const currentKey = current ? keyOf(current) : null;
  useEffect(() => {
    if (currentKey !== null && currentKey !== curKey) setCurKey(currentKey);
  }, [currentKey, curKey]);
  // 复习中每秒走一次表：等待页的倒计时，到时间的卡自动出来
  useEffect(() => {
    if (!started) return;
    const id = setInterval(() => setNow(nowSecs()), 1000);
    return () => clearInterval(id);
  }, [started]);

  // 统计：开始页用来判断「开始」还是「继续」；队列空了再取一次，用来说明"新卡名额用完了"
  const [stats, setStats] = useState<Stats | null>(null);
  const empty = queue !== null && queue.length === 0;
  useEffect(() => {
    if (empty) reviewStats().then(setStats, () => {});
  }, [empty]);

  /** 换下一张卡：清掉翻面和拼写状态 */
  const [turn, setTurn] = useState(0);
  const nextTurn = () => {
    setCurKey(null);
    setForce(false);
    setNow(nowSecs());
    setRevealed(false);
    setSpell(null);
    setTyped("");
    setTurn((n) => n + 1);
  };

  // 每出现一张卡自动读一遍：看英文想中文按设置；听发音拼写总是读；看中文的两种不读（会泄露答案）
  useEffect(() => {
    if (!current) return;
    if (current.card === 3 || (current.card === 0 && getAutoPlay())) playWord(current.word);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.word.id, current?.card, turn]);

  /** 翻面（看中文的两种翻面后按设置读一遍） */
  const reveal = useCallback(() => {
    if (!current || revealed) return;
    setRevealed(true);
    if ((current.card === 1 || current.card === 2) && getAutoPlay()) playWord(current.word);
  }, [current, revealed]);

  /** 拼写卡：检查拼写，然后翻面 */
  function check(e?: FormEvent) {
    e?.preventDefault();
    if (!current || spell || !typed.trim()) return;
    setSpell({ typed, correct: normalize(typed) === normalize(current.word.word) });
    reveal();
  }

  const rate = useCallback(
    async (rating: Rating) => {
      if (!current || !revealed || busy) return;
      // 拼对了不能选重来；拼错了只能是重来
      if (spell && spell.correct === (rating === 1)) return;
      setBusy(true);
      setError(null);
      try {
        const updated = await reviewWord(current.word.id, current.card, rating);
        if (updated.masteredAt !== null && current.word.masteredAt === null) setMastered(updated);
        // 今天之内又到期的卡（学习 / 重学步骤里的）放回队尾，这一轮里再练
        const due = cardOf(updated, current.card)?.dueAt;
        const again = due !== undefined && due <= endOfToday();
        const item = { word: updated, card: current.card };
        setQueue((q) => {
          const done = keyOf(current);
          const rest = (q ?? [])
            .filter((x) => keyOf(x) !== done)
            .map((x) => (x.word.id === updated.id ? { ...x, word: updated } : x));
          return again ? [...rest, item] : rest;
        });
        if (!again) setDoneCount((n) => n + 1);
        setHistory((h) => [...h, { kind: "rate", before: current, requeued: again }]);
        nextTurn();
        onChanged();
      } catch (e) {
        setError(trError(e));
      } finally {
        setBusy(false);
      }
    },
    [current, revealed, busy, spell, onChanged],
  );

  /** 撤销上一步（评分或暂停）：恢复原状，这张卡回到队首重新作答 */
  const undo = useCallback(async () => {
    const last = history[history.length - 1];
    if (!last || busy) return;
    setBusy(true);
    setError(null);
    try {
      const { card } = last.before;
      const restored =
        last.kind === "rate"
          ? await undoReview(last.before.word, card)
          : await setWordFlags(last.before.word.id, { suspended: false });
      const requeued = last.kind === "rate" && last.requeued;
      if (restored.masteredAt === null) setMastered((m) => (m?.id === restored.id ? null : m));
      setHistory((h) => h.slice(0, -1));
      setQueue((q) => {
        let rest = (q ?? []).map((x) => (x.word.id === restored.id ? { ...x, word: restored } : x));
        // 评分后被放回队尾的那份要拿掉，不然会出现两次
        if (requeued) {
          const i = rest.findIndex((x) => x.word.id === restored.id && x.card === card);
          if (i >= 0) rest = [...rest.slice(0, i), ...rest.slice(i + 1)];
        }
        return [{ word: restored, card }, ...rest];
      });
      if (last.kind === "rate" && !last.requeued) setDoneCount((n) => n - 1);
      nextTurn();
      // 撤回来的卡直接出，哪怕它当时是没到时间提前复习的
      setCurKey(keyOf({ word: restored, card }));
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
      const updated = await setWordFlags(current.word.id, { flagged: !current.word.flagged });
      setQueue((q) =>
        (q ?? []).map((x) => (x.word.id === updated.id ? { ...x, word: { ...x.word, flagged: updated.flagged } } : x)),
      );
      onChanged();
    } catch (e) {
      setError(trError(e));
    }
  }, [current, onChanged]);

  /** 暂停当前词：它的卡都从这一轮里拿掉，以后也不再出现（可撤销，或在单词页恢复） */
  const suspend = useCallback(async () => {
    if (!current || busy) return;
    setBusy(true);
    setError(null);
    try {
      await setWordFlags(current.word.id, { suspended: true });
      setQueue((q) => (q ?? []).filter((x) => x.word.id !== current.word.id));
      setHistory((h) => [...h, { kind: "suspend", before: current }]);
      nextTurn();
      onChanged();
    } catch (e) {
      setError(trError(e));
    } finally {
      setBusy(false);
    }
  }, [current, busy, onChanged]);

  // 键盘：空格/回车 翻面，1-4 评分，R 重听单词，E 朗读例句，M 星标，S 暂停，L 切换释义中英文，Ctrl+Z 撤销。
  // 在拼写框里打字时不算快捷键
  const handler = useRef<(e: KeyboardEvent) => void>(() => {});
  handler.current = (e: KeyboardEvent) => {
    if (e.repeat) return;
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    // 开始页：空格 / 回车开始（焦点在下拉框、按钮上时交给它们自己）
    if (!started) {
      const onControl = e.target instanceof HTMLSelectElement || e.target instanceof HTMLButtonElement;
      if ((e.key === " " || e.key === "Enter") && !onControl && queue && queue.length > 0) {
        e.preventDefault();
        start();
      }
      return;
    }
    if ((e.ctrlKey || e.metaKey) && (e.key === "z" || e.key === "Z")) {
      e.preventDefault();
      undo();
      return;
    }
    if (!current || e.ctrlKey || e.metaKey || e.altKey) return;
    const w = current.word;
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      if (spell && !spell.correct) rate(1);
      else if (!isSpelling(current.card)) reveal();
    } else if (["1", "2", "3", "4"].includes(e.key)) {
      rate(Number(e.key) as Rating);
    } else if (e.key === "r" || e.key === "R") {
      // 看中文的两种翻面前不能听，会泄露答案
      if (revealed || current.card === 0 || current.card === 3) playWord(w);
    } else if ((e.key === "e" || e.key === "E") && revealed && w.example) {
      speak(w.example);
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

  // 用 position: fixed 显示，复习中和做完了的页面都放一份
  const masteredToast = mastered && <MasteredToast w={mastered} onClose={() => setMastered(null)} />;

  if (queue === null) {
    return <p className="empty">{error ?? t("加载中…", "Loading…")}</p>;
  }

  // 开始页：今天要复习的卡片叠成一摞
  if (!started && queue.length > 0) {
    const newCards = queue.filter((x) => !cardOf(x.word, x.card)).length;
    const continuing = (stats?.todayReviews ?? 0) > 0;
    const depth = Math.min(queue.length - 1, 2);
    return (
      <div className="review-start">
        {scopePicker}
        <button className="deck" tabIndex={-1} onClick={start} aria-hidden="true">
          {depth >= 2 && <span className="deck-card deck-under2" />}
          {depth >= 1 && <span className="deck-card deck-under" />}
          <span className="deck-card deck-top">
            <span className="deck-head">{t("今日待复习", "Due today")}</span>
            <span className="deck-count">{queue.length}</span>
            <span className="deck-unit">{t("张卡片", queue.length === 1 ? "card" : "cards")}</span>
          </span>
        </button>
        <div className="deck-split">
          <span>
            <i className="dot new" />
            {t(`新卡 ${newCards}`, `${newCards} new`)}
          </span>
          <span>
            <i className="dot due" />
            {t(`复习 ${queue.length - newCards}`, `${queue.length - newCards} to review`)}
          </span>
        </div>
        <button className="start-btn" onClick={start} autoFocus>
          {continuing ? t("继续复习", "Continue") : t("开始复习", "Start")} <kbd>{t("空格", "Space")}</kbd>
        </button>
      </div>
    );
  }

  // 复习中，剩下的卡都在学习步骤里、还没到时间：等一会儿
  if (started && !current && queue.length > 0) {
    const nextDue = Math.min(...queue.map((x) => cardOf(x.word, x.card)?.dueAt ?? now));
    return (
      <div className="review-state">
        <div className="state-icon">
          <Hourglass size={26} strokeWidth={1.6} />
        </div>
        <div className="countdown">{formatClock(nextDue - now)}</div>
        <p>
          {t(
            `还有 ${queue.length} 张卡片处于学习阶段，倒计时结束后将自动显示下一张。`,
            `${plural(queue.length, "card")} still in learning steps. The next card will appear automatically when the timer ends.`,
          )}
        </p>
        <p className="hint">
          {t(
            "短时间间隔后再次复习，有助于巩固记忆。",
            "Short-interval review helps reinforce new memories.",
          )}
        </p>
        <div className="done-actions">
          <button onClick={() => setForce(true)}>{t("提前复习", "Review now")}</button>
          <button className="ghost" onClick={end}>
            {t("结束复习", "End")}
          </button>
          {history.length > 0 && (
            <button className="ghost" disabled={busy} onClick={undo}>
              <Undo2 size={16} />
              {t("撤销", "Undo")}
            </button>
          )}
        </div>
        {masteredToast}
      </div>
    );
  }

  if (!current) {
    // 开始页上没有要复习的：可以换单词本；复习中做完了：只能返回开始页
    const scopeText =
      scope === null ? "" : scope === NO_BOOK ? t("未加入单词本的单词", "Words not in any list") : t(`「${scopeName}」`, `"${scopeName}"`);
    const actions = (
      <div className="done-actions">
        {started ? (
          <button className="ghost" onClick={end}>
            {t("返回", "Back")}
          </button>
        ) : (
          <>
            {scopePicker}
            {scope !== null && (
              <button className="ghost" onClick={() => chooseScope(null)}>
                {t("复习全部单词", "Review all words")}
              </button>
            )}
          </>
        )}
        {history.length > 0 && (
          <button className="ghost" disabled={busy} onClick={undo}>
            <Undo2 size={16} />
            {t("撤销", "Undo")}
          </button>
        )}
      </div>
    );

    if (scope !== null) {
      // 只复习某个单词本时，统计是全部单词的，不显示名额等提示
      return (
        <div className="review-state">
          <DoneArt />
          <h2>
            {doneCount > 0
              ? t(`${scopeText}今日复习已完成`, `${scopeText} — done for today`)
              : t(`${scopeText}今日暂无待复习卡片`, `Nothing due in ${scopeText} today`)}
          </h2>
          {doneCount > 0 && (
            <p>{t(`本次共复习 ${doneCount} 张卡片。`, `You reviewed ${plural(doneCount, "card")} this session.`)}</p>
          )}
          {actions}
          {masteredToast}
        </div>
      );
    }

    const waiting = stats?.newWords ?? 0;
    // 还没有单词：引导去单词页
    if (stats && stats.total === 0) {
      return (
        <div className="review-state">
          <EmptyArt />
          <h2>{t("暂无单词", "No words yet")}</h2>
          <p>
            {t(
              "请先添加需要学习的单词，或在「单词本」页面导入内置考试词表。",
              "Add words you want to learn, or import a built-in exam word list on the Lists page.",
            )}
          </p>
          <div className="done-actions">
            <button onClick={onGoWords}>
              <Plus size={17} />
              {t("添加单词", "Add words")}
            </button>
          </div>
        </div>
      );
    }
    return (
      <div className="review-state">
        <DoneArt />
        <h2>{doneCount > 0 ? t("今日复习已完成", "All done for today") : t("今日暂无待复习卡片", "Nothing due for review today")}</h2>
        {doneCount > 0 && <p>{t(`本次共复习 ${doneCount} 张卡片。`, `You reviewed ${plural(doneCount, "card")} this session.`)}</p>}
        {waiting > 0 && stats && stats.todayNew < getNewLimit() && (
          <p className="hint">
            {t(
              `另有 ${waiting} 个单词今日已复习，其余复习方式将于明日安排（每个单词每日仅出一张卡片）。`,
              `${plural(waiting, "word")} already reviewed today will introduce additional review methods tomorrow (one card per word per day).`,
            )}
          </p>
        )}
        {waiting > 0 && stats && stats.todayNew >= getNewLimit() && (
          <p className="hint">
            {t(
              `今日新卡上限（${getNewLimit()} 张）已达，剩余 ${waiting} 个新词将于明日安排。如需增加，可在「设置」中调整每日新卡上限。`,
              `Today's new card limit (${getNewLimit()}) has been reached; ${plural(waiting, "new word")} will be scheduled tomorrow. You can adjust this limit in Settings.`,
            )}
          </p>
        )}
        {stats && stats.forecast[1] > 0 && (
          <p className="hint">
            {t(`明日预计复习 ${stats.forecast[1]} 张卡片。`, `${plural(stats.forecast[1], "card")} due tomorrow.`)}
          </p>
        )}
        {actions}
        {masteredToast}
      </div>
    );
  }

  const w = current.word;
  const kind = current.card;
  const spelling = isSpelling(kind);
  const meaningBlock = <MeaningBlock w={w} lang={meaningLang} />;
  const wordHead = (
    <div className="card-head">
      <div className="card-word">{w.word}</div>
      <div className="card-sub">
        {w.phonetic && <span className="card-phonetic">/{w.phonetic}/</span>}
        <button className="play-btn" title={t("播放发音（R）", "Play audio (R)")} onClick={() => playWord(w)}>
          <Volume2 size={19} />
        </button>
      </div>
    </div>
  );
  const finished = doneCount + queue.length > 0 ? (doneCount / (doneCount + queue.length)) * 100 : 0;

  return (
    <div className="review">
      <div className="review-bar">
        <div className="review-progress">
          {/* 复习中只显示在复习哪个单词本，不能换 */}
          {scope !== null && (
            <span className="scope-label">
              <LibraryBig size={14} />
              {scopeName}
            </span>
          )}
          <div className="progress-track" aria-hidden="true">
            <div style={{ width: `${finished}%` }} />
          </div>
          <span className="progress-text">
            {t("已完成", "Done")} <b>{doneCount}</b>
            <span className="sep" />
            {t("剩余", "Left")} <b>{queue.length}</b>
          </span>
        </div>
        <div className="review-tools">
          <MeaningSwitch lang={meaningLang} onChange={setMeaningLang} hint={t("（L）", " (L)")} />
          <button
            className="icon-btn"
            disabled={history.length === 0 || busy}
            title={t("撤销（Ctrl+Z）", "Undo (Ctrl+Z)")}
            onClick={undo}
          >
            <Undo2 size={18} />
          </button>
          <button
            className="ghost small"
            title={t("结束本次复习并返回（当前进度已保存）", "End this session and go back (progress is saved)")}
            onClick={end}
          >
            <X size={15} />
            {t("结束", "End")}
          </button>
        </div>
      </div>

      <div className="card" key={turn}>
        <div className="card-top">
          <div className="card-status">
            <CardStatus w={w} kind={kind} />
          </div>
          <div className="card-actions">
            <button
              className={w.flagged ? "icon-btn star on" : "icon-btn star"}
              title={w.flagged ? t("取消星标（M）", "Unstar (M)") : t("添加星标（M）", "Star (M)")}
              onClick={toggleFlag}
            >
              <Star size={18} fill={w.flagged ? "currentColor" : "none"} />
            </button>
            <button
              className="icon-btn"
              title={t("暂停复习：不再安排该单词复习（S）", "Suspend: exclude this word from reviews (S)")}
              onClick={suspend}
            >
              <CirclePause size={18} />
            </button>
          </div>
        </div>

        <div className="card-body">
          {/* 正面 */}
          {kind === 0 && wordHead}
          {(kind === 1 || kind === 2) && <div className="card-front-meaning">{meaningBlock}</div>}
          {kind === 3 && (
            <button className="play-btn listen" title={t("重播发音（R）", "Replay audio (R)")} onClick={() => playWord(w)}>
              <Volume2 size={34} strokeWidth={1.7} />
            </button>
          )}
          {spelling && !spell && (
            <form className="spell-form" onSubmit={check}>
              <input
                key={turn}
                className="spell-input"
                value={typed}
                onChange={(e) => setTyped(e.target.value)}
                placeholder={kind === 3 ? t("听发音并输入单词", "Type what you hear") : t("请输入对应的英文单词", "Type the word")}
                autoFocus
                spellCheck={false}
                autoComplete="off"
                autoCapitalize="off"
              />
              <button type="submit" disabled={!typed.trim()}>
                <Check size={17} />
                {t("检查", "Check")} <kbd>{t("回车", "Enter")}</kbd>
              </button>
            </form>
          )}

          {revealed ? (
            <div className="card-back">
              {spell && (
                <div className={spell.correct ? "spell-result ok" : "spell-result bad"}>
                  {spell.correct ? (
                    <>
                      <Check size={16} strokeWidth={2.4} />
                      {t("拼写正确", "Correct")}
                    </>
                  ) : (
                    <>
                      <X size={16} strokeWidth={2.4} />
                      {t("你的拼写", "Your answer")}
                      <s>{spell.typed}</s>
                    </>
                  )}
                </div>
              )}
              {kind !== 0 && wordHead}
              {(kind === 0 || kind === 3) && meaningBlock}
              {w.example && (
                <div className="card-example">
                  <div className="card-example-en" lang="en">
                    <span>
                      <Highlight text={w.example} word={w.word} />
                    </span>
                    <button
                      className="icon-btn mini"
                      title={t("朗读例句（E）", "Read example (E)")}
                      onClick={() => speak(w.example)}
                    >
                      <Volume2 size={15} />
                    </button>
                  </div>
                  {w.exampleZh && meaningLang === "zh" && <div className="card-example-zh">{w.exampleZh}</div>}
                </div>
              )}
              {w.note && (
                <div className="card-note" title={t("备注", "Note")}>
                  <StickyNote size={15} />
                  <span>{w.note}</span>
                </div>
              )}
              {isLeech(w) && (
                <div className="card-leech">
                  <TriangleAlert size={16} />
                  <span>
                    {t(
                      `该单词已遗忘 ${lapses(w)} 次，建议在「单词」页添加备注或例句辅助记忆，或暂时暂停复习。`,
                      `You've forgotten this word ${lapses(w)} times. Consider adding a note or example on the Words page, or suspending it for now.`,
                    )}
                  </span>
                </div>
              )}
            </div>
          ) : (
            !spelling && (
              <button className="reveal" onClick={reveal}>
                {t("显示答案", "Show answer")} <kbd>{t("空格", "Space")}</kbd>
              </button>
            )
          )}
        </div>
      </div>

      {/* 翻面前也占着位置（隐藏），翻面时卡片不会跳动 */}
      <div className={revealed ? "ratings" : "ratings hidden"} aria-hidden={!revealed}>
        {spell && !spell.correct ? (
          <button className="rate again wide" disabled={busy} onClick={() => rate(1)}>
            <span className="rate-label">{t("继续（记为「重来」）", "Continue (counts as Again)")}</span>
            <kbd>{t("回车", "Enter")}</kbd>
          </button>
        ) : (
          BUTTONS.filter((b) => !(spell?.correct && b.rating === 1)).map((b) => (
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
          ))
        )}
      </div>

      {error && <p className="msg error">{error}</p>}
      {masteredToast}
    </div>
  );
}

/** 刚掌握一个词时的提示 */
function MasteredToast({ w, onClose }: { w: Word; onClose: () => void }) {
  return (
    <div className="mastered-toast" role="status" onClick={onClose}>
      <span className="toast-icon">
        <Trophy size={20} />
      </span>
      <span>
        <b lang="en">{w.word}</b> {t("已掌握！", "mastered!")}
        <small>{t("已收进「成就 · 掌握墙」", "Added to Achievements · Mastery wall")}</small>
      </span>
    </div>
  );
}

/** 释义：按选择显示中文或英文，没有时显示词性或提示 */
export function MeaningBlock({ w, lang }: { w: Word; lang: MeaningLang }) {
  const meaning = shownMeaning(w, lang);
  if (meaning.text)
    return (
      <div className={`card-meaning ${meaning.lang}`} lang={meaning.lang === "en" ? "en" : undefined}>
        {meaning.text}
        {meaning.fallback && (
          <div className="meaning-fallback">{t("（词库暂无英文释义）", "(No English definition)")}</div>
        )}
      </div>
    );
  if (w.pos) return <div className="card-pos">{w.pos}</div>;
  return (
    <div className="card-empty">
      {t("（暂无释义，可在「单词」页编辑添加）", "(No definition yet — add one on the Words page)")}
    </div>
  );
}

const PHASE_LABEL = {
  learning: () => t("学习中", "Learning"),
  review: () => t("复习", "Review"),
  relearning: () => t("重新学习", "Relearning"),
};

function CardStatus({ w, kind }: { w: Word; kind: CardKind }) {
  const c = cardOf(w, kind);
  const KindIcon = KIND_ICONS[kind];
  return (
    <>
      <span className="card-kind">
        <KindIcon size={15} />
        {cardKindLabel(kind)}
      </span>
      {c ? (
        <>
          <span className={`phase ${c.srs.phase}`}>{PHASE_LABEL[c.srs.phase]()}</span>
          <span className="card-reps">
            {t(`已复习 ${c.srs.reps} 次`, `Reviewed ${c.srs.reps}×`)}
            {c.srs.lapses ? t(`，遗忘 ${c.srs.lapses} 次`, `, forgotten ${c.srs.lapses}×`) : ""}
          </span>
        </>
      ) : (
        <span className="phase new">{t("新卡", "New")}</span>
      )}
    </>
  );
}

/** 例句里把单词（含 -s/-ed/-ing 等变形，粗略匹配词头）用荧光笔标出来 */
function Highlight({ text, word }: { text: string; word: string }) {
  const w = word.trim();
  const cut = w.replace(/e$/i, "");
  const stem = cut.length >= 3 ? cut : w;
  if (stem.length < 2) return <>{text}</>;
  const escaped = stem.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const parts = text.split(new RegExp(`(\\b${escaped}[a-z]*)`, "gi"));
  return <>{parts.map((p, i) => (i % 2 === 1 ? <mark key={i}>{p}</mark> : p))}</>;
}
