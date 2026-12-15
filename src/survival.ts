import { BookScope, MeaningLang, NO_BOOK, Word, inBook, readScope, shownMeaning, writeScope } from "./api";
import { t } from "./i18n";

/**
 * 生存挑战：用学过的单词出四选一，3 条命，答错扣一条，命用完或题出完结束。
 * 只在前端出题、计分，不写复习记录，不影响 FSRS 进度
 */

/** 题型：看词选义 / 看义选词 / 听音选词 */
export type ChallengeKind = "word" | "meaning" | "audio";

export const CHALLENGE_KINDS: ChallengeKind[] = ["word", "meaning", "audio"];

export const challengeKindLabel = (k: ChallengeKind) =>
  ({
    word: t("看词选义", "Word → meaning"),
    meaning: t("看义选词", "Meaning → word"),
    audio: t("听音选词", "Audio → word"),
  })[k];

/** 每局几条命 */
export const LIVES = 3;
/** 每题几个选项 */
export const OPTION_COUNT = 4;
/** 至少学过几个词才能开始（凑够一题的选项） */
export const MIN_WORDS = OPTION_COUNT;

const KINDS_KEY = "challenge.kinds";
const SCOPE_KEY = "challenge.scope";
const BEST_KEY = "challenge.best";

/** 选了的题型（至少一种），默认三种都出 */
export function getChallengeKinds(): ChallengeKind[] {
  const saved = localStorage.getItem(KINDS_KEY);
  const kinds = (saved ?? CHALLENGE_KINDS.join(","))
    .split(",")
    .filter((k): k is ChallengeKind => (CHALLENGE_KINDS as string[]).includes(k));
  return kinds.length ? CHALLENGE_KINDS.filter((k) => kinds.includes(k)) : [...CHALLENGE_KINDS];
}

export const setChallengeKinds = (kinds: ChallengeKind[]) => localStorage.setItem(KINDS_KEY, kinds.join(","));

/** 挑战范围（单词本），和复习范围分开记 */
export const getChallengeScope = () => readScope(SCOPE_KEY);
export const setChallengeScope = (scope: BookScope) => writeScope(SCOPE_KEY, scope);

/** 最好成绩：最高分（一局答对的题数）、最长连对 */
export interface Best {
  score: number;
  streak: number;
}

export function getBest(): Best {
  try {
    const b = JSON.parse(localStorage.getItem(BEST_KEY) ?? "null");
    return { score: Number(b?.score) || 0, streak: Number(b?.streak) || 0 };
  } catch {
    return { score: 0, streak: 0 };
  }
}

/** 记下一局的成绩，返回哪项破了纪录 */
export function saveBest(score: number, streak: number): { score: boolean; streak: boolean } {
  const old = getBest();
  const broke = { score: score > old.score, streak: streak > old.streak };
  if (broke.score || broke.streak)
    localStorage.setItem(BEST_KEY, JSON.stringify({ score: Math.max(score, old.score), streak: Math.max(streak, old.streak) }));
  return broke;
}

/** 能用来出题的词：学过（至少有一张卡）、没暂停、有中文释义 */
export const isPlayable = (w: Word) => w.cards.length > 0 && !w.suspended && w.meaning.trim() !== "";

/** 在不在范围里（全部 / 未加入单词本 / 某个单词本） */
export const inScope = (w: Word, scope: BookScope) =>
  scope === null ? true : scope === NO_BOOK ? w.books.length === 0 : inBook(w, scope);

