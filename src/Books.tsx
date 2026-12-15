import { FormEvent, useEffect, useState } from "react";
import {
  BOOK_MAX_CHARS,
  Book,
  addWordToBook,
  createBook,
  Preset,
  deleteBook,
  getReviewScope,
  importPreset,
  listBooks,
  listPresets,
  renameBook,
  setReviewScope,
} from "./api";
import { plural, t, trError } from "./i18n";

type Msg = { book: number | string | null; text: string; error?: boolean };

/** 预设单词本，按显示顺序：标签、单词本名字、说明（和名字一样的不写） */
const presetInfo = () => [
  { id: "zk", name: t("中考", "Zhongkao"), desc: t("初中毕业考试", "Middle school exit exam (China)") },
  { id: "gk", name: t("高考", "Gaokao"), desc: t("", "College entrance exam (China)") },
  { id: "cet4", name: t("四级", "CET-4"), desc: t("大学英语四级", "College English Test Band 4") },
  { id: "cet6", name: t("六级", "CET-6"), desc: t("大学英语六级", "College English Test Band 6") },
  { id: "ky", name: t("考研", "Kaoyan"), desc: t("考研英语", "Postgraduate entrance exam (China)") },
  { id: "ielts", name: t("雅思", "IELTS"), desc: "" },
  { id: "toefl", name: t("托福", "TOEFL"), desc: "" },
  { id: "gre", name: "GRE", desc: "" },
  {
    id: "uscis",
    name: t("美国入籍考试", "US Citizenship"),
    desc: t(
      "美国移民局公布的入籍考试英语阅读、书写词汇",
      "USCIS reading and writing vocabulary for the naturalization test",
    ),
  },
];

/** 单词本页：新建、改名、删除单词本，往单词本里加词，从单词本开始复习 */
export default function BooksPage({
  onReview,
  onOpen,
  onChanged,
}: {
  onReview: (book: number) => void;
  /** 查看单词本里的单词 */
  onOpen: (book: number) => void;
  onChanged: () => void;
}) {
  const [books, setBooks] = useState<Book[] | null>(null);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  // 消息显示在对应的单词本下面；book 为 null 的显示在新建框下面
  const [msg, setMsg] = useState<Msg | null>(null);

  const reload = () =>
    Promise.all([listBooks().then(setBooks), listPresets().then(setPresets)]).catch((e) =>
      setMsg({ book: null, text: trError(e), error: true }),
    );

  useEffect(() => {
    reload();
  }, []);

  async function onCreate(e: FormEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    try {
      const b = await createBook(name);
      setName("");
      setMsg({ book: b.id, text: t(`已新建「${b.name}」，可以往里面加词了`, `Created "${b.name}"; add some words to it`) });
      await reload();
    } catch (err) {
      setMsg({ book: null, text: trError(err), error: true });
    } finally {
      setBusy(false);
    }
  }

  /** 单词本里的操作：做完重新取列表；出错显示在这个单词本（或预设）下面 */
  async function run(book: number | string, action: () => Promise<string>) {
    setBusy(true);
    try {
      const text = await action();
      setMsg({ book, text });
      await reload();
      onChanged();
      return true;
    } catch (err) {
      setMsg({ book, text: trError(err), error: true });
      return false;
    } finally {
      setBusy(false);
    }
  }

  if (books === null) return <p className="empty">{msg?.text ?? t("加载中…", "Loading…")}</p>;

  return (
    <>
      <form className="add-form" onSubmit={onCreate}>
        <input
          className="book-name-input"
          value={name}
          maxLength={BOOK_MAX_CHARS * 2}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("新单词本的名字，比如「四级」「第三课」", 'New word list, e.g. "CET-4" or "Lesson 3"')}
        />
        <button type="submit" disabled={!name.trim() || busy}>
          {t("新建单词本", "New word list")}
        </button>
      </form>
      {msg && msg.book === null && <p className={msg.error ? "msg error" : "msg"}>{msg.text}</p>}

      {books.length === 0 ? (
        <p className="empty">
          {t(
            "还没有单词本。新建一个，再往里面加词，就可以只复习这一组单词。",
            "No word lists yet. Create one and add words to it, then you can review just that group.",
          )}
        </p>
      ) : (
        <ul className="book-list">
          {books.map((b) => (
            <BookCard
              key={b.id}
              book={b}
              busy={busy}
              msg={msg && msg.book === b.id ? msg : null}
              onReview={() => onReview(b.id)}
              onOpen={() => onOpen(b.id)}
              onRename={(newName) =>
                run(b.id, async () => {
                  const r = await renameBook(b.id, newName);
                  return t(`已改名为「${r.name}」`, `Renamed to "${r.name}"`);
                })
              }
              onDelete={() =>
                run(b.id, async () => {
                  await deleteBook(b.id);
                  // 复习范围选的是这个单词本：退回全部，不然复习页和顶栏的数字都是 0
                  if (getReviewScope() === b.id) setReviewScope(null);
                  setMsg(null);
                  return "";
                })
              }
              onAdd={(word) =>
                run(b.id, async () => {
                  const [w, created] = await addWordToBook(b.id, word);
                  return created
                    ? t(`已添加新单词「${w.word}」`, `Added the new word "${w.word}"`)
                    : t(`已把「${w.word}」加进来`, `Added "${w.word}" to this list`);
                })
              }
            />
          ))}
        </ul>
      )}

      <h3 className="preset-title">{t("预设单词本", "Preset word lists")}</h3>
      <p className="muted small">
        {t(
          "一键导入考试词汇：建一个同名的单词本，还没有的词按常用程度从高到低依次加入（新卡每天按上限放出，常用词先学），已有的词只加进单词本。",
          "Import exam vocabulary in one click: a word list with the same name is created; words you don't have yet are added from most to least common (new cards are released daily up to your limit, so common words come first), and words you already have are just added to the list.",
        )}
      </p>
      <ul className="book-list">
        {presetInfo().map((info) => {
          const p = presets.find((x) => x.preset === info.id);
          if (!p) return null;
          return (
            <PresetCard
              key={info.id}
              name={info.name}
              desc={info.desc}
              preset={p}
              busy={busy}
              msg={msg && msg.book === info.id ? msg : null}
              onImport={() =>
                run(info.id, async () => {
                  const r = await importPreset(info.id, info.name);
                  return t(
                    `已导入「${info.name}」：新加 ${r.added} 个词，${r.skipped} 个已有的词加进了单词本`,
                    `Imported "${info.name}": ${plural(r.added, "new word")}, ${plural(r.skipped, "existing word")} added to the list`,
                  );
                })
              }
            />
          );
        })}
      </ul>
    </>
  );
}

