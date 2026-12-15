import { FormEvent, KeyboardEvent, useEffect, useRef, useState } from "react";
import {
  ReviewScope,
  TAG_MAX_CHARS,
  Word,
  WordFields,
  addWord,
  allTags,
  deleteWord,
  formatDue,
  hasTag,
  isDueToday,
  isLeech,
  lapses,
  listWords,
  matchesQuery,
  nextDue,
  playWord,
  resetProgress,
  resetWordContent,
  setWordFlags,
  setWordTags,
  shownMeaning,
  speak,
  updateWord,
  wordStatus,
} from "./api";
import { plural, t, trError } from "./i18n";
import { useMeaningLang } from "./MeaningSwitch";

/** 编辑时可点选的词性 */
const POS_OPTIONS = ["n.", "v.", "adj.", "adv.", "prep.", "conj.", "pron.", "num.", "int.", "phr."];

type Filter = "all" | "due" | "new" | "learning" | "young" | "mastered" | "flagged" | "leech" | "suspended";
type Sort = "added-desc" | "added-asc" | "due" | "alpha";

const FILTER_KEY = "words.filter";
/** 按标签筛选：null 全部；"" 无标签；否则是某个标签（存 JSON） */
const TAG_KEY = "words.tag";
const SORT_KEY = "words.sort";

