import { useEffect, useMemo, useRef, useState } from "react";
import {
  BookOpenText,
  Check,
  Flame,
  Headphones,
  Heart,
  Languages,
  LibraryBig,
  LucideIcon,
  RotateCcw,
  Swords,
  Trophy,
  Volume2,
  X,
} from "lucide-react";
import { Book, BookScope, NO_BOOK, Word, getAutoPlay, getMeaningLang, listBooks, listWords, playWord, validScope } from "./api";
import {
  CHALLENGE_KINDS,
  ChallengeKind,
  Game,
  LIVES,
  MIN_WORDS,
  answer,
  challengeKindLabel,
  finish,
  getBest,
  getChallengeKinds,
  getChallengeScope,
  inScope,
  isPlayable,
  newGame,
  nextQuestion,
  setChallengeKinds,
  setChallengeScope,
} from "./survival";
import { EmptyArt } from "./Art";
import { plural, t, trError } from "./i18n";
import { MeaningBlock } from "./Review";

const KIND_ICON: Record<ChallengeKind, LucideIcon> = {
  word: BookOpenText,
  meaning: Languages,
  audio: Headphones,
};

/** 答对后自动进下一题前停留的毫秒数 */
const NEXT_DELAY = 700;

// 进行中的一局放在模块里：切到别的页面再回来还能接着玩（关掉软件就没了）
let savedGame: Game | null = null;

