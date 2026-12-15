import { FormEvent, KeyboardEvent, useEffect, useRef, useState } from "react";
import {
  Check,
  CirclePause,
  CirclePlay,
  Pencil,
  Plus,
  RotateCcw,
  Search,
  Star,
  StickyNote,
  Trash2,
  Volume2,
  X,
} from "lucide-react";
import { EmptyArt, bookColor } from "./Art";
import {
  Book,
  BookScope,
  NO_BOOK,
  Word,
  WordFields,
  addWord,
  deleteWord,
  formatDue,
  inBook,
  isDueToday,
  isLeech,
  lapses,
  listBooks,
  listWords,
  matchesQuery,
  nextDue,
  playWord,
  readScope,
  resetProgress,
  resetWordContent,
  setWordFlags,
  setWordBooks,
  shownMeaning,
  speak,
  updateWord,
  validScope,
  wordStatus,
  writeScope,
} from "./api";
import { plural, t, trError } from "./i18n";
import { useMeaningLang } from "./MeaningSwitch";

/** 编辑时可点选的词性 */
const POS_OPTIONS = ["n.", "v.", "adj.", "adv.", "prep.", "conj.", "pron.", "num.", "int.", "phr."];

type Filter = "all" | "due" | "new" | "learning" | "young" | "mastered" | "flagged" | "leech" | "suspended";
type Sort = "added-desc" | "added-asc" | "due" | "alpha";

const FILTER_KEY = "words.filter";
/** 按单词本筛选：null 全部；0 不在任何单词本里的；否则是单词本 id（存 JSON） */
const BOOK_KEY = "words.book";

/** 下次打开单词页时只看这个单词本的全部单词（从单词本页点进来用） */
export function showBookInWordList(book: number) {
  writeScope(BOOK_KEY, book);
  localStorage.setItem(FILTER_KEY, "all");
}
const SORT_KEY = "words.sort";

// 状态几类不含已暂停的（和统计页一致），已暂停单独一类
const FILTERS: {
  key: Filter;
  label: () => string;
  test: (w: Word) => boolean;
}[] = [
  { key: "all", label: () => t("全部", "All"), test: () => true },
  { key: "due", label: () => t("今日待复习", "Due today"), test: isDueToday },
  {
    key: "new",
    label: () => t("未学习", "New"),
    test: (w) => !w.suspended && wordStatus(w) === "new",
  },
  {
    key: "learning",
    label: () => t("学习中", "Learning"),
    test: (w) => !w.suspended && wordStatus(w) === "learning",
  },
  {
    key: "young",
    label: () => t("巩固中", "Young"),
    test: (w) => !w.suspended && wordStatus(w) === "young",
  },
  {
    key: "mastered",
    label: () => t("已掌握", "Mastered"),
    test: (w) => !w.suspended && wordStatus(w) === "mastered",
  },
  {
    key: "flagged",
    label: () => t("★ 星标", "★ Starred"),
    test: (w) => w.flagged,
  },
  { key: "leech", label: () => t("易忘词", "Leeches"), test: isLeech },
  {
    key: "suspended",
    label: () => t("已暂停", "Suspended"),
    test: (w) => w.suspended,
  },
];

/** 到期时间排序：没学过的排在最后 */
const dueKey = (w: Word) => nextDue(w) ?? Number.MAX_SAFE_INTEGER;

const SORTS: Record<Sort, { label: () => string; compare: (a: Word, b: Word) => number }> = {
  "added-desc": {
    label: () => t("最近添加", "Newest first"),
    compare: (a, b) => b.createdAt - a.createdAt || b.id - a.id,
  },
  "added-asc": {
    label: () => t("最早添加", "Oldest first"),
    compare: (a, b) => a.createdAt - b.createdAt || a.id - b.id,
  },
  due: {
    label: () => t("最先到期", "Due soonest"),
    compare: (a, b) => dueKey(a) - dueKey(b) || a.id - b.id,
  },
  alpha: {
    label: () => t("字母顺序", "A–Z"),
    compare: (a, b) => a.word.localeCompare(b.word, "en", { sensitivity: "base" }),
  },
};

