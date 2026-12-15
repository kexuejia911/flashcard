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
  /** 下次复习时间（Unix 秒），null 表示新词 */
  dueAt: number | null;
  srs: SrsState | null;
  /** 已暂停：不进复习队列，进度保留 */
  suspended: boolean;
  /** 加了星标 */
  flagged: boolean;
  /** 词性 / 中文释义 / 英文释义是自己改过的（不是词库原样） */
  customized: boolean;
}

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

export const reviewQueue = () =>
  invoke<Word[]>("review_queue", {
    since: startOfToday(),
    until: endOfToday(),
    newLimit: getNewLimit(),
  });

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

export const reviewStats = () =>
  invoke<Stats>("review_stats", { utcOffset: -new Date().getTimezoneOffset() * 60 });

export const reviewWord = (id: number, rating: 1 | 2 | 3 | 4) =>
  invoke<Word>("review_word", { id, rating });

/** 撤销这个词最近一次评分，恢复成评分前的 `before`（复习页自己记着） */
export const undoReview = (before: Word) =>
  invoke<Word>("undo_review", { id: before.id, prev: before.srs, prevDueAt: before.dueAt });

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

export function wordStatus(w: Word): WordStatus {
  if (w.srs === null) return "new";
  if (w.srs.phase !== "review") return "learning";
  return w.srs.intervalDays >= MASTERED_DAYS ? "mastered" : "young";
}

/** 今天（本地时间）之内到期，要复习的 */
export const isDueToday = (w: Word) => !w.suspended && w.dueAt !== null && w.dueAt <= endOfToday();

/** 忘了这么多次就算"顽固词"，提示用户加备注 / 例句帮助记忆 */
export const LEECH_LAPSES = 4;
export const isLeech = (w: Word) => (w.srs?.lapses ?? 0) >= LEECH_LAPSES;

/** 重置复习进度：变回新词（复习记录保留，统计不变） */
export const resetProgress = (id: number) => invoke<Word>("reset_progress", { id });

/** 暂停 / 恢复、加星标 / 取消星标（不传的不改） */
export const setWordFlags = (id: number, flags: { suspended?: boolean; flagged?: boolean }) =>
  invoke<Word>("set_word_flags", { id, suspended: flags.suspended ?? null, flagged: flags.flagged ?? null });

/** 单词列表里显示的复习状态 */
export function formatDue(w: Word): string {
  if (w.dueAt === null || w.srs === null) return t("新词", "New");
  if (w.srs.phase === "learning") return t("学习中", "Learning");
  if (w.srs.phase === "relearning") return t("重新学习", "Relearning");
  if (w.dueAt <= endOfToday()) return t("今天复习", "Due today");
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  const due = new Date(w.dueAt * 1000);
  due.setHours(0, 0, 0, 0);
  const days = Math.round((due.getTime() - startOfToday.getTime()) / 86_400_000);
  if (days === 1) return t("明天复习", "Due tomorrow");
  return t(`${days}天后复习`, `Due in ${days} days`);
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
  return [w.word, w.pos, w.meaning, w.meaningEn, w.example, w.exampleZh, w.note].some((s) =>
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
export const importWords = (path: string) => invoke<ImportResult>("import_words", { path });

/** 丢掉自己改过的词性 / 中英文释义，恢复成词库内容 */
export const resetWordContent = (id: number) => invoke<Word>("reset_word_content", { id });

export type MeaningLang = "zh" | "en";

const MEANING_LANG_KEY = "meaning.lang";

/** 释义显示中文还是英文（和界面语言分开设） */
export const getMeaningLang = (): MeaningLang => (localStorage.getItem(MEANING_LANG_KEY) === "en" ? "en" : "zh");
export const setMeaningLang = (l: MeaningLang) => localStorage.setItem(MEANING_LANG_KEY, l);

/** 按选择显示的释义：选了英文但词库里没有英文释义时，退回中文 */
export function shownMeaning(w: Word, lang: MeaningLang): { text: string; fallback: boolean } {
  if (lang === "en" && w.meaningEn) return { text: w.meaningEn, fallback: false };
  return { text: w.meaning, fallback: lang === "en" };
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
