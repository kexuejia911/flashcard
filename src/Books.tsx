import { CSSProperties, FormEvent, useEffect, useState } from "react";
import { Download, GalleryVerticalEnd, Pencil, Plus, Trash2 } from "lucide-react";
import { EmptyArt, bookColor } from "./Art";
import ConfirmDialog from "./Dialog";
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
      setMsg({ book: b.id, text: t(`已创建单词本「${b.name}」`, `Created "${b.name}"`) });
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
          placeholder={t("输入单词本名称，例如「四级」「第三课」", 'Word list name, e.g. "CET-4" or "Lesson 3"')}
        />
        <button type="submit" disabled={!name.trim() || busy}>
          <Plus size={17} />
          {t("新建单词本", "New word list")}
        </button>
      </form>
      {msg && msg.book === null && <p className={msg.error ? "msg error" : "msg"}>{msg.text}</p>}

      {books.length === 0 ? (
        <div className="empty-state compact">
          <EmptyArt />
          <p>
            {t(
              "暂无单词本。创建单词本并添加单词后，可单独针对该单词本进行复习；也可直接导入下方内置考试词表。",
              "No word lists yet. Create one and add words to review them as a focused group, or import an exam word list below.",
            )}
          </p>
        </div>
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
                  return t(`已重命名为「${r.name}」`, `Renamed to "${r.name}"`);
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
                    ? t(`已添加新单词「${w.word}」`, `Added new word "${w.word}"`)
                    : t(`已将「${w.word}」加入该单词本`, `Added "${w.word}" to this list`);
                })
              }
            />
          ))}
        </ul>
      )}

      <h2 className="section-title">{t("考试词汇", "Exam word lists")}</h2>
      <p className="section-desc">
        {t(
          "一键导入内置考试词表：将自动创建同名单词本，未添加的单词按词频从高到低依次导入（新卡每日按上限释放，高频词优先学习），已有单词仅归入该单词本。",
          "Import built-in exam vocabulary in one click: creates a word list with the same name, imports missing words from most to least frequent (new cards are released daily up to your limit so common words come first), and adds existing words to the list.",
        )}
      </p>
      <ul className="preset-list">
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
                  return r.skipped > 0
                    ? t(
                        `已导入「${info.name}」：新增 ${r.added} 个单词，另有 ${r.skipped} 个已有单词已加入该单词本`,
                        `Imported "${info.name}": ${plural(r.added, "new word")}, ${plural(r.skipped, "existing word")} added to the list`,
                      )
                    : t(`已导入「${info.name}」：新增 ${r.added} 个单词`, `Imported "${info.name}": ${plural(r.added, "new word")}`);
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
  // 导入前弹框确认（说明要加多少个词）
  const [confirm, setConfirm] = useState(false);
  const fresh = p.total - p.owned;
  const owned = p.total ? (p.owned / p.total) * 100 : 0;
  return (
    <li className="preset-card">
      <div className="preset-head">
        <span className="preset-name">{name}</span>
        <span className="preset-total">{t(`${p.total} 词`, plural(p.total, "word"))}</span>
      </div>
      {desc && <p className="preset-desc">{desc}</p>}
      <div className="preset-progress" title={t(`已添加 ${p.owned} 词`, `${p.owned} already added`)}>
        <div style={{ width: `${owned}%` }} />
      </div>
      <div className="preset-foot">
        <span className="muted">
          {p.owned > 0 ? t(`已添加 ${p.owned} 词`, `${p.owned} added`) : t("未导入", "Not imported")}
        </span>
        <button className="ghost small" disabled={busy || fresh === 0} onClick={() => setConfirm(true)}>
          {fresh > 0 && <Download size={15} />}
          {fresh === 0 ? t("已全部添加", "All added") : t("导入", "Import")}
        </button>
      </div>
      {msg && msg.text && <p className={msg.error ? "msg error" : "msg"}>{msg.text}</p>}
      {confirm && (
        <ConfirmDialog
          title={t(`导入「${name}」词表`, `Import "${name}"`)}
          confirmText={t(`导入 ${fresh} 个新词`, `Import ${plural(fresh, "new word")}`)}
          onCancel={() => setConfirm(false)}
          onConfirm={() => {
            setConfirm(false);
            void onImport();
          }}
        >
          <p>
            {t(
              `将新增 ${fresh} 个单词（按词频从高到低），并加入单词本「${name}」。`,
              `${plural(fresh, "new word")} will be added (most frequent first) to the word list "${name}".`,
            )}
            {p.owned > 0 &&
              t(
                `已有的 ${p.owned} 个单词不会重复添加，仅归入该单词本。`,
                ` ${plural(p.owned, "existing word")} won't be duplicated, only added to the list.`,
              )}
          </p>
          <p className="muted">
            {t(
              "新卡按每日新卡上限逐日释放，不会一次全部出现在复习中。",
              "New cards are released daily up to your new card limit, not all at once.",
            )}
          </p>
        </ConfirmDialog>
      )}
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
  // 删除前弹框确认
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
    <li className="book-card" style={{ "--book": bookColor(b.id) } as CSSProperties}>
      <div className="book-head">
        {renaming === null ? (
          <>
            <button
              className="book-name"
              title={t("查看该单词本中的单词", "View words in this list")}
              onClick={onOpen}
            >
              {b.name}
            </button>
            <div className="actions">
              <button className="icon-btn" title={t("重命名", "Rename")} onClick={() => setRenaming(b.name)}>
                <Pencil size={15} />
              </button>
              <button
                className="icon-btn danger-icon"
                disabled={busy}
                title={t("删除单词本（保留其中的单词与复习进度）", "Delete word list (words and review progress are kept)")}
                onClick={() => setConfirm(true)}
              >
                <Trash2 size={15} />
              </button>
            </div>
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
            <button type="submit" className="small" disabled={busy || !renaming.trim()}>
              {t("保存", "Save")}
            </button>
            <button type="button" className="ghost small" onClick={() => setRenaming(null)}>
              {t("取消", "Cancel")}
            </button>
          </form>
        )}
      </div>
      <div className="book-stats">
        <span>
          <b>{b.words}</b> {t("个单词", b.words === 1 ? "word" : "words")}
        </span>
        <span className={b.due > 0 ? "book-due" : undefined}>
          {b.due > 0 ? (
            <>
              {t("今日待复习", "Due today")} <b>{b.due}</b>
            </>
          ) : (
            t("今日无待复习", "Nothing due today")
          )}
        </span>
      </div>
      <form className="book-add" onSubmit={add}>
        <input
          value={word}
          onChange={(e) => setWord(e.target.value)}
          placeholder={t("添加单词到此单词本", "Add a word to this list")}
          spellCheck={false}
        />
        <button type="submit" className="ghost small" disabled={busy || !word.trim()}>
          <Plus size={15} />
          {t("添加", "Add")}
        </button>
        <button
          type="button"
          className="small"
          disabled={b.due === 0}
          title={b.due === 0 ? t("今日无待复习", "Nothing due today") : t("复习此单词本", "Review this list")}
          onClick={onReview}
        >
          <GalleryVerticalEnd size={15} />
          {t("复习", "Review")}
        </button>
      </form>
      {msg && msg.text && <p className={msg.error ? "msg error" : "msg"}>{msg.text}</p>}
      {confirm && (
        <ConfirmDialog
          title={t(`删除单词本「${b.name}」？`, `Delete "${b.name}"?`)}
          confirmText={t("删除", "Delete")}
          danger
          onCancel={() => setConfirm(false)}
          onConfirm={() => {
            setConfirm(false);
            void onDelete();
          }}
        >
          <p>
            {t(
              `只删除单词本本身，其中的 ${b.words} 个单词及复习进度都会保留。`,
              `Only the list is deleted; its ${plural(b.words, "word")} and their review progress are kept.`,
            )}
          </p>
        </ConfirmDialog>
      )}
    </li>
  );
}
