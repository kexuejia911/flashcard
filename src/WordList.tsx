import { FormEvent, KeyboardEvent, useEffect, useRef, useState } from "react";
import Transfer from "./Transfer";
import {
  ImportResult,
  Word,
  WordFields,
  addWord,
  completeWord,
  deleteWord,
  describeAuto,
  formatDue,
  isDueToday,
  isIncomplete,
  isLeech,
  listWords,
  matchesQuery,
  playWord,
  resetWordContent,
  setWordFlags,
  speak,
  updateWord,
  wordStatus,
} from "./api";

const POS_OPTIONS = ["n.", "v.", "adj.", "adv.", "prep.", "conj.", "pron.", "phr."];

/** 根据拿到的自动内容生成提示，如"已添加「x」：真人发音、释义、例句已自动获取" */
function autoMessage(prefix: string, w: Word) {
  const { got, missing } = describeAuto(w);
  if (missing.length === 0) return { text: `${prefix}，${got.join("、")}已自动获取` };
  const tail = missing.includes("真人发音") ? "（读音将使用系统语音）" : "";
  return {
    text: got.length
      ? `${prefix}，${got.join("、")}已获取；没取到${missing.join("、")}${tail}`
      : `${prefix}，没取到${missing.join("、")}${tail}`,
  };
}

type Filter = "all" | "due" | "new" | "learning" | "young" | "mastered" | "flagged" | "leech" | "suspended";
type Sort = "added-desc" | "added-asc" | "due" | "alpha";

const FILTER_KEY = "words.filter";
const SORT_KEY = "words.sort";

// 状态几类不含已暂停的（和统计页一致），已暂停单独一类
const FILTERS: { key: Filter; label: string; test: (w: Word) => boolean }[] = [
  { key: "all", label: "全部", test: () => true },
  { key: "due", label: "今天要复习", test: isDueToday },
  { key: "new", label: "没学过", test: (w) => !w.suspended && wordStatus(w) === "new" },
  { key: "learning", label: "学习中", test: (w) => !w.suspended && wordStatus(w) === "learning" },
  { key: "young", label: "巩固中", test: (w) => !w.suspended && wordStatus(w) === "young" },
  { key: "mastered", label: "已掌握", test: (w) => !w.suspended && wordStatus(w) === "mastered" },
  { key: "flagged", label: "★ 星标", test: (w) => w.flagged },
  { key: "leech", label: "顽固词", test: isLeech },
  { key: "suspended", label: "已暂停", test: (w) => w.suspended },
];

/** 到期时间排序：没学过的排在最后 */
const dueKey = (w: Word) => w.dueAt ?? Number.MAX_SAFE_INTEGER;

const SORTS: Record<Sort, { label: string; compare: (a: Word, b: Word) => number }> = {
  "added-desc": { label: "最近添加", compare: (a, b) => b.createdAt - a.createdAt || b.id - a.id },
  "added-asc": { label: "最早添加", compare: (a, b) => a.createdAt - b.createdAt || a.id - b.id },
  due: { label: "最先到期", compare: (a, b) => dueKey(a) - dueKey(b) || a.id - b.id },
  alpha: { label: "字母顺序", compare: (a, b) => a.word.localeCompare(b.word, "en", { sensitivity: "base" }) },
};

