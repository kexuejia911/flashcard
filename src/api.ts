import { invoke } from "@tauri-apps/api/core";
import { t } from "./i18n";

export interface Word {
  id: number;
  word: string;
  /** 词性，如 n. / v. / adj. */
  pos: string;
  /** 用户自己的备注 */
  note: string;
  /** 中文释义（来自离线词库，可编辑），每个词性一行 */
  meaning: string;
  /** 英文释义（来自离线词库，可编辑），每个词性一行；词库里没有时为空 */
  meaningEn: string;
  /** 英文例句（自己写的） */
  example: string;
  /** 例句中文翻译（自己写的） */
  exampleZh: string;
  /** 音标（来自离线词库），如 ˈæpl，可能为空 */
  phonetic: string;
  /** 已下载的真人发音文件名；还没下载过或没有真人发音为 null */
  audioFile: string | null;
  createdAt: number;
  /** 已经开始学的卡片（每种复习方式一张）；没有的类型就是还没学过 */
  cards: Card[];
  /** 已暂停：不进复习队列，进度保留 */
  suspended: boolean;
  /** 加了星标 */
  flagged: boolean;
  /** 词性 / 中文释义 / 英文释义是自己改过的（不是词库原样） */
  customized: boolean;
  /** 单词本（按新建顺序） */
  books: BookRef[];
  /** 第一次掌握的时间（Unix 秒），还没掌握过为 null；之后忘了也保留 */
  masteredAt: number | null;
}

/** 卡片类型（复习方式）：0 看英文想中文 / 1 看中文想英文 / 2 看中文拼写 / 3 听发音拼写 */
export type CardKind = 0 | 1 | 2 | 3;

export const CARD_KINDS: CardKind[] = [0, 1, 2, 3];

export const cardKindLabel = (k: CardKind) =>
  [
    t("看词识义", "English → meaning"),
    t("看义想词", "Meaning → English"),
    t("看义拼写", "Spell from meaning"),
    t("听音拼写", "Spell from audio"),
  ][k];

export interface Card {
  card: CardKind;
  /** 下次复习时间（Unix 秒） */
  dueAt: number;
  srs: SrsState;
}

/** 复习队列里的一项：哪个词的哪种卡 */
export interface QueueItem {
  word: Word;
  card: CardKind;
}

const CARD_KINDS_KEY = "review.cards";

/** 设置里选的复习方式（至少一种），默认只有看英文想中文 */
export function getCardKinds(): CardKind[] {
  const kinds = (localStorage.getItem(CARD_KINDS_KEY) ?? "0")
    .split(",")
    .map(Number)
    .filter((k): k is CardKind => (CARD_KINDS as number[]).includes(k));
  return kinds.length ? [...new Set(kinds)].sort((a, b) => a - b) : [0];
}

export const setCardKinds = (kinds: CardKind[]) => localStorage.setItem(CARD_KINDS_KEY, kinds.join(","));

const SHUFFLE_KEY = "review.shuffle";

/** 复习时打乱顺序，几种复习方式混在一起出 */
export const getShuffle = () => localStorage.getItem(SHUFFLE_KEY) !== "0";
export const setShuffle = (on: boolean) => localStorage.setItem(SHUFFLE_KEY, on ? "1" : "0");

/** 单词某种卡的状态；undefined 表示还没学过 */
export const cardOf = (w: Word, k: CardKind) => w.cards.find((c) => c.card === k);

/** 设置里选了的那几种卡里已经开始学的 */
export const activeCards = (w: Word) => {
  const kinds = getCardKinds();
  return w.cards.filter((c) => kinds.includes(c.card));
};

export type Phase = "learning" | "review" | "relearning";

export interface SrsState {
  /** 学习中（新词的学习步骤）/ 复习 / 重新学习（忘了之后的步骤） */
  phase: Phase;
  step: number;
  reps: number;
  lapses: number;
  /** 稳定性（天）：记忆保持率降到 90% 所需天数 */
  stability: number;
  /** 难度 1–10 */
  difficulty: number;
  intervalDays: number;
  lastReview: number;
}

export const listWords = () => invoke<Word[]>("list_words");

/** 本地时间今天结束时刻（Unix 秒）：今天内到期的都算待复习。 */
export function endOfToday(): number {
  const d = new Date();
  d.setHours(23, 59, 59, 999);
  return Math.floor(d.getTime() / 1000);
}

/** 本地时间今天开始时刻（Unix 秒） */
export function startOfToday(): number {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return Math.floor(d.getTime() / 1000);
}

const NEW_LIMIT_KEY = "review.newLimit";
export const DEFAULT_NEW_LIMIT = 20;