/** 挑战页：开始页选范围和题型 → 一题题作答 → 结算页 */
export default function Challenge({ onGoReview }: { onGoReview: () => void }) {
  const [words, setWords] = useState<Word[] | null>(null);
  const [books, setBooks] = useState<Book[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [scope, setScopeState] = useState<BookScope>(getChallengeScope);
  const [kinds, setKindsState] = useState<ChallengeKind[]>(getChallengeKinds);
  const [game, setGameState] = useState<Game | null>(savedGame);
  const best = useMemo(getBest, [game?.over]);

  const setGame = (g: Game | null) => {
    savedGame = g;
    setGameState(g);
  };

  useEffect(() => {
    Promise.all([listWords(), listBooks()])
      .then(([ws, bs]) => {
        setWords(ws);
        setBooks(bs);
        const s = getChallengeScope();
        if (validScope(s, bs) !== s) chooseScope(null);
      })
      .catch((e) => setError(trError(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function chooseScope(s: BookScope) {
    setChallengeScope(s);
    setScopeState(s);
  }

  function toggleKind(k: ChallengeKind) {
    const next = kinds.includes(k) ? kinds.filter((x) => x !== k) : CHALLENGE_KINDS.filter((x) => x === k || kinds.includes(x));
    if (next.length === 0) return;
    setChallengeKinds(next);
    setKindsState(next);
  }

  const playable = useMemo(() => (words ?? []).filter(isPlayable), [words]);
  const pool = useMemo(() => playable.filter((w) => inScope(w, scope)), [playable, scope]);
  // 干扰项从所有有释义的词里挑（包括没学过的），选项更多样
  const candidates = useMemo(() => (words ?? []).filter((w) => w.meaning.trim() !== ""), [words]);
  const canStart = pool.length >= MIN_WORDS && candidates.length >= MIN_WORDS;

  function start() {
    if (!canStart) return;
    setGame(newGame(pool, candidates, kinds, getMeaningLang()));
  }

  const pick = (i: number) => game && !game.over && game.picked === null && i < game.question.options.length && setGame(answer(game, i));
  const next = () => game && game.picked !== null && !game.over && setGame(nextQuestion(game, getMeaningLang()));
  const quit = () => game && setGame(finish(game, "quit"));

  const q = game?.question;
  const right = game && game.picked !== null && game.picked === q?.answer;

  // 出题时读一遍：听音选词总是读；看词选义按「自动发音」设置；看义选词不读（会泄露答案）
  useEffect(() => {
    if (!game || game.over || !q) return;
    if (q.kind === "audio" || (q.kind === "word" && getAutoPlay())) playWord(q.word);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q]);

  // 答对了稍停一下自动下一题；答错了等用户看完答案自己点
  useEffect(() => {
    if (!right) return;
    const id = setTimeout(next, NEXT_DELAY);
    return () => clearTimeout(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [right, game?.index]);

  // 键盘：开始页 空格/回车 开始；答题时 1-4 选择，空格/回车 下一题，R 重听
  const handler = useRef<(e: KeyboardEvent) => void>(() => {});
  handler.current = (e: KeyboardEvent) => {
    if (e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    const onControl = e.target instanceof HTMLSelectElement || e.target instanceof HTMLButtonElement;
    if (!game || game.over) {
      if ((e.key === " " || e.key === "Enter") && !onControl && canStart) {
        e.preventDefault();
        start();
      }
      return;
    }
    if (["1", "2", "3", "4"].includes(e.key)) pick(Number(e.key) - 1);
    else if ((e.key === " " || e.key === "Enter") && game.picked !== null) {
      e.preventDefault();
      next();
    } else if ((e.key === "r" || e.key === "R") && (game.picked !== null || game.question.kind !== "meaning")) {
      playWord(game.question.word);
    }
  };
  useEffect(() => {
    const listener = (e: KeyboardEvent) => handler.current(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  if (words === null) return <p className="empty">{error ?? t("加载中…", "Loading…")}</p>;

  // ---------- 结算页 ----------
  if (game?.over) {
    const record = game.record && (game.record.score || game.record.streak);
    return (
      <div className="review-state challenge-over">
        <div className={record || game.over === "cleared" ? "state-icon gold" : "state-icon"}>
          {record || game.over === "cleared" ? <Trophy size={28} strokeWidth={1.7} /> : <Swords size={26} strokeWidth={1.7} />}
        </div>
        <h2>
          {game.over === "cleared"
            ? t("全部通关！", "All cleared!")
            : game.over === "lost"
              ? t("生命用尽，挑战结束", "Out of lives")
              : t("挑战结束", "Challenge ended")}
        </h2>
        <div className="challenge-score">{game.score}</div>
        <p>
          {t(
            `答对 ${game.score} 题，最长连对 ${game.bestStreak} 题`,
            `${plural(game.score, "correct answer")}, best streak ${game.bestStreak}`,
          )}
        </p>
        {record ? (
          <p className="record-badge">
            <Trophy size={15} />
            {game.record!.score && game.record!.streak
              ? t("新纪录：最高分与最长连对", "New record: score and streak")
              : game.record!.score
                ? t("新纪录：最高分", "New record: score")
                : t("新纪录：最长连对", "New record: streak")}
          </p>
        ) : (
          <p className="hint">
            {t(`最高分 ${best.score}，最长连对 ${best.streak}`, `Best score ${best.score}, best streak ${best.streak}`)}
          </p>
        )}

        {game.wrong.length > 0 && (
          <div className="wrong-box">
            <h3>{t(`答错的单词（${game.wrong.length}）`, `Missed words (${game.wrong.length})`)}</h3>
            <ul className="wrong-list">
              {game.wrong.map((w) => (
                <li key={w.id}>
                  <button className="icon-btn mini" title={t("播放发音", "Play audio")} onClick={() => playWord(w)}>
                    <Volume2 size={15} />
                  </button>
                  <span className="wrong-word" lang="en">
                    {w.word}
                  </span>
                  {w.phonetic && <span className="phonetic">/{w.phonetic}/</span>}
                  <span className="wrong-meaning">{w.meaning.split("\n")[0]}</span>
                </li>
              ))}
            </ul>
          </div>
        )}

        <div className="done-actions">
          <button onClick={start} disabled={!canStart} autoFocus>
            <RotateCcw size={16} />
            {t("再来一局", "Play again")} <kbd>{t("空格", "Space")}</kbd>
          </button>
          <button className="ghost" onClick={() => setGame(null)}>
            {t("返回", "Back")}
          </button>
        </div>
      </div>
    );
  }

  // ---------- 开始页 ----------
  if (!game || !q) {
    if (playable.length === 0) {
      return (
        <div className="review-state">
          <EmptyArt />
          <h2>{t("还没有学过的单词", "No learned words yet")}</h2>
          <p>
            {t(
              "挑战只用复习过的单词出题。先去复习几个单词，再来挑战吧。",
              "Challenges only use words you've already reviewed. Review some words first, then come back.",
            )}
          </p>
          <div className="done-actions">
            <button onClick={onGoReview}>{t("去复习", "Go review")}</button>
          </div>
        </div>
      );
    }
    const countIn = (s: BookScope) => playable.filter((w) => inScope(w, s)).length;
    return (
      <div className="review-start challenge-start">
        <div className="state-icon">
          <Swords size={26} strokeWidth={1.7} />
        </div>
        <h2 className="challenge-title">{t("生存挑战", "Survival challenge")}</h2>
        <p className="challenge-rules">
          {t(
            `用学过的单词出四选一，共 ${LIVES} 条命，答错一题扣一条命，看你能连续答对多少题。挑战不影响复习进度。`,
            `Multiple-choice questions from words you've learned. You have ${LIVES} lives and lose one per mistake — how far can you go? Challenges don't affect your review progress.`,
          )}
        </p>

        {books.length > 0 && (
          <label className="scope-picker" title={t("挑战范围：选择出题的单词本", "Scope: choose a word list for questions")}>
            <LibraryBig size={16} aria-hidden="true" />
            <select
              className={scope === null ? "scope-select" : "scope-select active"}
              value={scope === null ? "all" : String(scope)}
              onChange={(e) => chooseScope(e.target.value === "all" ? null : Number(e.target.value))}
            >
              <option value="all">
                {t(`全部单词（${playable.length} 词）`, `All words (${playable.length})`)}
              </option>
              {books.map((b) => (
                <option key={b.id} value={b.id}>
                  {b.name}
                  {t(`（${countIn(b.id)} 词）`, ` (${countIn(b.id)})`)}
                </option>
              ))}
              <option value={NO_BOOK}>
                {t(`未加入单词本（${countIn(NO_BOOK)} 词）`, `Not in any list (${countIn(NO_BOOK)})`)}
              </option>
            </select>
          </label>
        )}

        <div className="kind-list challenge-kinds">
          {CHALLENGE_KINDS.map((k) => {
            const Icon = KIND_ICON[k];
            const on = kinds.includes(k);
            return (
              <label key={k} className={on ? "kind-tile on" : "kind-tile"}>
                <input type="checkbox" checked={on} disabled={kinds.length === 1 && on} onChange={() => toggleKind(k)} />
                <Icon size={18} />
                <span>{challengeKindLabel(k)}</span>
                <Check size={15} strokeWidth={2.6} className="tick" />
              </label>
            );
          })}
        </div>

        <div className="challenge-best">
          <span>
            <Trophy size={15} />
            {t("最高分", "Best score")} <b>{best.score}</b>
          </span>
          <span>
            <Flame size={15} />
            {t("最长连对", "Best streak")} <b>{best.streak}</b>
          </span>
        </div>

        <button className="start-btn" onClick={start} disabled={!canStart} autoFocus>
          {t("开始挑战", "Start")} <kbd>{t("空格", "Space")}</kbd>
        </button>
        {!canStart && (
          <p className="hint">
            {t(
              `该范围内学过的单词不足 ${MIN_WORDS} 个（当前 ${pool.length} 个），请换个范围或先复习更多单词。`,
              `At least ${MIN_WORDS} learned words are needed in this scope (currently ${pool.length}). Choose another scope or review more words first.`,
            )}
          </p>
        )}
      </div>
    );
  }

  // ---------- 答题 ----------
  const w = q.word;
  const KindIcon = KIND_ICON[q.kind];
  const answered = game.picked !== null;
  const isLast = game.index + 1 >= game.order.length;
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

  return (
    <div className="review challenge">
      <div className="review-bar">
        <div className="challenge-hud">
          <span className="lives" title={t(`剩余 ${game.lives} 条命`, `${plural(game.lives, "life", "lives")} left`)}>
            {Array.from({ length: LIVES }, (_, i) => (
              <Heart key={i} size={19} className={i < game.lives ? "on" : ""} fill={i < game.lives ? "currentColor" : "none"} />
            ))}
          </span>
          <span className="hud-item">
            {t("得分", "Score")} <b>{game.score}</b>
          </span>
          <span className={game.streak >= 3 ? "hud-item hot" : "hud-item"}>
            <Flame size={15} />
            {t("连对", "Streak")} <b>{game.streak}</b>
          </span>
          <span className="hud-item muted">
            {t(`第 ${game.index + 1} / ${game.order.length} 题`, `Q ${game.index + 1} / ${game.order.length}`)}
          </span>
        </div>
        <button className="ghost small" title={t("结束本局并查看成绩", "End this round and see results")} onClick={quit}>
          <X size={15} />
          {t("结束", "End")}
        </button>
      </div>

      <div className="card" key={game.index}>
        <div className="card-top">
          <div className="card-status">
            <span className="card-kind">
              <KindIcon size={15} />
              {challengeKindLabel(q.kind)}
            </span>
          </div>
        </div>
        <div className="card-body challenge-body">
          {q.kind === "word" && wordHead}
          {q.kind === "meaning" && (
            <div className="card-front-meaning">
              <MeaningBlock w={w} lang={q.lang} />
            </div>
          )}
          {q.kind === "audio" && (
            <button className="play-btn listen" title={t("重播发音（R）", "Replay audio (R)")} onClick={() => playWord(w)}>
              <Volume2 size={34} strokeWidth={1.7} />
            </button>
          )}

          <div className={q.kind === "word" ? "choices meanings" : "choices"}>
            {q.options.map((o, i) => {
              const state = !answered
                ? ""
                : i === q.answer
                  ? " correct"
                  : i === game.picked
                    ? " wrong"
                    : " dim";
              return (
                <button
                  key={o.word.id}
                  className={`choice${state}`}
                  disabled={answered}
                  onClick={() => pick(i)}
                  lang={q.kind === "word" && q.lang === "zh" ? undefined : "en"}
                >
                  <kbd>{i + 1}</kbd>
                  <span className="choice-text">{o.text}</span>
                  {answered && i === q.answer && <Check size={17} strokeWidth={2.6} />}
                  {answered && i === game.picked && i !== q.answer && <X size={17} strokeWidth={2.6} />}
                </button>
              );
            })}
          </div>

          {/* 答错了：看义 / 听音的题把正确单词的音标、发音、释义显示出来（看词选义的正确选项本身就是完整释义） */}
          {answered && !right && q.kind !== "word" && (
            <div className="card-back challenge-answer">
              {wordHead}
              {q.kind === "audio" && <MeaningBlock w={w} lang={q.lang} />}
            </div>
          )}
        </div>
      </div>

      <div className={answered && !right ? "challenge-next" : "challenge-next hidden"} aria-hidden={!answered || !!right}>
        <span className="feedback bad">
          <X size={16} strokeWidth={2.4} />
          {game.lives > 0
            ? t(`答错了，还剩 ${game.lives} 条命`, `Wrong — ${plural(game.lives, "life", "lives")} left`)
            : t("答错了，生命用尽", "Wrong — no lives left")}
        </span>
        <button onClick={next} tabIndex={answered && !right ? 0 : -1}>
          {game.lives > 0 && !isLast ? t("下一题", "Next") : t("查看结果", "See results")} <kbd>{t("回车", "Enter")}</kbd>
        </button>
      </div>
    </div>
  );
}