export default function WordList({ onChanged }: { onChanged: () => void }) {
  const [words, setWords] = useState<Word[]>([]);
  const [word, setWord] = useState("");
  const [note, setNote] = useState("");
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);
  const [confirmId, setConfirmId] = useState<number | null>(null);
  const [completingId, setCompletingId] = useState<number | null>(null);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  // 上次选的筛选和排序（localStorage 里的值不认识就用默认）
  const [filter, setFilter] = useState<Filter>(() => {
    const f = localStorage.getItem(FILTER_KEY);
    return FILTERS.some((x) => x.key === f) ? (f as Filter) : "all";
  });
  const [sort, setSort] = useState<Sort>(() => {
    const s = localStorage.getItem(SORT_KEY);
    return s && s in SORTS ? (s as Sort) : "added-desc";
  });
  const [showTransfer, setShowTransfer] = useState(false);
  const [batch, setBatch] = useState<{ done: number; total: number } | null>(null);
  const batchCancel = useRef(false);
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

  // 离开页面时停止批量补全
  useEffect(
    () => () => {
      batchCancel.current = true;
    },
    [],
  );

  useEffect(() => {
    listWords()
      .then(setWords)
      .catch((e) => setMessage({ text: String(e), error: true }));
  }, []);

  const replace = (updated: Word) =>
    setWords((ws) => ws.map((x) => (x.id === updated.id ? updated : x)));

  async function onAdd(e: FormEvent) {
    e.preventDefault();
    if (!word.trim() || adding) return;
    setAdding(true);
    setMessage(null);
    try {
      const w = await addWord(word, note);
      setWords((ws) => [w, ...ws]);
      onChanged();
      setWord("");
      setNote("");
      setMessage(autoMessage(`已添加「${w.word}」`, w));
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

  async function toggleFlag(w: Word) {
    try {
      replace(await setWordFlags(w.id, { flagged: !w.flagged }));
    } catch (err) {
      setMessage({ text: String(err), error: true });
    }
  }

  async function toggleSuspend(w: Word) {
    try {
      replace(await setWordFlags(w.id, { suspended: !w.suspended }));
      setMessage({
        text: w.suspended ? `已恢复「${w.word}」，会重新出现在复习里` : `已暂停「${w.word}」，复习时不会再出现`,
      });
      onChanged();
    } catch (err) {
      setMessage({ text: String(err), error: true });
    }
  }

  async function onComplete(w: Word) {
    setCompletingId(w.id);
    try {
      const updated = await completeWord(w.id);
      replace(updated);
      setMessage(autoMessage(`「${w.word}」联网补全完成`, updated));
    } catch (err) {
      setMessage({ text: String(err), error: true });
    } finally {
      setCompletingId(null);
    }
  }

  async function onSave(id: number, fields: WordFields) {
    const old = words.find((w) => w.id === id);
    const updated = await updateWord(id, fields); // 出错时抛给编辑框显示
    replace(updated);
    setEditingId(null);
    if (old && old.word.toLowerCase() !== updated.word.toLowerCase()) {
      setMessage(autoMessage(`已修改为「${updated.word}」`, updated));
    } else {
      setMessage({ text: `已保存「${updated.word}」` });
    }
  }

  async function onReset(id: number) {
    const updated = await resetWordContent(id); // 出错时抛给编辑框显示
    replace(updated);
    setEditingId(null);
    setMessage({ text: `「${updated.word}」已恢复成词典内容` });
  }

  /** 逐个联网补全（导入后用）；连续失败 3 次就当作没联网，停下 */
  async function runBatch(ids: number[]) {
    batchCancel.current = false;
    setBatch({ done: 0, total: ids.length });
    let failedInRow = 0;
    for (let i = 0; i < ids.length; i++) {
      if (batchCancel.current) break;
      try {
        replace(await completeWord(ids[i]));
        failedInRow = 0;
      } catch {
        failedInRow += 1;
        if (failedInRow >= 3) {
          setMessage({
            text: "连续几次联网失败，已暂停补全。联网后可以在列表里点「联网补全」",
            error: true,
          });
          break;
        }
      }
      setBatch({ done: i + 1, total: ids.length });
    }
    setBatch(null);
  }

  async function onImported(r: ImportResult) {
    const ws = await listWords();
    setWords(ws);
    onChanged();
    const todo = r.addedIds.filter((id) => {
      const w = ws.find((x) => x.id === id);
      return w && isIncomplete(w);
    });
    if (todo.length) runBatch(todo);
  }

  function chooseFilter(f: Filter) {
    setFilter(f);
    localStorage.setItem(FILTER_KEY, f);
  }

  function chooseSort(s: Sort) {
    setSort(s);
    localStorage.setItem(SORT_KEY, s);
  }

  const counts = Object.fromEntries(FILTERS.map((f) => [f.key, words.filter(f.test).length])) as Record<
    Filter,
    number
  >;
  const activeFilter = FILTERS.find((f) => f.key === filter) ?? FILTERS[0];
  const shown = words.filter((w) => activeFilter.test(w) && matchesQuery(w, query)).sort(SORTS[sort].compare);
  const narrowed = query.trim() !== "" || filter !== "all";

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
          className="note-input"
          value={note}
          onChange={(e) => setNote(e.target.value)}
          placeholder="备注（可选）"
        />
        <button type="submit" disabled={!word.trim() || adding}>
          {adding ? "添加中…" : "添加"}
        </button>
      </form>

      {/* 编辑表单的词性候选 */}
      <datalist id="pos-options">
        {POS_OPTIONS.map((p) => (
          <option key={p} value={p} />
        ))}
      </datalist>

      {message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>}

      <div className="list-bar">
        <span className="count">
          {narrowed ? `找到 ${shown.length} / ${words.length} 个单词` : `共 ${words.length} 个单词`}
        </span>
        <button
          className={showTransfer ? "ghost active" : "ghost"}
          onClick={() => setShowTransfer((v) => !v)}
        >
          导入 / 导出
        </button>
        <span className="spacer" />
        <div className="search">
          <input
            ref={searchInput}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && setQuery("")}
            placeholder="搜索单词、释义、例句（Ctrl+F）"
            spellCheck={false}
          />
          {query && (
            <button className="clear" title="清空" onClick={() => setQuery("")}>
              ×
            </button>
          )}
        </div>
      </div>

      {words.length > 0 && (
        <div className="filter-bar">
          <div className="chips">
            {FILTERS.map((f) => (
              <button
                key={f.key}
                className={filter === f.key ? "chip active" : "chip"}
                onClick={() => chooseFilter(f.key)}
              >
                {f.label}
                <span className="chip-count">{counts[f.key]}</span>
              </button>
            ))}
          </div>
          <select value={sort} onChange={(e) => chooseSort(e.target.value as Sort)} title="排序">
            {(Object.keys(SORTS) as Sort[]).map((k) => (
              <option key={k} value={k}>
                {SORTS[k].label}
              </option>
            ))}
          </select>
        </div>
      )}

      {showTransfer && <Transfer onImported={onImported} onMessage={setMessage} />}

      {batch && (
        <div className="batch">
          <span>
            正在联网补全导入的单词 {batch.done} / {batch.total}
          </span>
          <div className="progress">
            <div style={{ width: `${(batch.done / batch.total) * 100}%` }} />
          </div>
          <button className="ghost" onClick={() => (batchCancel.current = true)}>
            停止
          </button>
        </div>
      )}

      {words.length === 0 ? (
        <p className="empty">还没有单词，在上面添加一个，或者用「导入 / 导出」批量导入。</p>
      ) : shown.length === 0 ? (
        <p className="empty">
          {query.trim()
            ? `「${activeFilter.label}」里没有找到包含「${query.trim()}」的单词。`
            : `「${activeFilter.label}」里没有单词。`}
        </p>
      ) : (
        <ul className="word-list">
          {shown.map((w) =>
            editingId === w.id ? (
              <EditRow
                key={w.id}
                word={w}
                onSave={(fields) => onSave(w.id, fields)}
                onReset={() => onReset(w.id)}
                onCancel={() => setEditingId(null)}
              />
            ) : (
              <li
                key={w.id}
                className={w.suspended ? "suspended" : undefined}
                onMouseLeave={() => confirmId === w.id && setConfirmId(null)}
              >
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
                    <button
                      className={w.flagged ? "star on" : "star"}
                      title={w.flagged ? "取消星标" : "加星标"}
                      onClick={() => toggleFlag(w)}
                    >
                      {w.flagged ? "★" : "☆"}
                    </button>
                    {w.pos && <span className="pos">{w.pos}</span>}
                    <span className={w.audioFile ? "tag real" : "tag tts"}>
                      {w.audioFile ? "真人" : "系统语音"}
                    </span>
                    {w.customized && (
                      <span className="tag edited" title="释义或例句是自己改过的">
                        已改
                      </span>
                    )}
                    {isLeech(w) && (
                      <span className="tag leech" title={`已经忘了 ${w.srs?.lapses} 次，试试加个备注或换个例句`}>
                        顽固词
                      </span>
                    )}
                    <span className="due">{w.suspended ? "已暂停" : formatDue(w)}</span>
                  </div>
                  {w.meaning && <div className="meaning">{w.meaning}</div>}
                  {w.example && (
                    <div className="example">
                      <span
                        className="example-en"
                        title="点击朗读例句"
                        onClick={() => speak(w.example)}
                      >
                        {w.example}
                      </span>
                      {w.exampleZh && <span className="example-zh">{w.exampleZh}</span>}
                    </div>
                  )}
                  {w.note && <div className="note">备注：{w.note}</div>}
                </div>
                <div className="actions">
                  {isIncomplete(w) && (
                    <button
                      className="ghost"
                      disabled={completingId === w.id}
                      title={`联网获取：${describeAuto(w).missing.join("、")}`}
                      onClick={() => onComplete(w)}
                    >
                      {completingId === w.id ? "补全中…" : "联网补全"}
                    </button>
                  )}
                  <button className="ghost" onClick={() => setEditingId(w.id)}>
                    编辑
                  </button>
                  <button
                    className="ghost"
                    title={w.suspended ? "恢复复习" : "暂停复习：不再出现在复习里，进度保留"}
                    onClick={() => toggleSuspend(w)}
                  >
                    {w.suspended ? "恢复" : "暂停"}
                  </button>
                  <button
                    className={confirmId === w.id ? "danger confirm" : "danger"}
                    onClick={() => onDelete(w.id)}
                  >
                    {confirmId === w.id ? "确认删除" : "删除"}
                  </button>
                </div>
              </li>
            ),
          )}
        </ul>
      )}
    </>
  );
}