export default function WordList({ onChanged }: { onChanged: () => void }) {
  const [words, setWords] = useState<Word[]>([]);
  const [word, setWord] = useState("");
  const [note, setNote] = useState("");
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState<{
    text: string;
    error?: boolean;
    /** 词库里没有这个词时，拼写相近的候选（点一下填进输入框） */
    suggest?: { word: string; options: string[] };
  } | null>(null);
  const [confirmId, setConfirmId] = useState<number | null>(null);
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
  const [bookFilter, setBookFilter] = useState<BookScope>(() => readScope(BOOK_KEY));
  const [books, setBooks] = useState<Book[]>([]);
  const [meaningLang] = useMeaningLang();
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
    listBooks().then(setBooks, () => {});
    listWords()
      .then(setWords)
      .catch((e) => setMessage({ text: trError(e), error: true }));
  }, []);

  const replace = (updated: Word) => setWords((ws) => ws.map((x) => (x.id === updated.id ? updated : x)));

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
      setMessage({ text: t(`已添加「${w.word}」`, `Added "${w.word}"`) });
      wordInput.current?.focus();
    } catch (err) {
      setMessage({ text: trError(err), error: true, suggest: parseSuggest(err) });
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
      setMessage({ text: trError(err), error: true });
    } finally {
      setConfirmId(null);
    }
  }

  async function toggleFlag(w: Word) {
    try {
      replace(await setWordFlags(w.id, { flagged: !w.flagged }));
    } catch (err) {
      setMessage({ text: trError(err), error: true });
    }
  }

  async function toggleSuspend(w: Word) {
    try {
      replace(await setWordFlags(w.id, { suspended: !w.suspended }));
      setMessage({
        text: w.suspended
          ? t(`已恢复「${w.word}」的复习`, `Resumed "${w.word}"`)
          : t(`已暂停「${w.word}」的复习`, `Suspended "${w.word}"`),
      });
      onChanged();
    } catch (err) {
      setMessage({ text: trError(err), error: true });
    }
  }

  async function onSave(id: number, fields: WordFields, books: number[] | null) {
    // 出错时抛给编辑框显示
    let updated = await updateWord(id, fields);
    if (books) updated = await setWordBooks(id, books);
    replace(updated);
    setEditingId(null);
    setMessage({
      text: t(`已保存「${updated.word}」`, `Saved "${updated.word}"`),
    });
  }

  async function onResetProgress(id: number) {
    const updated = await resetProgress(id); // 出错时抛给编辑框显示
    replace(updated);
    setEditingId(null);
    setMessage({
      text: t(
        `已重置「${updated.word}」的复习进度，将作为新词重新学习`,
        `Reset progress for "${updated.word}"; it will be learned again as a new word`,
      ),
    });
    onChanged();
  }

  async function onReset(id: number) {
    const updated = await resetWordContent(id); // 出错时抛给编辑框显示
    replace(updated);
    setEditingId(null);
    setMessage({
      text: t(`「${updated.word}」已恢复为词库默认内容`, `"${updated.word}" restored to the dictionary entry`),
    });
  }

  function chooseFilter(f: Filter) {
    setFilter(f);
    localStorage.setItem(FILTER_KEY, f);
  }

  function chooseBook(book: BookScope) {
    setBookFilter(book);
    writeScope(BOOK_KEY, book);
  }

  function chooseSort(s: Sort) {
    setSort(s);
    localStorage.setItem(SORT_KEY, s);
  }

  // 选的单词本已经没有单词了，就当全部
  // 选的单词本已经删了就当全部
  const book = validScope(bookFilter, books);
  const inScope = words.filter((w) => book === null || (book === NO_BOOK ? w.books.length === 0 : inBook(w, book)));
  const counts = Object.fromEntries(FILTERS.map((f) => [f.key, inScope.filter(f.test).length])) as Record<Filter, number>;
  const activeFilter = FILTERS.find((f) => f.key === filter) ?? FILTERS[0];
  const shown = inScope.filter((w) => activeFilter.test(w) && matchesQuery(w, query)).sort(SORTS[sort].compare);
  const narrowed = query.trim() !== "" || filter !== "all" || book !== null;
  const bookName = book === null ? null : book === NO_BOOK ? "" : (books.find((b) => b.id === book)?.name ?? "");
  const emptyText = emptyMessage(bookName, filter === "all" ? null : activeFilter.label(), query.trim());

  return (
    <>
      <form className="add-form" onSubmit={onAdd}>
        <input
          ref={wordInput}
          className="word-input"
          value={word}
          onChange={(e) => setWord(e.target.value)}
          placeholder={t("输入英文单词", "Enter an English word")}
          autoFocus
          spellCheck={false}
        />
        <input
          className="note-input"
          value={note}
          onChange={(e) => setNote(e.target.value)}
          placeholder={t("备注（可选）", "Note (optional)")}
        />
        <button type="submit" disabled={!word.trim() || adding}>
          <Plus size={17} />
          {adding ? t("添加中…", "Adding…") : t("添加", "Add")}
        </button>
      </form>

      {message?.suggest ? (
        <p className="msg error">
          {t(`词库中未找到「${message.suggest.word}」`, `"${message.suggest.word}" is not in the dictionary`)}
          {message.suggest.options.length > 0 && (
            <>
              {t("，你可能想输入：", ". Did you mean: ")}
              {message.suggest.options.map((o) => (
                <button
                  key={o}
                  type="button"
                  className="suggest"
                  title={t("填入输入框", "Fill into input")}
                  onClick={() => {
                    setWord(o);
                    setMessage(null);
                    wordInput.current?.focus();
                  }}
                >
                  {o}
                </button>
              ))}
            </>
          )}
        </p>
      ) : (
        message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>
      )}

      <div className="list-bar">
        <span className="count">
          {narrowed
            ? t(`显示 ${shown.length} / ${words.length} 个单词`, `${shown.length} of ${plural(words.length, "word")}`)
            : t(`共 ${words.length} 个单词`, plural(words.length, "word"))}
        </span>
        <span className="spacer" />
        <div className="search">
          <Search size={16} className="search-icon" aria-hidden="true" />
          <input
            ref={searchInput}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && setQuery("")}
            placeholder={t("搜索单词、释义、例句（Ctrl+F）", "Search words, definitions, examples (Ctrl+F)")}
            spellCheck={false}
          />
          {query && (
            <button className="clear" title={t("清空", "Clear")} onClick={() => setQuery("")}>
              <X size={15} />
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
                {f.label()}
                <span className="chip-count">{counts[f.key]}</span>
              </button>
            ))}
          </div>
          {books.length > 0 && (
            <select
              className={book === null ? undefined : "active"}
              value={book === null ? "all" : String(book)}
              onChange={(e) => chooseBook(e.target.value === "all" ? null : Number(e.target.value))}
              title={t("按单词本筛选", "Filter by word list")}
            >
              <option value="all">{t("全部单词本", "All word lists")}</option>
              {books.map((b) => (
                <option key={b.id} value={b.id}>
                  {t(`${b.name}（${b.words}）`, `${b.name} (${b.words})`)}
                </option>
              ))}
              <option value={NO_BOOK}>{t("未加入单词本", "Not in any list")}</option>
            </select>
          )}
          <select value={sort} onChange={(e) => chooseSort(e.target.value as Sort)} title={t("排序", "Sort")}>
            {(Object.keys(SORTS) as Sort[]).map((k) => (
              <option key={k} value={k}>
                {SORTS[k].label()}
              </option>
            ))}
          </select>
        </div>
      )}

      {words.length === 0 ? (
        <div className="empty-state">
          <EmptyArt />
          <p>
            {t(
              "暂无单词。在上方输入英文单词并按回车即可添加，也可前往「单词本」页面导入内置考试词表，或在「设置」中从文件导入。",
              "No words yet. Enter an English word above and press Enter to add it. You can also import an exam word list on the Lists page, or import a file in Settings.",
            )}
          </p>
        </div>
      ) : shown.length === 0 ? (
        <p className="empty">
          {emptyText}
        </p>
      ) : (
        <ul className={shown.length % 2 === 1 ? "word-list odd" : "word-list"}>
          {shown.map((w) =>
            editingId === w.id ? (
              <EditRow
                key={w.id}
                word={w}
                allBooks={books}
                onSave={(fields, newBooks) => onSave(w.id, fields, newBooks)}
                onReset={() => onReset(w.id)}
                onResetProgress={() => onResetProgress(w.id)}
                onCancel={() => setEditingId(null)}
              />
            ) : (
              <li
                key={w.id}
                className={`entry${w.suspended ? " suspended" : ""}${confirmId === w.id ? " confirming" : ""}`}
                onMouseLeave={() => confirmId === w.id && setConfirmId(null)}
              >
                <button className="play-btn" title={t("播放发音", "Play pronunciation")} onClick={() => playWord(w)}>
                  <Volume2 size={17} />
                </button>
                <div className="info">
                  <div className="line">
                    <span className="word">{w.word}</span>
                    {w.phonetic && <span className="phonetic">/{w.phonetic}/</span>}
                    {w.pos && <span className="pos">{w.pos}</span>}
                    <button
                      className={w.flagged ? "icon-btn star on" : "icon-btn star"}
                      title={w.flagged ? t("取消星标", "Unstar") : t("添加星标", "Star")}
                      onClick={() => toggleFlag(w)}
                    >
                      <Star size={15} fill={w.flagged ? "currentColor" : "none"} />
                    </button>
                  </div>
                  <Meaning w={w} lang={meaningLang} />
                  {w.example && (
                    <div className="example">
                      <span
                        className="example-en"
                        lang="en"
                        title={t("点击朗读例句", "Click to read aloud")}
                        onClick={() => speak(w.example)}
                      >
                        {w.example}
                      </span>
                      {w.exampleZh && meaningLang === "zh" && <span className="example-zh">{w.exampleZh}</span>}
                    </div>
                  )}
                  {w.note && (
                    <div className="note" title={t("备注", "Note")}>
                      <StickyNote size={13} />
                      <span>{w.note}</span>
                    </div>
                  )}
                  <div className="entry-foot">
                    <span className={`status ${statusOf(w)}`}>
                      <i />
                      {w.suspended ? t("已暂停", "Suspended") : formatDue(w)}
                    </span>
                    {w.customized && (
                      <span
                        className="tag edited"
                        title={t("已自定义词性或释义", "Custom part of speech or definition")}
                      >
                        {t("已编辑", "Edited")}
                      </span>
                    )}
                    {isLeech(w) && (
                      <span
                        className="tag leech"
                        title={t(
                          `已遗忘 ${lapses(w)} 次，建议添加备注或例句辅助记忆`,
                          `Forgotten ${lapses(w)} times; consider adding a note or example`,
                        )}
                      >
                        {t("易忘词", "Leech")}
                      </span>
                    )}
                    {w.books.map((x) => (
                      <button
                        key={x.id}
                        className="book-chip"
                        style={{ "--book": bookColor(x.id) } as React.CSSProperties}
                        title={t(`筛选「${x.name}」`, `Filter by "${x.name}"`)}
                        onClick={() => chooseBook(x.id)}
                      >
                        {x.name}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="actions">
                  <button className="icon-btn" title={t("编辑", "Edit")} onClick={() => setEditingId(w.id)}>
                    <Pencil size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title={
                      w.suspended
                        ? t("恢复复习", "Resume reviewing")
                        : t("暂停复习：不再安排复习，保留当前进度", "Suspend: exclude from reviews while keeping progress")
                    }
                    onClick={() => toggleSuspend(w)}
                  >
                    {w.suspended ? <CirclePlay size={16} /> : <CirclePause size={16} />}
                  </button>
                  {confirmId === w.id ? (
                    <button className="danger confirm small" onClick={() => onDelete(w.id)}>
                      {t("确认删除", "Confirm delete")}
                    </button>
                  ) : (
                    <button className="icon-btn danger-icon" title={t("删除", "Delete")} onClick={() => onDelete(w.id)}>
                      <Trash2 size={16} />
                    </button>
                  )}
                </div>
              </li>
            ),
          )}
        </ul>
      )}
    </>
  );
}

/** 释义文本框的行数：按内容的行数撑开（长行按大约 60 个字符折一行），2–8 行 */
const rows = (text: string) =>
  Math.min(
    8,
    Math.max(
      2,
      text.split("\n").reduce((n, l) => n + Math.max(1, Math.ceil(l.length / 60)), 0),
    ),
  );

/** 行内编辑：Ctrl+回车 保存，Esc 取消 */
function EditRow({
  word: w,
  allBooks,
  onSave,
  onReset,
  onResetProgress,
  onCancel,
}: {
  word: Word;
  allBooks: Book[];
  /** `books`（单词本 id）为 null 表示单词本没改 */
  onSave: (fields: WordFields, books: number[] | null) => Promise<void>;
  onReset: () => Promise<void>;
  onResetProgress: () => Promise<void>;
  onCancel: () => void;
}) {
  const [f, setF] = useState<WordFields>({
    word: w.word,
    pos: w.pos,
    note: w.note,
    meaning: w.meaning,
    meaningEn: w.meaningEn,
    example: w.example,
    exampleZh: w.exampleZh,
  });
  const [books, setBooks] = useState<number[]>(w.books.map((b) => b.id));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 重置进度要点两次（第一次变成「确认重置」）
  const [confirmProgress, setConfirmProgress] = useState(false);
  const set = (key: keyof WordFields) => (e: { target: { value: string } }) =>
    setF((old) => ({ ...old, [key]: e.target.value }));

  async function save(e?: FormEvent) {
    e?.preventDefault();
    if (!f.word.trim() || saving) return;
    setSaving(true);
    setError(null);
    const before = w.books.map((b) => b.id);
    const changed = books.length !== before.length || books.some((id) => !before.includes(id));
    try {
      await onSave(f, changed ? books : null);
    } catch (err) {
      setError(trError(err));
      setSaving(false);
    }
  }

  /** 恢复词库释义 / 重置进度：成功后编辑框会被关掉，出错时显示在编辑框里 */
  async function run(action: () => Promise<void>) {
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(trError(err));
      setSaving(false);
    }
  }

  function resetProgressClick() {
    if (!confirmProgress) {
      setConfirmProgress(true);
      return;
    }
    run(onResetProgress);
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
            placeholder={t("输入英文单词", "Enter an English word")}
            autoFocus
            spellCheck={false}
          />
          <button type="submit" disabled={!f.word.trim() || saving}>
            <Check size={16} />
            {saving ? t("保存中…", "Saving…") : t("保存", "Save")}
          </button>
          <button type="button" className="ghost" onClick={onCancel}>
            {t("取消", "Cancel")}
          </button>
          {w.customized && (
            <button
              type="button"
              className="ghost"
              disabled={saving}
              title={t(
                "放弃自定义的词性与释义，恢复为词库默认内容（保留例句与备注）",
                "Discard custom part of speech and definitions (examples and note are kept)",
              )}
              onClick={() => run(onReset)}
            >
              <RotateCcw size={15} />
              {t("恢复默认释义", "Restore dictionary entry")}
            </button>
          )}
          {w.cards.length > 0 && (
            <button
              type="button"
              className={confirmProgress ? "danger confirm" : "ghost"}
              disabled={saving}
              title={t(
                "清除该单词的复习进度，重置为未学习状态（保留单词内容、历史记录与统计数据）",
                "Clear this word's review progress so it starts fresh as a new word (content, history, and stats are kept)",
              )}
              onClick={resetProgressClick}
              onMouseLeave={() => setConfirmProgress(false)}
            >
              {confirmProgress ? t("确认重置", "Confirm reset") : t("重置进度", "Reset progress")}
            </button>
          )}
        </div>
        <div className="field">
          <span>{t("词性", "POS")}</span>
          <PosPicker value={f.pos} onChange={(pos) => setF((old) => ({ ...old, pos }))} />
        </div>
        <label>
          {t("中文释义", "Chinese definition")}
          <textarea value={f.meaning} onChange={set("meaning")} rows={rows(f.meaning)} />
        </label>
        <label>
          {t("英文释义", "English definition")}
          <textarea value={f.meaningEn} onChange={set("meaningEn")} rows={rows(f.meaningEn)} spellCheck={false} />
        </label>
        <label>
          {t("英文例句", "Example")}
          <input
            value={f.example}
            onChange={set("example")}
            placeholder={t("输入英文例句（可选）", "Enter an example sentence (optional)")}
            spellCheck={false}
          />
        </label>
        <label>
          {t("例句翻译", "Translation")}
          <input value={f.exampleZh} onChange={set("exampleZh")} />
        </label>
        <label>
          {t("备注", "Note")}
          <input value={f.note} onChange={set("note")} />
        </label>
        <div className="field">
          <span>{t("单词本", "Word lists")}</span>
          <BookPicker value={books} books={allBooks} onChange={setBooks} />
        </div>
        <p className="edit-hint">
          {t(
            "Ctrl+Enter 保存 · Esc 取消 · 修改单词拼写后，未自定义的词性与释义将自动更新",
            "Ctrl+Enter to save · Esc to cancel · Changing the spelling updates unedited fields to the new dictionary entry",
          )}
        </p>
        {error && <p className="msg error">{error}</p>}
      </form>
    </li>
  );
}

