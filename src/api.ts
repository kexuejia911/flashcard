import { invoke } from "@tauri-apps/api/core";

export interface Word {
  id: number;
  word: string;
  /** 词性，如 n. / v. / adj. */
  pos: string;
  /** 备注 */
  note: string;
  /** 本地真人发音文件名，没有则为 null */
  audioFile: string | null;
  createdAt: number;
  /** 下次复习时间（Unix 秒），null 表示新词 */
  dueAt: number | null;
  srs: SrsState | null;
}

export interface SrsState {
  reps: number;
  lapses: number;
  ease: number;
  intervalDays: number;
}

export interface ReviewItem {
  word: Word;
  /** 重来 / 困难 / 良好 / 简单 各自多久后再出现（秒） */
  previews: [number, number, number, number];
}

export const listWords = () => invoke<Word[]>("list_words");

/** 本地时间今天结束时刻（Unix 秒）：今天内到期的都算待复习。 */
export function endOfToday(): number {
  const d = new Date();
  d.setHours(23, 59, 59, 999);
  return Math.floor(d.getTime() / 1000);
}

export const reviewQueue = () => invoke<ReviewItem[]>("review_queue", { until: endOfToday() });

export const reviewWord = (id: number, rating: 1 | 2 | 3 | 4) =>
  invoke<ReviewItem>("review_word", { id, rating });

/** 把秒数格式化成"10分钟 / 3天 / 2.5个月 / 1.2年" */
export function formatDuration(secs: number): string {
  const min = secs / 60;
  if (min < 60) return `${Math.max(1, Math.round(min))}分钟`;
  const hours = min / 60;
  if (hours < 24) return `${Math.round(hours)}小时`;
  const days = hours / 24;
  if (days < 30) return `${Math.round(days)}天`;
  if (days < 365) return `${trim(days / 30)}个月`;
  return `${trim(days / 365)}年`;
}

const trim = (n: number) => (Math.round(n * 10) / 10).toString();

/** 单词列表里显示的复习状态 */
export function formatDue(w: Word): string {
  if (w.dueAt === null) return "新词";
  if (w.dueAt <= endOfToday()) return "今天复习";
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  const due = new Date(w.dueAt * 1000);
  due.setHours(0, 0, 0, 0);
  const days = Math.round((due.getTime() - startOfToday.getTime()) / 86_400_000);
  return days === 1 ? "明天复习" : `${days}天后复习`;
}

export const addWord = (word: string, pos: string, note: string) =>
  invoke<Word>("add_word", { word, pos, note });

export const updateWord = (id: number, word: string, pos: string, note: string) =>
  invoke<Word>("update_word", { id, word, pos, note });

/** 搜索：单词、词性、备注里包含关键字（不区分大小写） */
export function matchesQuery(w: Word, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [w.word, w.pos, w.note].some((s) => s.toLowerCase().includes(q));
}

export const deleteWord =(id: number) => invoke<void>("delete_word", { id });

export const fetchAudio = (id: number) => invoke<Word>("fetch_audio", { id });

let current: HTMLAudioElement | null = null;

/** 播放读音：有真人发音就播 mp3，否则用 Windows 自带英文语音朗读。 */
export async function playWord(w: Word): Promise<void> {
  current?.pause();
  speechSynthesis.cancel();

  if (w.audioFile) {
    try {
      const buf = await invoke<ArrayBuffer>("get_audio", { id: w.id });
      const url = URL.createObjectURL(new Blob([buf], { type: "audio/mpeg" }));
      current = new Audio(url);
      current.onended = () => URL.revokeObjectURL(url);
      await current.play();
      return;
    } catch (e) {
      console.warn("真人发音播放失败，改用系统语音", e);
    }
  }
  speak(w.word);
}

function speak(text: string) {
  const u = new SpeechSynthesisUtterance(text);
  u.lang = "en-US";
  const voice = speechSynthesis.getVoices().find((v) => v.lang.startsWith("en"));
  if (voice) u.voice = voice;
  u.rate = 0.9;
  speechSynthesis.speak(u);
}