function PresetCard({
  name,
  desc,
  preset: p,
  busy,
  msg,
  onImport,
}: {
  name: string;
  desc: string;
  preset: Preset;
  busy: boolean;
  msg: Msg | null;
  onImport: () => Promise<boolean>;
}) {
  // 导入要点两次（第一次显示要加多少个词）
  const [confirm, setConfirm] = useState(false);
  const fresh = p.total - p.owned;
  return (
    <li className="book-card">
      <div className="book-head">
        <span className="preset-name">{name}</span>
        <span className="book-meta">
          {t(`${p.total} 个词`, plural(p.total, "word"))}
          {p.owned > 0 && t(` · 已有 ${p.owned} 个`, ` · ${p.owned} already added`)}
        </span>
        <div className="actions">
          <button
            className={confirm ? undefined : "ghost"}
            disabled={busy}
            onClick={() => {
              if (!confirm) return setConfirm(true);
              setConfirm(false);
              void onImport();
            }}
            onMouseLeave={() => setConfirm(false)}
          >
            {confirm ? t(`确认加入 ${fresh} 个新词`, `Add ${plural(fresh, "new word")}`) : t("导入", "Import")}
          </button>
        </div>
      </div>
      {desc && <p className="muted small preset-desc">{desc}</p>}
      {msg && msg.text && <p className={msg.error ? "msg error" : "msg"}>{msg.text}</p>}
    </li>
  );
}

function BookCard({
  book: b,
  busy,
  msg,
  onReview,
  onOpen,
  onRename,
  onDelete,
  onAdd,
}: {
  book: Book;
  busy: boolean;
  msg: Msg | null;
  onReview: () => void;
  onOpen: () => void;
  onRename: (name: string) => Promise<boolean>;
  onDelete: () => Promise<boolean>;
  onAdd: (word: string) => Promise<boolean>;
}) {
  const [renaming, setRenaming] = useState<string | null>(null);
  const [word, setWord] = useState("");
  // 删除要点两次（第一次变成「确认删除」）
  const [confirm, setConfirm] = useState(false);

  async function rename(e: FormEvent) {
    e.preventDefault();
    if (renaming === null || !renaming.trim()) return;
    if (await onRename(renaming)) setRenaming(null);
  }

  async function add(e: FormEvent) {
    e.preventDefault();
    if (!word.trim()) return;
    if (await onAdd(word)) setWord("");
  }

  return (
    <li className="book-card">
      <div className="book-head">
        {renaming === null ? (
          <>
            <button
              className="book-name"
              title={t("查看这个单词本里的单词", "Show the words in this list")}
              onClick={onOpen}
            >
              {b.name}
            </button>
            <span className="book-meta">
              {t(`${b.words} 个单词`, plural(b.words, "word"))}
              {b.due > 0 && t(` · 今天要复习 ${b.due} 张`, ` · ${plural(b.due, "card")} due today`)}
            </span>
          </>
        ) : (
          <form className="book-rename" onSubmit={rename}>
            <input
              value={renaming}
              maxLength={BOOK_MAX_CHARS * 2}
              autoFocus
              onChange={(e) => setRenaming(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setRenaming(null)}
            />
            <button type="submit" disabled={busy || !renaming.trim()}>
              {t("保存", "Save")}
            </button>
            <button type="button" className="ghost" onClick={() => setRenaming(null)}>
              {t("取消", "Cancel")}
            </button>
          </form>
        )}
        {renaming === null && (
          <div className="actions">
            <button
              disabled={b.due === 0}
              title={b.due === 0 ? t("今天没有要复习的", "Nothing due today") : undefined}
              onClick={onReview}
            >
              {t("复习", "Review")}
            </button>
            <button className="ghost" onClick={() => setRenaming(b.name)}>
              {t("改名", "Rename")}
            </button>
            <button
              className={confirm ? "danger confirm" : "danger"}
              disabled={busy}
              title={t("只删单词本，里面的单词和复习进度都留着", "Deletes only the list; its words and progress are kept")}
              onClick={() => (confirm ? onDelete() : setConfirm(true))}
              onMouseLeave={() => setConfirm(false)}
            >
              {confirm ? t("确认删除", "Confirm") : t("删除", "Delete")}
            </button>
          </div>
        )}
      </div>
      <form className="book-add" onSubmit={add}>
        <input
          value={word}
          onChange={(e) => setWord(e.target.value)}
          placeholder={t("往这个单词本里加词", "Add a word to this list")}
          spellCheck={false}
        />
        <button type="submit" className="ghost" disabled={busy || !word.trim()}>
          {t("加入", "Add")}
        </button>
      </form>
      {msg && msg.text && <p className={msg.error ? "msg error" : "msg"}>{msg.text}</p>}
    </li>
  );
}