/** 列表里的释义：按选择显示中文或英文，没有英文释义时退回中文并标注 */
function Meaning({ w, lang }: { w: Word; lang: "zh" | "en" }) {
  const m = shownMeaning(w, lang);
  if (!m.text) return null;
  return (
    <div className={`meaning ${m.lang}`} lang={m.lang === "en" ? "en" : undefined}>
      {m.text}
      {m.fallback && <span className="meaning-fallback"> {t("（暂无英文释义）", "(No English definition)")}</span>}
    </div>
  );
}

/** 词性：点一下选上 / 取消，可以多选。新选的接在后面，词库里不在候选里的（如 vt.、aux.）也显示出来，可以取消 */
function PosPicker({ value, onChange }: { value: string; onChange: (pos: string) => void }) {
  const selected = value.split(/\s+/).filter(Boolean);
  const options = [...POS_OPTIONS, ...selected.filter((p) => !POS_OPTIONS.includes(p))];
  const toggle = (p: string) =>
    onChange((selected.includes(p) ? selected.filter((x) => x !== p) : [...selected, p]).join(" "));
  return (
    <div className="pos-picker">
      {options.map((p) => (
        <button
          key={p}
          type="button"
          className={selected.includes(p) ? "chip active" : "chip"}
          onClick={() => toggle(p)}
        >
          {p}
        </button>
      ))}
    </div>
  );
}