/** 行内编辑：Ctrl+回车 保存，Esc 取消 */
function EditRow({
  word: w,
  onSave,
  onReset,
  onCancel,
}: {
  word: Word;
  onSave: (fields: WordFields) => Promise<void>;
  onReset: () => Promise<void>;
  onCancel: () => void;
}) {
  const [f, setF] = useState<WordFields>({
    word: w.word,
    pos: w.pos,
    note: w.note,
    meaning: w.meaning,
    example: w.example,
    exampleZh: w.exampleZh,
  });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = (key: keyof WordFields) => (e: { target: { value: string } }) =>
    setF((old) => ({ ...old, [key]: e.target.value }));

  async function save(e?: FormEvent) {
    e?.preventDefault();
    if (!f.word.trim() || saving) return;
    setSaving(true);
    setError(null);
    try {
      await onSave(f);
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }

  async function reset() {
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      await onReset();
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") onCancel();
    // 释义是多行文本框，回车换行；Ctrl+回车 在哪儿都能保存
    if (e.key === "Enter" && e.ctrlKey) save();
  }

  return (
    <li className="editing">
      <form className="edit-form" onSubmit={save} onKeyDown={onKeyDown}>
        <div className="edit-row">
          <input
            className="word-input"
            value={f.word}
            onChange={set("word")}
            placeholder="英文单词"
            autoFocus
            spellCheck={false}
          />
          <input
            className="pos-input"
            value={f.pos}
            onChange={set("pos")}
            placeholder="词性"
            list="pos-options"
          />
          <button type="submit" disabled={!f.word.trim() || saving}>
            {saving ? "保存中…" : "保存"}
          </button>
          <button type="button" className="ghost" onClick={onCancel}>
            取消
          </button>
          {w.customized && (
            <button
              type="button"
              className="ghost"
              disabled={saving}
              title="丢掉自己改过的词性、释义、例句，换回词典里的"
              onClick={reset}
            >
              恢复词典内容
            </button>
          )}
        </div>
        <label>
          中文释义
          <textarea value={f.meaning} onChange={set("meaning")} rows={2} />
        </label>
        <label>
          英文例句
          <input value={f.example} onChange={set("example")} spellCheck={false} />
        </label>
        <label>
          例句翻译
          <input value={f.exampleZh} onChange={set("exampleZh")} />
        </label>
        <label>
          备注
          <input value={f.note} onChange={set("note")} />
        </label>
        <p className="edit-hint">
          Ctrl+回车 保存 · Esc 取消 · 自己改的内容单独保存，不影响词典缓存 ·
          改了单词拼写时，没改过的释义和例句会换成新单词的
        </p>
        {error && <p className="msg error">{error}</p>}
      </form>
    </li>
  );
}