/** 每日新词上限，存在 localStorage */
export function getNewLimit(): number {
  const n = Number(localStorage.getItem(NEW_LIMIT_KEY));
  return localStorage.getItem(NEW_LIMIT_KEY) !== null && Number.isInteger(n) && n >= 0
    ? n
    : DEFAULT_NEW_LIMIT;
}

export function setNewLimit(n: number) {
  localStorage.setItem(NEW_LIMIT_KEY, String(n));
}

/** 今天的复习队列；设置了打乱顺序时洗牌 */
export async function reviewQueue(): Promise<QueueItem[]> {
  const items = await invoke<QueueItem[]>("review_queue", {
    since: startOfToday(),
    until: endOfToday(),
    newLimit: getNewLimit(),
    cards: getCardKinds(),
    scope: getReviewScope(),
  });
  if (getShuffle()) {
    for (let i = items.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [items[i], items[j]] = [items[j], items[i]];
    }
  }
  return items;
}

export interface Stats {
  total: number;
  /** 已暂停的词；下面四类都不含已暂停的 */
  suspended: number;
  newWords: number;
  learning: number;
  young: number;
  mastered: number;
  todayReviews: number;
  todayAgain: number;
  todayNew: number;
  totalReviews: number;
  streak: number;
  /** 最近 30 天每天复习次数，最后一个是今天 */
  history: number[];
  /** 未来 7 天每天到期数，第一个是今天 */
  forecast: number[];
}

/** 本地时区相对 UTC 的秒数（东八区为 28800），给 Rust 按本地日期分天 */
export const utcOffset = () => -new Date().getTimezoneOffset() * 60;

export const reviewStats = () => invoke<Stats>("review_stats", { utcOffset: utcOffset(), cards: getCardKinds() });

export const reviewWord = (id: number, card: CardKind, rating: 1 | 2 | 3 | 4) =>
  invoke<Word>("review_word", {
    id,
    card,
    rating,
    weights: getFsrsParams()?.weights ?? null,
    retention: getRetention(),
    // 评完分按选了的复习方式判断是不是刚掌握
    cards: getCardKinds(),
  });

/** 掌握墙上的一个词（Rust 的 achieve::Mastery） */
export interface Mastery {
  wordId: number;
  masteredAt: number;
  /** 第一次复习时间；从备份导入、没有复习记录的为 null */
  firstReview: number | null;
  /** 掌握前一共复习几次、其中「重来」几次 */
  reviews: number;
  again: number;
}

/** 掌握过的词，最近掌握的在前 */
export const masteryList = () => invoke<Mastery[]>("mastery_list");

/** 一年的复习总结（Rust 的 achieve::YearSummary） */
export interface YearSummary {
  year: number;
  reviews: number;
  again: number;
  days: number;
  longestStreak: number;
  newWords: number;
  mastered: number;
  monthlyReviews: number[];
  monthlyMastered: number[];
  bestDay: { dayStart: number; count: number } | null;
  /** 本地 0–23 点各自的复习次数 */
  hours: number[];
  hardest: { wordId: number; count: number }[];
  firstReview: number | null;
}

/** 有记录的年份，新的在前 */
export const summaryYears = () => invoke<number[]>("summary_years", { utcOffset: utcOffset() });
export const yearSummary = (year: number) => invoke<YearSummary>("year_summary", { year, utcOffset: utcOffset() });

/** 一枚成就徽章：id 是系列，target 是这一档的目标 */
export interface Achievement {
  id: string;
  target: number;
  progress: number;
  /** 解锁时间（Unix 秒）；没解锁或不知道时间（挑战类）为 null */
  unlockedAt: number | null;
}

export const achievements = () => invoke<Achievement[]>("achievements", { utcOffset: utcOffset() });

const RETENTION_KEY = "review.retention";
export const DEFAULT_RETENTION = 0.9;
export const RETENTION_MIN = 0.7;
export const RETENTION_MAX = 0.97;

/** 目标记住率：复习安排在大约还有这么大把握记得的时候 */
export function getRetention(): number {
  const n = Number(localStorage.getItem(RETENTION_KEY));
  return localStorage.getItem(RETENTION_KEY) !== null && n >= RETENTION_MIN && n <= RETENTION_MAX
    ? n
    : DEFAULT_RETENTION;
}
export const setRetention = (r: number) => localStorage.setItem(RETENTION_KEY, String(r));

/** 自动优化出的 FSRS 参数（Rust 的 optimize::Optimized + 优化时间） */
export interface FsrsParams {
  weights: number[];
  /** 用了多少次隔天以上的复习 */
  reviews: number;
  lossBefore: number;
  lossAfter: number;
  /** 没比默认好时 weights 就是默认参数 */
  improved: boolean;
  /** 优化时间，毫秒 */
  at: number;
}

