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
}

export const listWords = () => invoke<Word[]>("list_words");

export const addWord = (word: string, pos: string, note: string) =>
  invoke<Word>("add_word", { word, pos, note });

export const deleteWord = (id: number) => invoke<void>("delete_word", { id });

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