/** 打乱（返回新数组） */
export function shuffle<T>(items: T[], rand = Math.random): T[] {
  const a = [...items];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** 释义第一行开头的词性（n. / v. / adj.），用来挑词性相同的干扰项 */
const posTag = (w: Word) => w.meaning.trim().match(/^([a-z]+)\./i)?.[1].toLowerCase() ?? "";

export interface Question {
  word: Word;
  kind: ChallengeKind;
  /** 选项：看词选义时显示释义，其余显示单词 */
  options: { word: Word; text: string }[];
  /** 正确选项的下标 */
  answer: number;
  /** 释义用的语言（出题时定下，中途不变） */
  lang: MeaningLang;
}

/**
 * 出一道题：从 candidates 里挑干扰项（优先词性相同的），选项文字不重复。
 * 看词选义的干扰项释义要和正确答案同一种语言（英文释义缺了会退回中文，混着出会露馅）
 */
export function makeQuestion(
  word: Word,
  kind: ChallengeKind,
  candidates: Word[],
  lang: MeaningLang,
  rand = Math.random,
): Question {
  const textOf = (w: Word) => (kind === "word" ? shownMeaning(w, lang).text.trim() : w.word);
  const answerLang = shownMeaning(word, lang).lang;
  const tag = posTag(word);
  const pool = shuffle(
    candidates.filter((c) => c.id !== word.id && c.meaning.trim() !== ""),
    rand,
  );
  // 词性相同的排前面（sort 是稳定的，同组内仍是打乱的顺序）
  if (tag) pool.sort((a, b) => Number(posTag(b) === tag) - Number(posTag(a) === tag));

  const seen = new Set([textOf(word).toLowerCase()]);
  const picked: Word[] = [];
  for (const c of pool) {
    if (picked.length >= OPTION_COUNT - 1) break;
    if (kind === "word" && shownMeaning(c, lang).lang !== answerLang) continue;
    const key = textOf(c).toLowerCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    picked.push(c);
  }
  const options = shuffle([word, ...picked], rand).map((w) => ({ word: w, text: textOf(w) }));
  return { word, kind, options, answer: options.findIndex((o) => o.word.id === word.id), lang };
}

/** 一局的状态 */
export interface Game {
  /** 出题顺序（开局时打乱），每个词出一次 */
  order: Word[];
  /** 干扰项从这里挑（全部有释义的词） */
  candidates: Word[];
  kinds: ChallengeKind[];
  /** 当前第几题（order 的下标） */
  index: number;
  question: Question;
  /** 选了哪个选项；null 是还没选 */
  picked: number | null;
  lives: number;
  score: number;
  streak: number;
  bestStreak: number;
  /** 答错的词（按顺序） */
  wrong: Word[];
  /** 结束原因：命用完 / 全部答完 / 中途结束；null 是还在进行 */
  over: null | "lost" | "cleared" | "quit";
  /** 这局破了哪项纪录（结束时算） */
  record: { score: boolean; streak: boolean } | null;
}

const randomKind = (kinds: ChallengeKind[], rand: () => number) => kinds[Math.floor(rand() * kinds.length)];

/** 开一局 */
export function newGame(
  pool: Word[],
  candidates: Word[],
  kinds: ChallengeKind[],
  lang: MeaningLang,
  rand = Math.random,
): Game {
  const order = shuffle(pool, rand);
  return {
    order,
    candidates,
    kinds,
    index: 0,
    question: makeQuestion(order[0], randomKind(kinds, rand), candidates, lang, rand),
    picked: null,
    lives: LIVES,
    score: 0,
    streak: 0,
    bestStreak: 0,
    wrong: [],
    over: null,
    record: null,
  };
}

/** 作答：算分、扣命（命用完了也先停在这题看答案，点下一步才结束） */
export function answer(g: Game, choice: number): Game {
  if (g.picked !== null || g.over) return g;
  const right = choice === g.question.answer;
  const streak = right ? g.streak + 1 : 0;
  const next: Game = {
    ...g,
    picked: choice,
    score: g.score + (right ? 1 : 0),
    streak,
    bestStreak: Math.max(g.bestStreak, streak),
    lives: right ? g.lives : g.lives - 1,
    wrong: right ? g.wrong : [...g.wrong, g.question.word],
  };
  return next;
}

/** 下一题；命用完了就结束，题出完了就是通关 */
export function nextQuestion(g: Game, lang: MeaningLang, rand = Math.random): Game {
  if (g.over || g.picked === null) return g;
  if (g.lives <= 0) return finish(g, "lost");
  const index = g.index + 1;
  if (index >= g.order.length) return finish(g, "cleared");
  return {
    ...g,
    index,
    picked: null,
    question: makeQuestion(g.order[index], randomKind(g.kinds, rand), g.candidates, lang, rand),
  };
}

/** 结束一局，记最好成绩 */
export function finish(g: Game, why: "lost" | "cleared" | "quit"): Game {
  if (g.over) return g;
  return { ...g, over: why, record: saveBest(g.score, g.bestStreak) };
}