const FSRS_KEY = "fsrs.params";
/** 隔天以上的复习够这么多次才开始自动优化（和 Rust 的 optimize::MIN_REVIEWS 一致） */
export const FSRS_MIN_REVIEWS = 400;

export function getFsrsParams(): FsrsParams | null {
  try {
    const p = JSON.parse(localStorage.getItem(FSRS_KEY) ?? "null");
    return p && Array.isArray(p.weights) && p.weights.length === 19 ? p : null;
  } catch {
    return null;
  }
}

export const fsrsReviewCount = () => invoke<number>("fsrs_review_count");

let optimizing = false;

/** 条件符合时在后台用复习记录优化 FSRS 参数（Rust 判断条件），结果存起来。返回是否优化了 */
export async function maybeOptimize(): Promise<boolean> {
  if (optimizing) return false;
  optimizing = true;
  try {
    const last = getFsrsParams();
    const r = await invoke<Omit<FsrsParams, "at"> | null>("auto_optimize", { lastReviews: last?.reviews ?? null });
    if (!r) return false;
    localStorage.setItem(FSRS_KEY, JSON.stringify({ ...r, at: Date.now() }));
    return true;
  } finally {
    optimizing = false;
  }
}

/** 撤销这张卡最近一次评分，恢复成评分前的 `before`（复习页自己记着） */
export function undoReview(before: Word, card: CardKind) {
  const prev = cardOf(before, card);
  return invoke<Word>("undo_review", {
    id: before.id,
    card,
    prev: prev?.srs ?? null,
    prevDueAt: prev?.dueAt ?? null,
  });
}

/** 把秒数格式化成"10分钟 / 3天 / 2.5个月 / 1.2年" */
export function formatDuration(secs: number): string {
  const min = secs / 60;
  if (min < 60) return t(`${Math.max(1, Math.round(min))}分钟`, `${Math.max(1, Math.round(min))} min`);
  const hours = min / 60;
  if (hours < 24) return t(`${Math.round(hours)}小时`, `${Math.round(hours)} h`);
  const days = hours / 24;
  if (days < 30) return t(`${Math.round(days)}天`, `${Math.round(days)} d`);
  if (days < 365) return t(`${trim(days / 30)}个月`, `${trim(days / 30)} mo`);
  return t(`${trim(days / 365)}年`, `${trim(days / 365)} y`);
}

const trim = (n: number) => (Math.round(n * 10) / 10).toString();

/** 复习间隔达到多少天算"已掌握"（和后端 db::MASTERED_DAYS 一致） */
export const MASTERED_DAYS = 21;

/** 单词所处的学习状态：没学过 / 学习中（含重新学习）/ 巩固中 / 已掌握 */
export type WordStatus = "new" | "learning" | "young" | "mastered";

/** 只看设置里选了的卡：都没学过 → 没学过；有卡在学习 / 重学步骤 → 学习中；
 *  每种都学过且间隔都达到 21 天 → 已掌握；其余 → 巩固中（和后端 db::word_status 一致） */
export function wordStatus(w: Word): WordStatus {
  const cards = activeCards(w);
  if (cards.length === 0) return "new";
  if (cards.some((c) => c.srs.phase !== "review")) return "learning";
  const all = getCardKinds().every((k) => cardOf(w, k));
  return all && cards.every((c) => c.srs.intervalDays >= MASTERED_DAYS) ? "mastered" : "young";
}

/** 最早的到期时间（只看选了的卡）；都没学过为 null */
export function nextDue(w: Word): number | null {
  const cards = activeCards(w);
  return cards.length ? Math.min(...cards.map((c) => c.dueAt)) : null;
}

/** 今天（本地时间）之内有卡到期，要复习的 */
export const isDueToday = (w: Word) => {
  const due = nextDue(w);
  return !w.suspended && due !== null && due <= endOfToday();
};

/** 忘了这么多次就算"顽固词"，提示用户加备注 / 例句帮助记忆。按忘得最多的那张卡算 */
export const LEECH_LAPSES = 4;
export const lapses = (w: Word) => Math.max(0, ...w.cards.map((c) => c.srs.lapses));
export const isLeech = (w: Word) => lapses(w) >= LEECH_LAPSES;

/** 重置复习进度：所有卡变回新卡（复习记录保留，统计不变） */
export const resetProgress = (id: number) => invoke<Word>("reset_progress", { id });

/** 单词所在的一个单词本 */
export interface BookRef {
  id: number;
  name: string;
}

