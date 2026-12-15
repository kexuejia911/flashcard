import { FormEvent, useEffect, useRef, useState } from "react";
import { Word, addWord, deleteWord, fetchAudio, formatDue, listWords, playWord } from "./api";

const POS_OPTIONS = ["n.", "v.", "adj.", "adv.", "prep.", "conj.", "pron.", "phr."];

export default function WordList({ onChanged }: { onChanged: () => void }) {
  const [words, setWords] = useState<Word[]>([]);
  const [word, setWord] = useState("");
  const [pos, setPos] = useState("");
  const [note, setNote] = useState("");
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);
  const [confirmId, setConfirmId] = useState<number | null>(null);
  const [fetchingId, setFetchingId] = useState<number | null>(null);
  const wordInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    listWords()
      .then(setWords)
      .catch((e) => setMessage({ text: String(e), error: true }));
  }, []);

  async function onAdd(e: FormEvent) {
    e.preventDefault();
    if (!word.trim() || adding) return;
    setAdding(true);
    setMessage(null);
    try {
      const w = await addWord(word, pos, note);
      setWords((ws) => [w, ...ws]);
      onChanged();
      setWord("");
      setPos("");
      setNote("");
      setMessage({
        text: w.audioFile
          ? `已添加「${w.word}」，并下载了真人发音`
          : `已添加「${w.word}」，没取到真人发音，将使用系统语音`,
      });
      wordInput.current?.focus();
    } catch (err) {
      setMessage({ text: String(err), error: true });
    } finally {
      setAdding(false);
    }
  }

  async function onDelete(id: number) {
    if (confirmId !== id) {
      setConfirmId(id);
      return;
    }
    try {
      await deleteWord(id);
      setWords((ws) => ws.filter((w) => w.id !== id));
      onChanged();
    } catch (err) {
      setMessage({ text: String(err), error: true });
    } finally {
      setConfirmId(null);
    }
  }

  async function onFetchAudio(w: Word) {
    setFetchingId(w.id);
    try {
      const updated = await fetchAudio(w.id);
      setWords((ws) => ws.map((x) => (x.id === w.id ? updated : x)));
      setMessage(
        updated.audioFile
          ? { text: `已下载「${w.word}」的真人发音` }
          : { text: `词典里没有「${w.word}」的真人发音`, error: true },
      );
    } catch (err) {
      setMessage({ text: String(err), error: true });
    } finally {
      setFetchingId(null);
    }
  }

  return (
    <>
      <p className="count">共 {words.length} 个单词</p>

      <form className="add-form" onSubmit={onAdd}>
        <input
          ref={wordInput}
          className="word-input"
          value={word}
          onChange={(e) => setWord(e.target.value)}
          placeholder="英文单词"
          autoFocus
          spellCheck={false}
        />
        <input
          className="pos-input"
          value={pos}
          onChange={(e) => setPos(e.target.value)}
          placeholder="词性"
          list="pos-options"
        />
        <datalist id="pos-options">
          {POS_OPTIONS.map((p) => (
            <option key={p} value={p} />
          ))}
        </datalist>
        <input
          className="note-input"
          value={note}
          onChange={(e) => setNote(e.target.value)}
          placeholder="备注（释义、例句…）"
        />
        <button type="submit" disabled={!word.trim() || adding}>
          {adding ? "添加中…" : "添加"}
        </button>
      </form>

      {message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>}

      {words.length === 0 ? (
        <p className="empty">还没有单词，在上面添加一个吧。</p>
      ) : (
        <ul className="word-list">
          {words.map((w) => (
            <li key={w.id} onMouseLeave={() => confirmId === w.id && setConfirmId(null)}>
              <button
                className="play"
                title={w.audioFile ? "播放真人发音" : "系统语音朗读"}
                onClick={() => playWord(w)}
              >
                🔊
              </button>
              <div className="info">
                <div className="line">
                  <span className="word">{w.word}</span>
                  {w.pos && <span className="pos">{w.pos}</span>}
                  <span className={w.audioFile ? "tag real" : "tag tts"}>
                    {w.audioFile ? "真人" : "系统语音"}
                  </span>
                  <span className="due">{formatDue(w)}</span>
                </div>
                {w.note && <div className="note">{w.note}</div>}
              </div>
              {!w.audioFile && (
                <button
                  className="ghost"
                  disabled={fetchingId === w.id}
                  onClick={() => onFetchAudio(w)}
                >
                  {fetchingId === w.id ? "获取中…" : "获取真人发音"}
                </button>
              )}
              <button
                className={confirmId === w.id ? "danger confirm" : "danger"}
                onClick={() => onDelete(w.id)}
              >
                {confirmId === w.id ? "确认删除" : "删除"}
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