/** 单词本：已在的显示成带 × 的小块；输入框搜索已有的单词本，点一下或回车加进去。
 * 单词本多了也不会把编辑框撑满。只能选已有的单词本，新建到「单词本」页 */
function BookPicker({ value, books, onChange }: { value: number[]; books: Book[]; onChange: (ids: number[]) => void }) {
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  if (books.length === 0)
    return (
      <span className="muted small">
        {t("暂无单词本，可在「单词本」页面创建", "No word lists yet — create one on the Lists page")}
      </span>
    );
  const chosen = value.map((id) => books.find((b) => b.id === id)).filter((b): b is Book => !!b);
  const q = query.trim().toLowerCase();
  const matches = books.filter((b) => !value.includes(b.id) && b.name.toLowerCase().includes(q)).slice(0, 8);
  const pick = (b: Book) => {
    onChange([...value, b.id]);
    setQuery("");
    setActive(0);
  };
  return (
    <div className="book-picker">
      {chosen.map((b) => (
        <span key={b.id} className="book-chip" style={{ "--book": bookColor(b.id) } as React.CSSProperties}>
          {b.name}
          <button type="button" title={t("从此单词本移除", "Remove from this list")} onClick={() => onChange(value.filter((x) => x !== b.id))}>
            <X size={13} />
          </button>
        </span>
      ))}
      {chosen.length < books.length && (
        <div className="book-search">
          <input
            value={query}
            placeholder={t("搜索单词本，按回车添加", "Search lists, press Enter to add")}
            onChange={(e) => {
              setQuery(e.target.value);
              setActive(0);
              setOpen(true);
            }}
            onFocus={() => setOpen(true)}
            // 延迟关，让点选项的 mousedown 先生效
            onBlur={() => setTimeout(() => setOpen(false), 150)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActive((a) => Math.min(a + 1, matches.length - 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActive((a) => Math.max(a - 1, 0));
              } else if (e.key === "Enter" && !e.ctrlKey && !e.metaKey) {
                // Ctrl+回车留给编辑框保存；单按回车只选单词本
                // 不要触发编辑框的保存
                e.preventDefault();
                e.stopPropagation();
                if (matches[active]) pick(matches[active]);
              } else if (e.key === "Escape" && open) {
                e.stopPropagation();
                setOpen(false);
              } else if (e.key === "Backspace" && !query && value.length) {
                onChange(value.slice(0, -1));
              }
            }}
          />
          {open && (
            <ul className="book-options">
              {matches.length === 0 ? (
                <li className="muted">{t("未找到匹配的单词本", "No matching lists")}</li>
              ) : (
                matches.map((b, i) => (
                  <li
                    key={b.id}
                    className={i === active ? "active" : undefined}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      pick(b);
                    }}
                    onMouseEnter={() => setActive(i)}
                  >
                    {b.name}
                    <span className="muted">{t(`${b.words} 词`, plural(b.words, "word"))}</span>
                  </li>
                ))
              )}
            </ul>
          )}
        </div>
      )}
    </div>
  );
}

