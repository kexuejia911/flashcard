import { FormEvent, KeyboardEvent, useEffect, useRef, useState } from "react";
import {
  Word,
  addWord,
  deleteWord,
  fetchAudio,
  formatDue,
  listWords,
  matchesQuery,
  playWord,
  updateWord,
} from "./api";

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
  const [editingId, setEditingId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const wordInput = useRef<HTMLInputElement>(null);
  const searchInput = useRef<HTMLInputElement>(null);

  // Ctrl+F 聚焦搜索框
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchInput.current?.focus();
        searchInput.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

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

  async function onSave(id: number, word: string, pos: string, note: string) {
    const old = words.find((w) => w.id === id);
    const updated = await updateWord(id, word, pos, note); // 出错时抛给编辑框显示
    setWords((ws) => ws.map((x) => (x.id === id ? updated : x)));
    setEditingId(null);
    if (old && old.word.toLowerCase() !== updated.word.toLowerCase()) {
      setMessage(
        updated.audioFile
          ? { text: `已修改为「${updated.word}」，并重新下载了真人发音` }
          : { text: `已修改为「${updated.word}」，没取到真人发音，将使用系统语音` },
      );
    } else {
      setMessage({ text: `已保存「${updated.word}」` });
    }
  }

  const shown = words.filter((w) => matchesQuery(w, query));

  return (
    <>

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

      <div className="list-bar">
        <span className="count">
          {query.trim() ? `找到 ${shown.length} / ${words.length} 个单词` : `共 ${words.length} 个单词`}
        </span>
        <div className="search">
          <input
            ref={searchInput}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && setQuery("")}
            placeholder="搜索单词、词性、备注（Ctrl+F）"
            spellCheck={false}
          />
          {query && (
            <button className="clear" title="清空" onClick={() => setQuery("")}>
              ×
            </button>
          )}
        </div>
      </div>

      {words.length === 0 ? (
        <p className="empty">还没有单词，在上面添加一个吧。</p>
      ) : shown.length === 0 ? (
        <p className="empty">没有找到包含「{query.trim()}」的单词。</p>
      ) : (
        <ul className="word-list">
          {shown.map((w) =>
            editingId === w.id ? (
              <EditRow
                key={w.id}
                word={w}
                onSave={(word, pos, note) => onSave(w.id, word, pos, note)}
                onCancel={() => setEditingId(null)}
              />
            ) : (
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
              <button className="ghost" onClick={() => setEditingId(w.id)}>
                编辑
              </button>
              <button
                className={confirmId === w.id ? "danger confirm" : "danger"}
                onClick={() => onDelete(w.id)}
              >
                {confirmId === w.id ? "确认删除" : "删除"}
              </button>
            </li>
            ),
          )}
        </ul>
      )}
    </>
  );
}

/** 行内编辑：回车保存，Esc 取消 */
function EditRow({
  word: w,
  onSave,
  onCancel,
}: {
  word: Word;
  onSave: (word: string, pos: string, note: string) => Promise<void>;
  onCancel: () => void;
}) {
  const [word, setWord] = useState(w.word);
  const [pos, setPos] = useState(w.pos);
  const [note, setNote] = useState(w.note);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function save(e?: FormEvent) {
    e?.preventDefault();
    if (!word.trim() || saving) return;
    setSaving(true);
    setError(null);
    try {
      await onSave(word, pos, note);
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") onCancel();
  }

  return (
    <li className="editing">
      <form className="edit-form" onSubmit={save} onKeyDown={onKeyDown}>
        <div className="edit-fields">
          <input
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
          <input
            className="note-input"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="备注（释义、例句…）"
          />
          <button type="submit" disabled={!word.trim() || saving}>
            {saving ? "保存中…" : "保存"}
          </button>
          <button type="button" className="ghost" onClick={onCancel}>
            取消
          </button>
        </div>
        {error && <p className="msg error">{error}</p>}
      </form>
    </li>
  );
}