/** 单词本，带单词数和今天要复习几张卡 */
export interface Book {
  id: number;
  name: string;
  createdAt: number;
  /** 里面有几个单词 */
  words: number;
  /** 今天要复习几张卡（按现在的设置算） */
  due: number;
}

/** 单词本名字最长多少个字（和后端 db::BOOK_MAX_CHARS 一致） */
export const BOOK_MAX_CHARS = 20;

/** 所有单词本，按新建顺序 */
export const listBooks = () =>
  invoke<Book[]>("list_books", {
    since: startOfToday(),
    until: endOfToday(),
    newLimit: getNewLimit(),
    cards: getCardKinds(),
  });

export const createBook = (name: string) => invoke<Book>("create_book", { name });
export const renameBook = (id: number, name: string) => invoke<Book>("rename_book", { id, name });
/** 删除单词本：单词留着 */
export const deleteBook = (id: number) => invoke<void>("delete_book", { id });

/** 往单词本里加词：单词已有就放进去，没有就新建再放进去。返回 [单词, 是不是新建的] */
export const addWordToBook = (book: number, word: string) =>
  invoke<[Word, boolean]>("add_word_to_book", { book, word });

/** 把单词所在的单词本换成 `books`（单词本 id） */
export const setWordBooks = (id: number, books: number[]) => invoke<Word>("set_word_books", { id, books });

export const inBook = (w: Word, book: number) => w.books.some((b) => b.id === book);

/** 复习范围 / 单词页的单词本筛选：null 全部；0 不在任何单词本里的（NO_BOOK）；否则是单词本 id */
export type BookScope = number | null;
export const NO_BOOK = 0;

/** 从 localStorage 读范围，认不出的当全部 */
export function readScope(key: string): BookScope {
  try {
    const v = JSON.parse(localStorage.getItem(key) ?? "null");
    return typeof v === "number" ? v : null;
  } catch {
    return null;
  }
}

export const writeScope = (key: string, scope: BookScope) => localStorage.setItem(key, JSON.stringify(scope));

/** 选的单词本已经删了就当全部 */
export const validScope = (scope: BookScope, books: { id: number }[]) =>
  scope === null || scope === NO_BOOK || books.some((b) => b.id === scope) ? scope : null;

const SCOPE_KEY = "review.scope";
export const getReviewScope = () => readScope(SCOPE_KEY);
export const setReviewScope = (scope: BookScope) => writeScope(SCOPE_KEY, scope);

/** 暂停 / 恢复、加星标 / 取消星标（不传的不改） */
export const setWordFlags = (id: number, flags: { suspended?: boolean; flagged?: boolean }) =>
  invoke<Word>("set_word_flags", { id, suspended: flags.suspended ?? null, flagged: flags.flagged ?? null });

/** 单词列表里显示的复习状态（只看选了的卡） */
export function formatDue(w: Word): string {
  const cards = activeCards(w);
  const dueAt = nextDue(w);
  if (dueAt === null) return t("未学习", "New");
  if (cards.some((c) => c.srs.phase === "relearning")) return t("重新学习", "Relearning");
  if (cards.some((c) => c.srs.phase === "learning")) return t("学习中", "Learning");
  if (dueAt <= endOfToday()) return t("今日待复习", "Due today");
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  const due = new Date(dueAt * 1000);
  due.setHours(0, 0, 0, 0);
  const days = Math.round((due.getTime() - startOfToday.getTime()) / 86_400_000);
  if (days === 1) return t("明日复习", "Due tomorrow");
  return t(`${days} 天后复习`, `Due in ${days} days`);
}

/** 添加单词；词性、释义、音标来自离线词库，词库里没有的词会报错 */
export const addWord = (word: string, note: string) => invoke<Word>("add_word", { word, note });

/** 编辑时可修改的字段 */
export type WordFields = Pick<Word, "word" | "pos" | "note" | "meaning" | "meaningEn" | "example" | "exampleZh">;

export const updateWord = (id: number, fields: WordFields) =>
  invoke<Word>("update_word", { id, fields });

/** 搜索：单词、词性、释义、例句、备注里包含关键字（不区分大小写，可搜中文） */
export function matchesQuery(w: Word, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [w.word, w.pos, w.meaning, w.meaningEn, w.example, w.exampleZh, w.note, ...w.books.map((b) => b.name)].some((s) =>
    s.toLowerCase().includes(q),
  );
}

export const deleteWord = (id: number) => invoke<void>("delete_word", { id });

export interface ImportResult {
  added: number;
  skipped: number;
  withProgress: number;
  addedIds: number[];
  /** 词库里没有、没导入的单词 */
  notFound: string[];
}