// 状态几类不含已暂停的（和统计页一致），已暂停单独一类
const FILTERS: {
  key: Filter;
  label: () => string;
  test: (w: Word) => boolean;
}[] = [
  { key: "all", label: () => t("全部", "All"), test: () => true },
  { key: "due", label: () => t("今天要复习", "Due today"), test: isDueToday },
  {
    key: "new",
    label: () => t("没学过", "New"),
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
  { key: "leech", label: () => t("顽固词", "Leeches"), test: isLeech },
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
  const [tagFilter, setTagFilter] = useState<ReviewScope>(() => {
    try {
      const v = JSON.parse(localStorage.getItem(TAG_KEY) ?? "null");
      return typeof v === "string" ? v : null;
    } catch {
      return null;
    }
  });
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
      setMessage({ text: trError(err), error: true });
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
          ? t(`已恢复「${w.word}」，会重新出现在复习里`, `Resumed "${w.word}"; it will show up in reviews again`)
          : t(`已暂停「${w.word}」，复习时不会再出现`, `Suspended "${w.word}"; it won't show up in reviews`),
      });
      onChanged();
    } catch (err) {
      setMessage({ text: trError(err), error: true });
    }
  }

  async function onSave(id: number, fields: WordFields, tags: string[] | null) {
    // 出错时抛给编辑框显示
    let updated = await updateWord(id, fields);
    if (tags) updated = await setWordTags(id, tags);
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
        `「${updated.word}」的复习进度已重置，会作为新词重新学`,
        `Progress of "${updated.word}" reset; it will be learned again as a new word`,
      ),
    });
    onChanged();
  }

  async function onReset(id: number) {
    const updated = await resetWordContent(id); // 出错时抛给编辑框显示
    replace(updated);
    setEditingId(null);
    setMessage({
      text: t(`「${updated.word}」已恢复成词库内容`, `"${updated.word}" restored to the dictionary entry`),
    });
  }

  function chooseFilter(f: Filter) {
    setFilter(f);
    localStorage.setItem(FILTER_KEY, f);
  }

  function chooseTag(tag: ReviewScope) {
    setTagFilter(tag);
    localStorage.setItem(TAG_KEY, JSON.stringify(tag));
  }

  function chooseSort(s: Sort) {
    setSort(s);
    localStorage.setItem(SORT_KEY, s);
  }

  const tags = allTags(words);
  // 选的标签已经没有单词用了，就当全部
  const tag = tagFilter && !tags.some((x) => x.name.toLowerCase() === tagFilter.toLowerCase()) ? null : tagFilter;
  const tagged = words.filter((w) => tag === null || (tag === "" ? w.tags.length === 0 : hasTag(w, tag)));
  const counts = Object.fromEntries(FILTERS.map((f) => [f.key, tagged.filter(f.test).length])) as Record<Filter, number>;
  const activeFilter = FILTERS.find((f) => f.key === filter) ?? FILTERS[0];
  const shown = tagged.filter((w) => activeFilter.test(w) && matchesQuery(w, query)).sort(SORTS[sort].compare);
  const narrowed = query.trim() !== "" || filter !== "all" || tag !== null;
  const emptyText = emptyMessage(tag, filter === "all" ? null : activeFilter.label(), query.trim());

  return (
    <>
      <form className="add-form" onSubmit={onAdd}>
        <input
          ref={wordInput}
          className="word-input"
          value={word}
          onChange={(e) => setWord(e.target.value)}
          placeholder={t("英文单词", "English word")}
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
          {adding ? t("添加中…", "Adding…") : t("添加", "Add")}
        </button>
      </form>

      {message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>}

      <div className="list-bar">
        <span className="count">
          {narrowed
            ? t(`找到 ${shown.length} / ${words.length} 个单词`, `${shown.length} of ${plural(words.length, "word")}`)
            : t(`共 ${words.length} 个单词`, plural(words.length, "word"))}
        </span>
        <span className="spacer" />
        <div className="search">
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
                {f.label()}
                <span className="chip-count">{counts[f.key]}</span>
              </button>
            ))}
          </div>
          {tags.length > 0 && (
            <select
              className={tag === null ? undefined : "active"}
              value={tag === null ? "\u0000all" : tag}
              onChange={(e) => chooseTag(e.target.value === "\u0000all" ? null : e.target.value)}
              title={t("按标签筛选", "Filter by tag")}
            >
              <option value={"\u0000all"}>{t("全部标签", "All tags")}</option>
              {tags.map((x) => (
                <option key={x.name} value={x.name}>
                  {x.name}（{x.count}）
                </option>
              ))}
              <option value="">{t("无标签", "Untagged")}</option>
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
        <p className="empty">
          {t(
            "还没有单词，在上面添加一个，或者在「设置」页批量导入。",
            "No words yet. Add one above, or bulk-import on the Settings page.",
          )}
        </p>
      ) : shown.length === 0 ? (
        <p className="empty">
          {emptyText}
        </p>
      ) : (
        <ul className="word-list">
          {shown.map((w) =>
            editingId === w.id ? (
              <EditRow
                key={w.id}
                word={w}
                allTags={tags.map((x) => x.name)}
                onSave={(fields, newTags) => onSave(w.id, fields, newTags)}
                onReset={() => onReset(w.id)}
                onResetProgress={() => onResetProgress(w.id)}
                onCancel={() => setEditingId(null)}
              />
            ) : (
              <li
                key={w.id}
                className={w.suspended ? "suspended" : undefined}
                onMouseLeave={() => confirmId === w.id && setConfirmId(null)}
              >
                <button className="play" title={t("播放读音", "Play pronunciation")} onClick={() => playWord(w)}>
                  🔊
                </button>
                <div className="info">
                  <div className="line">
                    <span className="word">{w.word}</span>
                    <button
                      className={w.flagged ? "star on" : "star"}
                      title={w.flagged ? t("取消星标", "Unstar") : t("加星标", "Star")}
                      onClick={() => toggleFlag(w)}
                    >
                      {w.flagged ? "★" : "☆"}
                    </button>
                    {w.phonetic && <span className="phonetic">/{w.phonetic}/</span>}
                    {w.pos && <span className="pos">{w.pos}</span>}
                    {w.customized && (
                      <span
                        className="tag edited"
                        title={t("词性或释义是自己改过的", "Part of speech or a definition edited by you")}
                      >
                        {t("已改", "Edited")}
                      </span>
                    )}
                    {isLeech(w) && (
                      <span
                        className="tag leech"
                        title={t(
                          `已经忘了 ${lapses(w)} 次，试试加个备注或换个例句`,
                          `Forgotten ${lapses(w)} times; try adding a note or a new example`,
                        )}
                      >
                        {t("顽固词", "Leech")}
                      </span>
                    )}
                    <span className="due">{w.suspended ? t("已暂停", "Suspended") : formatDue(w)}</span>
                  </div>
                  <Meaning w={w} lang={meaningLang} />
                  {w.example && (
                    <div className="example">
                      <span
                        className="example-en"
                        title={t("点击朗读例句", "Click to read aloud")}
                        onClick={() => speak(w.example)}
                      >
                        {w.example}
                      </span>
                      {w.exampleZh && meaningLang === "zh" && <span className="example-zh">{w.exampleZh}</span>}
                    </div>
                  )}
                  {w.note && (
                    <div className="note">
                      {t("备注：", "Note: ")}
                      {w.note}
                    </div>
                  )}
                  {w.tags.length > 0 && (
                    <div className="word-tags">
                      {w.tags.map((x) => (
                        <button
                          key={x}
                          className="tag-chip"
                          title={t(`只看「${x}」`, `Show only "${x}"`)}
                          onClick={() => chooseTag(x)}
                        >
                          {x}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
                <div className="actions">
                  <button className="ghost" onClick={() => setEditingId(w.id)}>
                    {t("编辑", "Edit")}
                  </button>
                  <button
                    className="ghost"
                    title={
                      w.suspended
                        ? t("恢复复习", "Resume reviewing")
                        : t("暂停复习：不再出现在复习里，进度保留", "Suspend: hide from reviews, keep progress")
                    }
                    onClick={() => toggleSuspend(w)}
                  >
                    {w.suspended ? t("恢复", "Resume") : t("暂停", "Suspend")}
                  </button>
                  <button className={confirmId === w.id ? "danger confirm" : "danger"} onClick={() => onDelete(w.id)}>
                    {confirmId === w.id ? t("确认删除", "Confirm") : t("删除", "Delete")}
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
  allTags,
  onSave,
  onReset,
  onResetProgress,
  onCancel,
}: {
  word: Word;
  allTags: string[];
  /** `tags` 为 null 表示标签没改 */
  onSave: (fields: WordFields, tags: string[] | null) => Promise<void>;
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
  const [tags, setTags] = useState<string[]>(w.tags);
  // 标签输入框里还没按回车的字，保存时也算上
  const [tagDraft, setTagDraft] = useState("");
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
    const finalTags = addTag(tags, tagDraft);
    const changed = finalTags.join("\n") !== w.tags.join("\n");
    try {
      await onSave(f, changed ? finalTags : null);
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
            placeholder={t("英文单词", "English word")}
            autoFocus
            spellCheck={false}
          />
          <button type="submit" disabled={!f.word.trim() || saving}>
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
                "丢掉自己改过的词性、中英文释义，换回词库里的（例句和备注不动）",
                "Discard your edited part of speech and definitions (examples and note are kept)",
              )}
              onClick={() => run(onReset)}
            >
              {t("恢复词库释义", "Restore dictionary entry")}
            </button>
          )}
          {w.cards.length > 0 && (
            <button
              type="button"
              className={confirmProgress ? "danger confirm" : "ghost"}
              disabled={saving}
              title={t(
                "清掉这个词的复习进度，变回新词重新学（单词内容、复习记录和统计不变）",
                "Clear this word's progress so it is learned again as a new word (content, history and stats are kept)",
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
            placeholder={t("自己写一句", "Write your own")}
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
          <span>{t("标签", "Tags")}</span>
          <TagEditor tags={tags} draft={tagDraft} options={allTags} onChange={setTags} onDraft={setTagDraft} />
        </div>
        <p className="edit-hint">
          {t(
            "Ctrl+回车 保存 · Esc 取消 · 改了单词拼写时，没改过的词性和释义会换成新单词的",
            "Ctrl+Enter to save · Esc to cancel · If you change the spelling, unedited fields switch to the new word's entry",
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
    <div className="meaning">
      {m.text}
      {m.fallback && <span className="meaning-fallback"> {t("（没有英文释义）", "(no English definition)")}</span>}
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

/** 把输入的标签加进列表：去掉首尾空格和分隔符，已有的（忽略大小写）不重复加 */
function addTag(tags: string[], input: string): string[] {
  const parts = input
    .split(/[,;，；、]/)
    .map((x) => x.trim().replace(/\s+/g, " ").slice(0, TAG_MAX_CHARS).trim())
    .filter(Boolean);
  const out = [...tags];
  for (const p of parts) if (!out.some((x) => x.toLowerCase() === p.toLowerCase())) out.push(p);
  return out;
}

/** 标签编辑：已有的标签带 ×，输入框回车或逗号添加，退格删最后一个；可以从已有标签里选 */
function TagEditor({
  tags,
  draft,
  options,
  onChange,
  onDraft,
}: {
  tags: string[];
  draft: string;
  options: string[];
  onChange: (tags: string[]) => void;
  onDraft: (draft: string) => void;
}) {
  const commit = () => {
    if (!draft.trim()) return;
    onChange(addTag(tags, draft));
    onDraft("");
  };
  const unused = options.filter((o) => !tags.some((x) => x.toLowerCase() === o.toLowerCase()));
  return (
    <div className="tag-editor">
      {tags.map((x) => (
        <span key={x} className="tag-chip">
          {x}
          <button
            type="button"
            title={t("去掉这个标签", "Remove tag")}
            onClick={() => onChange(tags.filter((y) => y !== x))}
          >
            ×
          </button>
        </span>
      ))}
      <input
        value={draft}
        list="tag-options"
        maxLength={TAG_MAX_CHARS * 2}
        placeholder={tags.length ? t("再加一个…", "Add another…") : t("输入标签，回车添加", "Type a tag, press Enter")}
        onChange={(e) => {
          const v = e.target.value;
          // 输入了逗号就当作添加
          if (/[,，;；、]$/.test(v)) {
            onChange(addTag(tags, v));
            onDraft("");
          } else onDraft(v);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.ctrlKey && draft.trim()) {
            e.preventDefault();
            commit();
          } else if (e.key === "Backspace" && !draft && tags.length) {
            onChange(tags.slice(0, -1));
          }
        }}
        onBlur={commit}
      />
      <datalist id="tag-options">
        {unused.map((o) => (
          <option key={o} value={o} />
        ))}
      </datalist>
    </div>
  );
}

/** 筛选后没有单词时的提示，例如「没有带「水果」标签、「已掌握」的单词。」 */
function emptyMessage(tag: string | null, status: string | null, query: string): string {
  const zhParts = [
    tag === null ? "" : tag === "" ? "无标签" : `带「${tag}」标签`,
    status === null ? "" : `「${status}」`,
  ].filter(Boolean);
  const range = zhParts.length ? `${zhParts.join("、")}的单词` : "";
  const en =
    "No words" +
    (status === null ? "" : ` in "${status}"`) +
    (tag === null ? "" : tag === "" ? " without tags" : ` tagged "${tag}"`);
  if (query)
    return t(
      range ? `${range}里没有找到包含「${query}」的。` : `没有找到包含「${query}」的单词。`,
      `${en} match "${query}".`,
    );
  return t(`没有${range || "单词"}。`, `${en}.`);
}