/** 加词报「词库中未找到」时，从错误里取出单词和拼写相近的候选（错误文案见 Rust 的 WordError::NotInDict） */
function parseSuggest(err: unknown): { word: string; options: string[] } | undefined {
  const m = String(err).match(/^词库中未找到「(.+?)」(?:，你可能想输入：(.+))?$/);
  return m ? { word: m[1], options: m[2] ? m[2].split("、") : [] } : undefined;
}

/** 列表里状态小圆点的颜色：已暂停 / 今日待复习 / 未学习 / 学习中 / 巩固中 / 已掌握 */
function statusOf(w: Word): string {
  if (w.suspended) return "suspended";
  if (isDueToday(w)) return "due";
  return wordStatus(w);
}

/** 筛选后没有单词时的提示，例如「「水果」中暂无「已掌握」单词。」 */
function emptyMessage(book: string | null, status: string | null, query: string): string {
  const en =
    "No " +
    (status === null ? "words" : `"${status}" words`) +
    (book === null ? "" : book === "" ? " not in any list" : ` in "${book}"`);
  if (book === "") {
    const scope = status === null ? "未加入单词本" : `未加入单词本且「${status}」`;
    if (query) return t(`未找到${scope}、包含「${query}」的单词。`, `${en} matching "${query}".`);
    return t(`暂无${scope}的单词。`, `${en}.`);
  }
  const where = book === null ? "" : `「${book}」中`;
  const what = status === null ? "单词" : `「${status}」单词`;
  if (query) return t(`${where}未找到包含「${query}」的${what}。`, `${en} matching "${query}".`);
  return t(`${where}暂无${what}。`, `${en}.`);
}