/** 导出到文件：.json 完整备份，.csv 表格。返回导出的单词数 */
export const exportWords = (path: string) => invoke<number>("export_words", { path });

/** 从 .json 备份或 .csv / .txt 表格导入；已存在的单词跳过 */
/** 导入；`book` 非空时把这一批单词都加到这个单词本（已经有的单词也加） */
/** 预设单词本（考试词汇）：preset 是标签，total 词数，owned 其中已经有的 */
export interface Preset {
  preset: string;
  total: number;
  owned: number;
}
export const listPresets = () => invoke<Preset[]>("list_presets");
/** 一键导入预设单词本，建（或用已有的）叫 book 的单词本 */
export const importPreset = (preset: string, book: string) => invoke<ImportResult>("import_preset", { preset, book });

export const importWords = (path: string, book: string) =>
  invoke<ImportResult>("import_words", { path, book: book.trim() || null });

/** 丢掉自己改过的词性 / 中英文释义，恢复成词库内容 */
export const resetWordContent = (id: number) => invoke<Word>("reset_word_content", { id });

export type MeaningLang = "zh" | "en";

const MEANING_LANG_KEY = "meaning.lang";

/** 释义显示中文还是英文（和界面语言分开设） */
export const getMeaningLang = (): MeaningLang => (localStorage.getItem(MEANING_LANG_KEY) === "en" ? "en" : "zh");
export const setMeaningLang = (l: MeaningLang) => localStorage.setItem(MEANING_LANG_KEY, l);

export type EnFont = "literata" | "andika";

const EN_FONT_KEY = "ui.enFont";

/** 英文（单词、例句、英文释义）用的字体：Literata 是词典式印刷体（默认），Andika 是给初学读写的人设计的 */
export const getEnFont = (): EnFont => (localStorage.getItem(EN_FONT_KEY) === "andika" ? "andika" : "literata");

/** 把选的英文字体挂到 <html data-en-font>，CSS 按它换 --font-en */
export const applyEnFont = () => {
  document.documentElement.dataset.enFont = getEnFont();
};

export function setEnFont(f: EnFont) {
  localStorage.setItem(EN_FONT_KEY, f);
  applyEnFont();
}

/** 按选择显示的释义：选了英文但词库里没有英文释义时，退回中文 */
export function shownMeaning(w: Word, lang: MeaningLang): { text: string; fallback: boolean; lang: MeaningLang } {
  if (lang === "en" && w.meaningEn) return { text: w.meaningEn, fallback: false, lang: "en" };
  return { text: w.meaning, fallback: lang === "en", lang: "zh" };
}

const AUTO_PLAY_KEY = "review.autoPlay";

/** 复习时每出现一张卡自动读一遍 */
export const getAutoPlay = () => localStorage.getItem(AUTO_PLAY_KEY) !== "0";
export const setAutoPlay = (on: boolean) => localStorage.setItem(AUTO_PLAY_KEY, on ? "1" : "0");

const ONLINE_AUDIO_KEY = "audio.online";

/** 是否使用真人发音（第一次播放时联网下载）；关掉就只用系统语音 */
export const getOnlineAudio = () => localStorage.getItem(ONLINE_AUDIO_KEY) !== "0";
export const setOnlineAudio = (on: boolean) => localStorage.setItem(ONLINE_AUDIO_KEY, on ? "1" : "0");

let current: HTMLAudioElement | null = null;

/** 播放读音：有真人发音就播 mp3（本地还没有时第一次播放才下载），否则用系统英文语音朗读。 */
export async function playWord(w: Word): Promise<void> {
  current?.pause();
  speechSynthesis.cancel();

  const online = getOnlineAudio();
  if (online || w.audioFile) {
    try {
      const buf = await invoke<ArrayBuffer>("get_audio", { word: w.word, download: online });
      const url = URL.createObjectURL(new Blob([buf], { type: "audio/mpeg" }));
      current = new Audio(url);
      current.onended = () => URL.revokeObjectURL(url);
      await current.play();
      return;
    } catch (e) {
      console.info("没有真人发音，改用系统语音：", e);
    }
  }
  speak(w.word);
}

/** 用系统英文语音朗读任意文本（例句） */
export function speak(text: string) {
  current?.pause();
  speechSynthesis.cancel();
  const u = new SpeechSynthesisUtterance(text);
  u.lang = "en-US";
  const voice = speechSynthesis.getVoices().find((v) => v.lang.startsWith("en"));
  if (voice) u.voice = voice;
  u.rate = 0.9;
  speechSynthesis.speak(u);
}
