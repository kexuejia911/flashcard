//! 单词与复习数据的 SQLite 存储。所有函数只依赖 `&Connection`，方便用内存数据库做单测。
//!
//! 词性、释义、音标来自离线词库 ECDICT（只读，挂载为 `ecdict` 库，见 [`attach_ecdict`]）；
//! 词库里没有的词不能添加。`words` 里的 pos / meaning 是用户改过的内容，NULL 表示用词库的；
//! 例句、例句翻译、备注都是用户自己写的。删单词时这些一起删掉。
//! 真人发音缓存在 `audio_cache`（按单词一条，删单词时不删），第一次播放时才下载。
//! 单词本存在 `books`，单词和单词本的关系在 `word_books`（一个词可以在几个单词本里）。单词本可以是空的；
//! 删单词本只删单词本和关系，单词留着。

use crate::ecdict;
use crate::optimize::History;
use crate::srs::{Phase, Rating, SrsState};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub id: i64,
    pub word: String,
    /// 词性，如 n. / v. / adj.，可为空
    pub pos: String,
    /// 用户自己的备注
    pub note: String,
    /// 中文释义（来自词库，可编辑），每个词性一行
    pub meaning: String,
    /// 英文释义（来自词库，可编辑），每个词性一行；词库里没有时为空
    pub meaning_en: String,
    /// 英文例句（用户自己写的）
    pub example: String,
    /// 例句中文翻译
    pub example_zh: String,
    /// 音标（来自词库），如 ˈæpl，可为空
    pub phonetic: String,
    /// 已下载的真人发音文件名（位于数据目录 audio/ 下），还没下载或没有真人发音则为 None
    pub audio_file: Option<String>,
    /// 创建时间，Unix 秒
    pub created_at: i64,
    /// 词性 / 中文释义 / 英文释义是用户改过的（不是词库原样）
    pub customized: bool,
    /// 已经开始学的卡片（按卡片类型排序）；没有的类型就是还没学过
    pub cards: Vec<Card>,
    /// 已暂停：不进复习队列，进度保留
    pub suspended: bool,
    /// 用户加了星标
    pub flagged: bool,
    /// 所在的单词本（按新建顺序）
    pub books: Vec<BookRef>,
    /// 第一次达到「已掌握」的时间（Unix 秒），还没掌握过为 None。之后忘了也保留（成就不收回），
    /// 撤销那次评分或重置进度时清掉
    pub mastered_at: Option<i64>,
}

/// 单词所在的一个单词本
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BookRef {
    pub id: i64,
    pub name: String,
}

/// 单词本
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    /// 里面有几个单词（含已暂停的）
    pub words: i64,
}

/// 卡片类型：一个词按复习方式分成几张卡，各自安排复习。
/// 0 看英文想中文 / 1 看中文想英文 / 2 看中文拼写 / 3 听发音拼写
pub const CARD_KINDS: [u8; 4] = [0, 1, 2, 3];

/// 一张已经开始学的卡片
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub card: u8,
    /// 下次复习时间，Unix 秒
    pub due_at: i64,
    pub srs: SrsState,
}

impl Word {
    /// 某种卡片的状态；None 表示这种卡还没学过
    pub fn card(&self, card: u8) -> Option<&Card> {
        self.cards.iter().find(|c| c.card == card)
    }
}

/// 复习队列里的一项：哪个词的哪种卡
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub word: Word,
    pub card: u8,
}

/// 表结构版本。v0.1.0 已发布（版本 1），之后改表结构要加一步迁移：
/// 建表语句改成最新结构，`MIGRATIONS` 里补上从上一版升级的 SQL，并把版本号加一。
pub const SCHEMA_VERSION: i64 = 2;

/// 从旧版本升级的 SQL：第 i 项把版本 i+1 升到 i+2
const MIGRATIONS: &[&str] = &[
    // 2（v0.1.1）：记录第一次掌握的时间
    "ALTER TABLE words ADD COLUMN mastered_at INTEGER;",
];

/// 打开数据库后调用：新库建表，旧库逐版迁移。
pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    if version > 0 {
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize - 1) {
            conn.execute_batch(&format!(
                "BEGIN; {sql} PRAGMA user_version = {}; COMMIT;",
                i + 2
            ))?;
        }
        return Ok(());
    }
    conn.execute_batch(&format!(
        "BEGIN;
        CREATE TABLE audio_cache (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            word        TEXT    NOT NULL UNIQUE COLLATE NOCASE,
            -- audio/ 下的 mp3 文件名（按 id 命名）；NULL 表示查过了、没有真人发音
            audio_file  TEXT,
            updated_at  INTEGER NOT NULL
        );
        CREATE TABLE words (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            word        TEXT    NOT NULL UNIQUE COLLATE NOCASE,
            note        TEXT    NOT NULL DEFAULT '',
            -- 用户改过的词性 / 中文释义 / 英文释义，NULL 表示用词库的
            pos         TEXT,
            meaning     TEXT,
            meaning_en  TEXT,
            example     TEXT    NOT NULL DEFAULT '',
            example_zh  TEXT    NOT NULL DEFAULT '',
            created_at  INTEGER NOT NULL,
            suspended   INTEGER NOT NULL DEFAULT 0,
            flagged     INTEGER NOT NULL DEFAULT 0,
            -- 第一次达到「已掌握」的时间，NULL 表示还没掌握过
            mastered_at INTEGER
        );
        CREATE TABLE review_state (
            word_id        INTEGER NOT NULL REFERENCES words(id),
            -- 卡片类型：0 看英文想中文 / 1 看中文想英文 / 2 看中文拼写 / 3 听发音拼写
            card           INTEGER NOT NULL DEFAULT 0,
            due_at         INTEGER NOT NULL,
            phase          INTEGER NOT NULL,  -- 1 学习中 / 2 复习 / 3 重新学习
            step           INTEGER NOT NULL,
            reps           INTEGER NOT NULL,
            lapses         INTEGER NOT NULL,
            stability      REAL    NOT NULL,
            difficulty     REAL    NOT NULL,
            interval_days  INTEGER NOT NULL,
            last_review    INTEGER NOT NULL,
            PRIMARY KEY (word_id, card)
        );
        CREATE INDEX idx_review_state_due ON review_state(due_at);
        CREATE TABLE review_log (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            word_id      INTEGER NOT NULL,
            card         INTEGER NOT NULL DEFAULT 0,
            rating       INTEGER NOT NULL,
            reviewed_at  INTEGER NOT NULL
        );
        CREATE INDEX idx_review_log_word ON review_log(word_id);
        CREATE TABLE books (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            name        TEXT    NOT NULL UNIQUE COLLATE NOCASE,
            created_at  INTEGER NOT NULL
        );
        CREATE TABLE word_books (
            word_id  INTEGER NOT NULL REFERENCES words(id),
            book_id  INTEGER NOT NULL REFERENCES books(id),
            PRIMARY KEY (word_id, book_id)
        );
        CREATE INDEX idx_word_books_book ON word_books(book_id);
        PRAGMA user_version = {SCHEMA_VERSION};
        COMMIT;"
    ))
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 离线词库的表结构（和 scripts/build_ecdict.py 一致），单测里用它建内存词库
#[cfg(test)]
pub const ECDICT_SCHEMA: &str = "CREATE TABLE ecdict.ecdict (
    word         TEXT NOT NULL PRIMARY KEY COLLATE NOCASE,
    phonetic     TEXT NOT NULL DEFAULT '',
    translation  TEXT NOT NULL,
    rank         INTEGER NOT NULL DEFAULT 0,
    definition   TEXT NOT NULL DEFAULT ''
) WITHOUT ROWID";

/// 预设单词本：ECDICT 的考试标签（zk 中考、cet4 四级…）和每个标签的词，和 scripts/build_ecdict.py 一致（单测建表用）
#[cfg(test)]
pub const PRESET_SCHEMA: &str = "CREATE TABLE ecdict.preset_word (
    preset  TEXT NOT NULL,
    word    TEXT NOT NULL COLLATE NOCASE,
    PRIMARY KEY (preset, word)
) WITHOUT ROWID";

/// 把离线词库挂载成 `ecdict` 库（只读用，从不写入）。
pub fn attach_ecdict(conn: &Connection, path: &str) -> rusqlite::Result<()> {
    conn.execute("ATTACH DATABASE ?1 AS ecdict", [path])?;
    Ok(())
}

/// 一个预设单词本
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    /// 标签：zk gk cet4 cet6 ky ielts toefl gre
    pub preset: String,
    /// 一共多少个词
    pub total: i64,
    /// 其中已经在单词列表里的
    pub owned: i64,
}

/// 所有预设单词本和词数
pub fn list_presets(conn: &Connection) -> rusqlite::Result<Vec<Preset>> {
    let mut stmt = conn.prepare(
        "SELECT p.preset, COUNT(*), COUNT(w.id) FROM ecdict.preset_word p
         LEFT JOIN words w ON w.word = p.word
         GROUP BY p.preset",
    )?;
    stmt.query_map([], |r| {
        Ok(Preset {
            preset: r.get(0)?,
            total: r.get(1)?,
            owned: r.get(2)?,
        })
    })?
    .collect()
}

/// 一键导入预设单词本：建（或用已有的）叫 `book` 的单词本，把预设里的词都加进去。
/// 没有的词按词频从常用到少见依次添加（新卡按添加顺序放出，常用词先学），已有的只加进单词本
pub fn import_preset(
    conn: &Connection,
    preset: &str,
    book: &str,
    now: i64,
) -> rusqlite::Result<ImportResult> {
    let mut stmt = conn.prepare(
        "SELECT p.word FROM ecdict.preset_word p JOIN ecdict.ecdict e ON e.word = p.word
         WHERE p.preset = ?1
         ORDER BY e.rank = 0, e.rank, p.word",
    )?;
    let entries = stmt
        .query_map([preset], |r| {
            Ok(crate::transfer::Entry {
                word: r.get(0)?,
                ..Default::default()
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    import_entries(conn, &entries, now, Some(book))
}

const SELECT_WORD: &str = "SELECT w.id, w.word, w.pos, w.note, a.audio_file, w.created_at,
        w.meaning, w.example, w.example_zh, w.suspended, w.flagged,
        e.translation, e.phonetic, e.definition, w.meaning_en, w.mastered_at
    FROM words w
    LEFT JOIN ecdict.ecdict e ON e.word = w.word
    LEFT JOIN audio_cache a ON a.word = w.word";

/// 读出一行单词（卡片状态另外用 [`load_cards`] 补上）
fn row_to_word(r: &rusqlite::Row) -> rusqlite::Result<Word> {
    let (auto_pos, auto_meaning) =
        ecdict::format(&r.get::<_, Option<String>>(11)?.unwrap_or_default());
    let pos: Option<String> = r.get(2)?;
    let meaning: Option<String> = r.get(6)?;
    let meaning_en: Option<String> = r.get(14)?;
    let auto_meaning_en = ecdict::format_en(&r.get::<_, Option<String>>(13)?.unwrap_or_default());
    Ok(Word {
        id: r.get(0)?,
        word: r.get(1)?,
        customized: pos.is_some() || meaning.is_some() || meaning_en.is_some(),
        pos: pos.unwrap_or(auto_pos),
        note: r.get(3)?,
        meaning: meaning.unwrap_or(auto_meaning),
        meaning_en: meaning_en.unwrap_or(auto_meaning_en),
        example: r.get(7)?,
        example_zh: r.get(8)?,
        phonetic: ecdict::phonetic(&r.get::<_, Option<String>>(12)?.unwrap_or_default()),
        audio_file: r.get(4)?,
        created_at: r.get(5)?,
        cards: Vec::new(),
        suspended: r.get(9)?,
        flagged: r.get(10)?,
        books: Vec::new(),
        mastered_at: r.get(15)?,
    })
}

/// 读出单词所在的单词本，按单词分组（`word_id` 为 None 时读全部）
fn load_books(
    conn: &Connection,
    word_id: Option<i64>,
) -> rusqlite::Result<std::collections::HashMap<i64, Vec<BookRef>>> {
    let mut stmt = conn.prepare(
        "SELECT wb.word_id, b.id, b.name FROM word_books wb JOIN books b ON b.id = wb.book_id
         WHERE ?1 IS NULL OR wb.word_id = ?1
         ORDER BY wb.word_id, b.id",
    )?;
    let rows = stmt.query_map([word_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            BookRef {
                id: r.get(1)?,
                name: r.get(2)?,
            },
        ))
    })?;
    let mut map: std::collections::HashMap<i64, Vec<BookRef>> = std::collections::HashMap::new();
    for row in rows {
        let (id, book) = row?;
        map.entry(id).or_default().push(book);
    }
    Ok(map)
}

/// 单词本名字最长多少个字
pub const BOOK_MAX_CHARS: usize = 20;

/// 整理单词本名：去掉首尾空格、合并连续空格、去掉分隔符（逗号、分号、顿号，CSV 里用来隔开几个单词本），
/// 太长的截断。整理完是空的返回 None。
pub fn normalize_book(book: &str) -> Option<String> {
    let cleaned: String = book
        .chars()
        .map(|c| if ",;，；、".contains(c) { ' ' } else { c })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(BOOK_MAX_CHARS).collect();
    let cut = cut.trim().to_string();
    (!cut.is_empty()).then_some(cut)
}

/// 所有单词本，按新建顺序（「第一课」「第二课」这样的能排对）
pub fn list_books(conn: &Connection) -> rusqlite::Result<Vec<Book>> {
    let mut stmt = conn.prepare(
        "SELECT b.id, b.name, b.created_at, COUNT(wb.word_id) FROM books b
         LEFT JOIN word_books wb ON wb.book_id = b.id
         GROUP BY b.id ORDER BY b.id",
    )?;
    stmt.query_map([], |r| {
        Ok(Book {
            id: r.get(0)?,
            name: r.get(1)?,
            created_at: r.get(2)?,
            words: r.get(3)?,
        })
    })?
    .collect()
}

fn get_book(conn: &Connection, id: i64) -> Result<Book, WordError> {
    list_books(conn)?
        .into_iter()
        .find(|b| b.id == id)
        .ok_or(WordError::BookNotFound)
}

/// 按名字找单词本的 id（忽略大小写）
fn book_id_by_name(conn: &Connection, name: &str) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT id FROM books WHERE name = ?1", [name], |r| r.get(0))
        .optional()
}

/// 新建单词本。名字会整理；重名（忽略大小写）报错。
pub fn create_book(conn: &Connection, name: &str, now: i64) -> Result<Book, WordError> {
    let name = normalize_book(name).ok_or(WordError::BookEmpty)?;
    if book_id_by_name(conn, &name)?.is_some() {
        return Err(WordError::BookDuplicate(name));
    }
    conn.execute(
        "INSERT INTO books (name, created_at) VALUES (?1, ?2)",
        params![name, now],
    )?;
    get_book(conn, conn.last_insert_rowid())
}

/// 按名字找单词本，没有就新建（导入时用）
fn book_by_name_or_create(
    conn: &Connection,
    name: &str,
    now: i64,
) -> rusqlite::Result<Option<i64>> {
    let Some(name) = normalize_book(name) else {
        return Ok(None);
    };
    if let Some(id) = book_id_by_name(conn, &name)? {
        return Ok(Some(id));
    }
    conn.execute(
        "INSERT INTO books (name, created_at) VALUES (?1, ?2)",
        params![name, now],
    )?;
    Ok(Some(conn.last_insert_rowid()))
}

/// 改名。只改大小写也行；和别的单词本重名报错。
pub fn rename_book(conn: &Connection, id: i64, name: &str) -> Result<Book, WordError> {
    get_book(conn, id)?;
    let name = normalize_book(name).ok_or(WordError::BookEmpty)?;
    if book_id_by_name(conn, &name)?.is_some_and(|other| other != id) {
        return Err(WordError::BookDuplicate(name));
    }
    conn.execute(
        "UPDATE books SET name = ?2 WHERE id = ?1",
        params![id, name],
    )?;
    get_book(conn, id)
}

/// 删除单词本：只删单词本和单词的归属，单词和复习进度都留着。
pub fn delete_book(conn: &Connection, id: i64) -> Result<(), WordError> {
    get_book(conn, id)?;
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        conn.execute("DELETE FROM word_books WHERE book_id = ?1", [id])?;
        conn.execute("DELETE FROM books WHERE id = ?1", [id])
    })();
    match res {
        Ok(_) => conn.execute_batch("COMMIT")?,
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e.into());
        }
    }
    Ok(())
}

/// 把单词放进单词本（已经在的不重复）
fn link_book(conn: &Connection, word_id: i64, book_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO word_books (word_id, book_id) VALUES (?1, ?2)",
        params![word_id, book_id],
    )?;
    Ok(())
}

/// 把单词所在的单词本换成 `book_ids`（只认已有的单词本，不存在的忽略）。返回改完的单词。
pub fn set_books(conn: &Connection, id: i64, book_ids: &[i64]) -> Result<Word, WordError> {
    get_word(conn, id)?.ok_or(WordError::NotFound)?;
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        conn.execute("DELETE FROM word_books WHERE word_id = ?1", [id])?;
        for b in book_ids {
            conn.execute(
                "INSERT OR IGNORE INTO word_books (word_id, book_id)
                 SELECT ?1, id FROM books WHERE id = ?2",
                params![id, b],
            )?;
        }
        Ok::<_, rusqlite::Error>(())
    })();
    match res {
        Ok(()) => conn.execute_batch("COMMIT")?,
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e.into());
        }
    }
    get_word(conn, id)?.ok_or(WordError::NotFound)
}

/// 往单词本里加词：单词已经有（忽略大小写）就放进单词本，没有就新建（要在词库里）再放进去。
/// 返回单词和是不是新建的。
pub fn add_word_to_book(
    conn: &Connection,
    book_id: i64,
    word: &str,
) -> Result<(Word, bool), WordError> {
    get_book(conn, book_id)?;
    let existing: Option<i64> = conn
        .query_row("SELECT id FROM words WHERE word = ?1", [word.trim()], |r| {
            r.get(0)
        })
        .optional()?;
    let (id, created) = match existing {
        Some(id) => (id, false),
        None => (add_word(conn, word, "", "")?.id, true),
    };
    link_book(conn, id, book_id)?;
    Ok((get_word(conn, id)?.ok_or(WordError::NotFound)?, created))
}

/// 复习范围的「不在任何单词本里」
pub const SCOPE_NO_BOOK: i64 = 0;

/// 单词在不在复习范围里：None 全部；Some(0) 不在任何单词本里的；Some(id) 在这个单词本里的
pub fn in_scope(w: &Word, scope: Option<i64>) -> bool {
    match scope {
        None => true,
        Some(SCOPE_NO_BOOK) => w.books.is_empty(),
        Some(id) => w.books.iter().any(|b| b.id == id),
    }
}

/// 读出卡片状态，按单词分组（`word_id` 为 None 时读全部）
fn load_cards(
    conn: &Connection,
    word_id: Option<i64>,
) -> rusqlite::Result<std::collections::HashMap<i64, Vec<Card>>> {
    let mut stmt = conn.prepare(
        "SELECT word_id, card, due_at, reps, lapses, stability, difficulty, interval_days,
                last_review, phase, step
         FROM review_state WHERE ?1 IS NULL OR word_id = ?1 ORDER BY word_id, card",
    )?;
    let rows = stmt.query_map([word_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            Card {
                card: r.get(1)?,
                due_at: r.get(2)?,
                srs: SrsState {
                    reps: r.get(3)?,
                    lapses: r.get(4)?,
                    stability: r.get(5)?,
                    difficulty: r.get(6)?,
                    interval_days: r.get(7)?,
                    last_review: r.get(8)?,
                    phase: Phase::from_i64(r.get(9)?),
                    step: r.get(10)?,
                },
            },
        ))
    })?;
    let mut map: std::collections::HashMap<i64, Vec<Card>> = std::collections::HashMap::new();
    for row in rows {
        let (id, card) = row?;
        map.entry(id).or_default().push(card);
    }
    Ok(map)
}

/// 暂停 / 恢复、加星标 / 取消星标；传 None 的不改。返回改完的单词。
pub fn set_flags(
    conn: &Connection,
    id: i64,
    suspended: Option<bool>,
    flagged: Option<bool>,
) -> Result<Word, WordError> {
    let n = conn.execute(
        "UPDATE words SET suspended = COALESCE(?2, suspended), flagged = COALESCE(?3, flagged)
         WHERE id = ?1",
        params![id, suspended, flagged],
    )?;
    if n == 0 {
        return Err(WordError::NotFound);
    }
    get_word(conn, id)?.ok_or(WordError::NotFound)
}

/// 重置复习进度：删掉所有卡片的复习状态，变回新词（按添加顺序重新排进新词里）。
/// 复习记录 `review_log` 保留，统计里的历史次数不变；暂停、星标和用户写的内容都不动。
/// 掌握时间清掉（重新学，重新掌握）。
pub fn reset_progress(conn: &Connection, id: i64) -> Result<Word, WordError> {
    get_word(conn, id)?.ok_or(WordError::NotFound)?;
    conn.execute("DELETE FROM review_state WHERE word_id = ?1", [id])?;
    conn.execute("UPDATE words SET mastered_at = NULL WHERE id = ?1", [id])?;
    get_word(conn, id)?.ok_or(WordError::NotFound)
}

/// 最新添加的排在前面。
pub fn list_words(conn: &Connection) -> rusqlite::Result<Vec<Word>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT_WORD} ORDER BY w.created_at DESC, w.id DESC"
    ))?;
    let mut words: Vec<Word> = stmt.query_map([], row_to_word)?.collect::<Result<_, _>>()?;
    let mut cards = load_cards(conn, None)?;
    let mut books = load_books(conn, None)?;
    for w in &mut words {
        w.cards = cards.remove(&w.id).unwrap_or_default();
        w.books = books.remove(&w.id).unwrap_or_default();
    }
    Ok(words)
}

pub fn get_word(conn: &Connection, id: i64) -> rusqlite::Result<Option<Word>> {
    let w = conn
        .query_row(&format!("{SELECT_WORD} WHERE w.id = ?1"), [id], row_to_word)
        .optional()?;
    Ok(match w {
        Some(mut w) => {
            w.cards = load_cards(conn, Some(id))?.remove(&id).unwrap_or_default();
            w.books = load_books(conn, Some(id))?.remove(&id).unwrap_or_default();
            Some(w)
        }
        None => None,
    })
}

#[derive(Debug, PartialEq)]
pub enum WordError {
    Empty,
    /// 词库里没有这个词；带上拼写相近的候选
    NotInDict {
        word: String,
        suggestions: Vec<String>,
    },
    Duplicate,
    NotFound,
    BookEmpty,
    BookDuplicate(String),
    BookNotFound,
    Db(String),
}

impl std::fmt::Display for WordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WordError::Empty => write!(f, "单词不能为空"),
            WordError::NotInDict { word, suggestions } => {
                write!(f, "词库中未找到「{word}」")?;
                if !suggestions.is_empty() {
                    write!(f, "，你可能想输入：{}", suggestions.join("、"))?;
                }
                Ok(())
            }
            WordError::Duplicate => write!(f, "该单词已存在"),
            WordError::NotFound => write!(f, "该单词不存在"),
            WordError::BookEmpty => write!(f, "单词本名称不能为空"),
            WordError::BookDuplicate(name) => write!(f, "单词本「{name}」已存在"),
            WordError::BookNotFound => write!(f, "单词本不存在"),
            WordError::Db(e) => write!(f, "数据库错误：{e}"),
        }
    }
}

impl From<rusqlite::Error> for WordError {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::SqliteFailure(ref f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                WordError::Duplicate
            }
            e => WordError::Db(e.to_string()),
        }
    }
}

/// 词库里的一条（已整理好）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DictEntry {
    /// 词库里的拼写
    pub word: String,
    pub pos: String,
    pub meaning: String,
    pub meaning_en: String,
}

/// 在离线词库里查词（忽略大小写）。
pub fn dict_entry(conn: &Connection, word: &str) -> rusqlite::Result<Option<DictEntry>> {
    conn.query_row(
        "SELECT word, translation, definition FROM ecdict.ecdict WHERE word = ?1",
        [word.trim()],
        |r| {
            let (pos, meaning) = ecdict::format(&r.get::<_, String>(1)?);
            Ok(DictEntry {
                word: r.get(0)?,
                pos,
                meaning,
                meaning_en: ecdict::format_en(&r.get::<_, String>(2)?),
            })
        },
    )
    .optional()
}

/// 给词库里没有的词找几个拼写相近的（首字母相同、编辑距离不超过 2）。
/// 距离小的在前，一样时常用的（词频排名靠前）在前。
pub fn suggest(conn: &Connection, word: &str, limit: usize) -> rusqlite::Result<Vec<String>> {
    let word = word.trim().to_lowercase();
    let Some(first) = word.chars().next() else {
        return Ok(Vec::new());
    };
    let len = word.chars().count() as i64;
    // 按首字母做范围查询，能用上主键索引
    let mut stmt = conn.prepare(
        "SELECT word, rank FROM ecdict.ecdict
         WHERE word >= ?1 AND word < ?2 AND length(word) BETWEEN ?3 AND ?4",
    )?;
    let next = char::from_u32(first as u32 + 1).unwrap_or(first);
    let rows = stmt.query_map(
        params![first.to_string(), next.to_string(), len - 2, len + 2],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    )?;
    let mut found: Vec<(usize, i64, String)> = Vec::new();
    for row in rows {
        let (w, rank) = row?;
        let d = ecdict::edit_distance(&word, &w.to_lowercase());
        if d <= 2 {
            // 不知道词频的当作最不常用
            found.push((d, if rank > 0 { rank } else { i64::MAX }, w));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    Ok(found.into_iter().take(limit).map(|(_, _, w)| w).collect())
}

/// 词库里没有就报错（带上拼写相近的候选）
fn require_in_dict(conn: &Connection, word: &str) -> Result<DictEntry, WordError> {
    match dict_entry(conn, word)? {
        Some(e) => Ok(e),
        None => Err(WordError::NotInDict {
            word: word.trim().to_string(),
            suggestions: suggest(conn, word, 5)?,
        }),
    }
}

/// 添加单词。单词会去掉首尾空格，大小写不敏感地去重；词库里没有的词不能加。
pub fn add_word(conn: &Connection, word: &str, pos: &str, note: &str) -> Result<Word, WordError> {
    let word = word.trim();
    if word.is_empty() {
        return Err(WordError::Empty);
    }
    require_in_dict(conn, word)?;
    conn.execute(
        "INSERT INTO words (word, pos, note, created_at) VALUES (?1, NULLIF(?2, ''), ?3, ?4)",
        params![word, pos.trim(), note.trim(), now_secs()],
    )?;
    let id = conn.last_insert_rowid();
    get_word(conn, id)?.ok_or(WordError::NotFound)
}

/// 编辑单词时可修改的字段
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordFields {
    pub word: String,
    pub pos: String,
    pub note: String,
    pub meaning: String,
    pub meaning_en: String,
    pub example: String,
    pub example_zh: String,
}

/// 保存编辑框里的内容。词性 / 释义和 `base`（编辑前显示的词库内容）一样就存 NULL，
/// 这样没动过的继续跟着词库走；例句和备注是用户自己的，原样保存。
fn save_fields(
    conn: &Connection,
    id: i64,
    f: &WordFields,
    base: &DictEntry,
) -> rusqlite::Result<()> {
    let custom = |v: &str, auto: &str| {
        let v = v.trim();
        (v != auto).then(|| v.to_string())
    };
    conn.execute(
        "UPDATE words SET pos = ?1, meaning = ?2, example = ?3, example_zh = ?4, note = ?5,
            meaning_en = ?7
         WHERE id = ?6",
        params![
            custom(&f.pos, &base.pos),
            custom(&f.meaning, &base.meaning),
            f.example.trim(),
            f.example_zh.trim(),
            f.note.trim(),
            id,
            custom(&f.meaning_en, &base.meaning_en),
        ],
    )?;
    Ok(())
}

/// 修改单词，复习进度不变。改拼写时新拼写也必须在词库里，没改过的词性 / 释义自动换成新词的。
/// 返回 (修改前, 修改后)。
pub fn update_word(conn: &Connection, id: i64, f: &WordFields) -> Result<(Word, Word), WordError> {
    let word = f.word.trim();
    if word.is_empty() {
        return Err(WordError::Empty);
    }
    let before = get_word(conn, id)?.ok_or(WordError::NotFound)?;
    if !word.eq_ignore_ascii_case(&before.word) {
        require_in_dict(conn, word)?;
    }
    let base = dict_entry(conn, &before.word)?.unwrap_or_default();
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        conn.execute(
            "UPDATE words SET word = ?1 WHERE id = ?2",
            params![word, id],
        )?;
        save_fields(conn, id, f, &base)
    })();
    match res {
        Ok(()) => conn.execute_batch("COMMIT")?,
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e.into());
        }
    }
    let after = get_word(conn, id)?.ok_or(WordError::NotFound)?;
    Ok((before, after))
}

/// 丢掉用户改过的词性 / 中英文释义，恢复成词库内容（例句和备注不动）。
pub fn reset_custom(conn: &Connection, id: i64) -> Result<Word, WordError> {
    let n = conn.execute(
        "UPDATE words SET pos = NULL, meaning = NULL, meaning_en = NULL WHERE id = ?1",
        [id],
    )?;
    if n == 0 {
        return Err(WordError::NotFound);
    }
    get_word(conn, id)?.ok_or(WordError::NotFound)
}

/// 发音缓存的状态：None 表示还没查过；Some(None) 表示查过、没有真人发音；Some(Some(文件名))
pub fn audio_entry(conn: &Connection, word: &str) -> rusqlite::Result<Option<Option<String>>> {
    conn.query_row(
        "SELECT audio_file FROM audio_cache WHERE word = ?1",
        [word.trim()],
        |r| r.get(0),
    )
    .optional()
}

/// 记一条发音缓存（文件名先空着），返回 id，用来给 mp3 命名。已有就直接返回。
pub fn audio_row(conn: &Connection, word: &str) -> rusqlite::Result<i64> {
    let word = word.trim();
    conn.execute(
        "INSERT OR IGNORE INTO audio_cache (word, updated_at) VALUES (?1, ?2)",
        params![word, now_secs()],
    )?;
    conn.query_row("SELECT id FROM audio_cache WHERE word = ?1", [word], |r| {
        r.get(0)
    })
}

pub fn set_audio_file(conn: &Connection, word: &str, file: Option<&str>) -> rusqlite::Result<()> {
    audio_row(conn, word)?;
    conn.execute(
        "UPDATE audio_cache SET audio_file = ?1, updated_at = ?2 WHERE word = ?3",
        params![file, now_secs(), word.trim()],
    )?;
    Ok(())
}

/// 删掉一条发音缓存（保存 mp3 失败时用，下次播放会重新下载）
pub fn forget_audio(conn: &Connection, word: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM audio_cache WHERE word = ?1", [word.trim()])?;
    Ok(())
}

/// 删除单词及其复习记录、用户写的内容，返回被删除的单词。发音缓存保留，下次再加这个词不用重新下载。
pub fn delete_word(conn: &Connection, id: i64) -> rusqlite::Result<Option<Word>> {
    let w = get_word(conn, id)?;
    if w.is_some() {
        conn.execute_batch("BEGIN")?;
        let res = (|| {
            conn.execute("DELETE FROM review_log WHERE word_id = ?1", [id])?;
            conn.execute("DELETE FROM review_state WHERE word_id = ?1", [id])?;
            conn.execute("DELETE FROM word_books WHERE word_id = ?1", [id])?;
            conn.execute("DELETE FROM words WHERE id = ?1", [id])
        })();
        match res {
            Ok(_) => conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
    }
    Ok(w)
}

/// `since` 之后第一次复习的卡片数（也就是今天学了几张新卡）。
pub fn new_learned_since(conn: &Connection, since: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM (SELECT 1 FROM review_log GROUP BY word_id, card
                               HAVING MIN(reviewed_at) >= ?1)",
        [since],
        |r| r.get(0),
    )
}

/// 待复习队列。只看 `kinds` 里的卡片类型（设置里选的复习方式），已暂停的词不出现。
/// - 先是到期时间 ≤ `until` 的卡（最早到期的在前）。学习 / 重学步骤里的卡总会出现；
///   复习阶段的卡同一个词一天只出一张（最早到期的那张），今天已经复习过这个词的其他卡就留到以后
/// - 然后是新卡：按单词添加顺序，每个词取第一种还没学过的类型；同一个词一天只出一张新卡，
///   今天复习过或队列里已经有它的卡就不出。`new_limit` 是每天新卡上限（减去今天已学的），`None` 表示不限
pub fn review_queue(
    conn: &Connection,
    since: i64,
    until: i64,
    new_limit: Option<i64>,
    kinds: &[u8],
    scope: Option<i64>,
) -> rusqlite::Result<Vec<QueueItem>> {
    let mut words = list_words(conn)?;
    // 每日新卡上限是所有范围共用的（new_learned_since 不看范围）
    words.retain(|w| !w.suspended && in_scope(w, scope));
    words.sort_by_key(|w| (w.created_at, w.id));
    let reviewed_today: std::collections::HashSet<i64> = {
        let mut stmt =
            conn.prepare("SELECT DISTINCT word_id FROM review_log WHERE reviewed_at >= ?1")?;
        stmt.query_map([since], |r| r.get(0))?
            .collect::<Result<_, _>>()?
    };

    let mut due: Vec<(i64, QueueItem)> = Vec::new();
    let mut in_queue = std::collections::HashSet::new();
    for w in &words {
        let cards: Vec<&Card> = w
            .cards
            .iter()
            .filter(|c| kinds.contains(&c.card) && c.due_at <= until)
            .collect();
        let learning: Vec<&&Card> = cards
            .iter()
            .filter(|c| c.srs.phase != Phase::Review)
            .collect();
        for c in &learning {
            due.push((
                c.due_at,
                QueueItem {
                    word: w.clone(),
                    card: c.card,
                },
            ));
        }
        if learning.is_empty() && !reviewed_today.contains(&w.id) {
            if let Some(c) = cards.iter().min_by_key(|c| (c.due_at, c.card)) {
                due.push((
                    c.due_at,
                    QueueItem {
                        word: w.clone(),
                        card: c.card,
                    },
                ));
            }
        }
        if !cards.is_empty() {
            in_queue.insert(w.id);
        }
    }
    due.sort_by_key(|(at, item)| (*at, item.word.id, item.card));
    let mut out: Vec<QueueItem> = due.into_iter().map(|(_, item)| item).collect();

    // 新卡按类型顺序出：先看英文想中文，再看中文想英文……
    let mut new_kinds: Vec<u8> = kinds
        .iter()
        .copied()
        .filter(|k| CARD_KINDS.contains(k))
        .collect();
    new_kinds.sort();
    new_kinds.dedup();
    let mut room = match new_limit {
        Some(n) => (n - new_learned_since(conn, since)?).max(0),
        None => i64::MAX,
    };
    for w in &words {
        if room == 0 {
            break;
        }
        if in_queue.contains(&w.id) || reviewed_today.contains(&w.id) {
            continue;
        }
        if let Some(&card) = new_kinds.iter().find(|k| w.card(**k).is_none()) {
            out.push(QueueItem {
                word: w.clone(),
                card,
            });
            room -= 1;
        }
    }
    Ok(out)
}

/// 单词的学习状态（只看 `kinds` 里的卡片）：都没学过 → 没学过；有卡在学习 / 重学步骤 → 学习中；
/// 每种都学过且间隔都 ≥ 21 天 → 已掌握；其余 → 巩固中。前端 `wordStatus` 和这里一致
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordStatus {
    New,
    Learning,
    Young,
    Mastered,
}

pub fn word_status(w: &Word, kinds: &[u8]) -> WordStatus {
    let cards: Vec<&Card> = w.cards.iter().filter(|c| kinds.contains(&c.card)).collect();
    if cards.is_empty() {
        WordStatus::New
    } else if cards.iter().any(|c| c.srs.phase != Phase::Review) {
        WordStatus::Learning
    } else if kinds.iter().all(|k| w.card(*k).is_some())
        && cards.iter().all(|c| c.srs.interval_days >= MASTERED_DAYS)
    {
        WordStatus::Mastered
    } else {
        WordStatus::Young
    }
}

/// 复习统计
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    /// 已暂停的词；下面四类都不含已暂停的
    pub suspended: i64,
    /// 还没学过的新词
    pub new_words: i64,
    /// 学习中（还在学习 / 重学步骤里）
    pub learning: i64,
    /// 巩固中（已进入复习，间隔 < 21 天）
    pub young: i64,
    /// 已掌握（间隔 ≥ 21 天）
    pub mastered: i64,
    pub today_reviews: i64,
    /// 今天"重来"的次数
    pub today_again: i64,
    /// 今天第一次学的新卡数
    pub today_new: i64,
    pub total_reviews: i64,
    /// 连续打卡天数（今天还没复习的话，从昨天往前数）
    pub streak: i64,
    /// 最近 30 天每天的复习次数，最后一个是今天
    pub history: Vec<i64>,
    /// 未来 7 天每天到期的卡片数，第一个是今天（含已过期的）
    pub forecast: Vec<i64>,
}

pub const MASTERED_DAYS: i64 = 21;

/// 评分后调用：这个词现在是「已掌握」（按 `kinds` 判断）且以前没掌握过，就记下掌握时间 `now`。
/// 返回是不是这次刚掌握的
pub fn mark_mastered(conn: &Connection, id: i64, kinds: &[u8], now: i64) -> rusqlite::Result<bool> {
    let Some(w) = get_word(conn, id)? else {
        return Ok(false);
    };
    if w.mastered_at.is_some() || word_status(&w, kinds) != WordStatus::Mastered {
        return Ok(false);
    }
    conn.execute(
        "UPDATE words SET mastered_at = ?2 WHERE id = ?1 AND mastered_at IS NULL",
        params![id, now],
    )?;
    Ok(true)
}
const DAY: i64 = 86_400;

/// `utc_offset` 是本地时区相对 UTC 的秒数（东八区为 28800），用来按本地日期分天。
/// `kinds` 是设置里选的复习方式：单词分类和未来到期只看这些卡。
pub fn stats(
    conn: &Connection,
    now: i64,
    utc_offset: i64,
    kinds: &[u8],
) -> rusqlite::Result<Stats> {
    let day = |t: i64| (t + utc_offset).div_euclid(DAY);
    let today = day(now);
    let today_start = today * DAY - utc_offset;
    let mut s = Stats::default();
    s.forecast = vec![0; 7];

    for w in list_words(conn)? {
        s.total += 1;
        if w.suspended {
            s.suspended += 1;
            continue;
        }
        match word_status(&w, kinds) {
            WordStatus::New => s.new_words += 1,
            WordStatus::Learning => s.learning += 1,
            WordStatus::Young => s.young += 1,
            WordStatus::Mastered => s.mastered += 1,
        }
        for c in w.cards.iter().filter(|c| kinds.contains(&c.card)) {
            let i = (day(c.due_at) - today).max(0);
            if i < 7 {
                s.forecast[i as usize] += 1;
            }
        }
    }

    // 按本地日期汇总复习日志
    let mut per_day = std::collections::BTreeMap::new();
    let mut stmt = conn.prepare("SELECT reviewed_at, rating FROM review_log")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u8>(1)?)))?;
    for row in rows {
        let (t, rating) = row?;
        let d = day(t);
        *per_day.entry(d).or_insert(0) += 1;
        s.total_reviews += 1;
        if d == today {
            s.today_reviews += 1;
            if rating == 1 {
                s.today_again += 1;
            }
        }
    }
    s.today_new = new_learned_since(conn, today_start)?;
    s.history = (today - 29..=today)
        .map(|d| *per_day.get(&d).unwrap_or(&0))
        .collect();
    let mut d = if per_day.contains_key(&today) {
        today
    } else {
        today - 1
    };
    while per_day.contains_key(&d) {
        s.streak += 1;
        d -= 1;
    }
    Ok(s)
}

/// 撤销这张卡最近一次评分：删掉它最后一条复习日志，把调度状态恢复成评分前的样子
/// （`prev` 为 None 表示评分前还是新卡）。返回恢复后的单词。
pub fn undo_review(
    conn: &Connection,
    word_id: i64,
    card: u8,
    prev: Option<(&SrsState, i64)>,
) -> Result<Word, WordError> {
    conn.execute_batch("BEGIN")?;
    let res = (|| -> Result<(), WordError> {
        let last: Option<(i64, i64)> = conn
            .query_row(
                "SELECT id, reviewed_at FROM review_log WHERE id =
                    (SELECT MAX(id) FROM review_log WHERE word_id = ?1 AND card = ?2)",
                params![word_id, card],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((log_id, reviewed_at)) = last else {
            return Err(WordError::NotFound);
        };
        conn.execute("DELETE FROM review_log WHERE id = ?1", [log_id])?;
        // 这次评分让它掌握的：掌握时间一起撤掉
        conn.execute(
            "UPDATE words SET mastered_at = NULL WHERE id = ?1 AND mastered_at = ?2",
            params![word_id, reviewed_at],
        )?;
        match prev {
            Some((state, due_at)) => {
                write_state(conn, word_id, card, state, due_at)?;
            }
            None => {
                conn.execute(
                    "DELETE FROM review_state WHERE word_id = ?1 AND card = ?2",
                    params![word_id, card],
                )?;
            }
        }
        Ok(())
    })();
    match res {
        Ok(()) => conn.execute_batch("COMMIT")?,
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e);
        }
    }
    get_word(conn, word_id)?.ok_or(WordError::NotFound)
}

/// 写入（插入或覆盖）一张卡的调度状态
fn write_state(
    conn: &Connection,
    word_id: i64,
    card: u8,
    state: &SrsState,
    due_at: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO review_state (word_id, due_at, reps, lapses, stability, difficulty,
            interval_days, last_review, phase, step, card)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(word_id, card) DO UPDATE SET
            due_at = excluded.due_at, reps = excluded.reps, lapses = excluded.lapses,
            stability = excluded.stability, difficulty = excluded.difficulty,
            interval_days = excluded.interval_days, last_review = excluded.last_review,
            phase = excluded.phase, step = excluded.step",
        params![
            word_id,
            due_at,
            state.reps,
            state.lapses,
            state.stability,
            state.difficulty,
            state.interval_days,
            state.last_review,
            state.phase as i64,
            state.step,
            card
        ],
    )
}

/// 保存一次复习：更新这张卡的调度状态并记一条日志。
/// 每张卡按时间排好的复习记录，给优化 FSRS 参数用。
/// 记录不全的卡（比如从备份导入的：进度里的复习次数比记录多）跳过，免得从中间开始重放算错
pub fn review_histories(conn: &Connection) -> rusqlite::Result<Vec<History>> {
    let mut reps = std::collections::HashMap::new();
    let mut stmt = conn.prepare("SELECT word_id, card, reps FROM review_state")?;
    for row in stmt.query_map([], |r| {
        Ok((
            (r.get::<_, i64>(0)?, r.get::<_, i64>(1)?),
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (k, v) = row?;
        reps.insert(k, v);
    }
    let mut stmt = conn.prepare(
        "SELECT word_id, card, reviewed_at, rating FROM review_log
         ORDER BY word_id, card, reviewed_at, id",
    )?;
    let mut out: Vec<History> = Vec::new();
    let mut cur: Option<((i64, i64), History)> = None;
    let finish = |cur: Option<((i64, i64), History)>, out: &mut Vec<History>| {
        if let Some((k, h)) = cur
            && reps.get(&k).is_none_or(|&r| r <= h.len() as i64)
        {
            out.push(h);
        }
    };
    let rows = stmt.query_map([], |r| {
        Ok((
            (r.get::<_, i64>(0)?, r.get::<_, i64>(1)?),
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    for row in rows {
        let (k, at, rating) = row?;
        let Some(rating) = Rating::from_u8(rating as u8) else {
            continue;
        };
        if cur.as_ref().is_none_or(|(ck, _)| *ck != k) {
            finish(cur.take(), &mut out);
            cur = Some((k, Vec::new()));
        }
        cur.as_mut().unwrap().1.push((at, rating));
    }
    finish(cur, &mut out);
    Ok(out)
}

pub fn save_review(
    conn: &Connection,
    word_id: i64,
    card: u8,
    state: &SrsState,
    due_at: i64,
    rating: u8,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        write_state(conn, word_id, card, state, due_at)?;
        conn.execute(
            "INSERT INTO review_log (word_id, card, rating, reviewed_at) VALUES (?1, ?2, ?3, ?4)",
            params![word_id, card, rating, now],
        )
    })();
    match res {
        Ok(_) => conn.execute_batch("COMMIT"),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// 导入结果
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    /// 新加入的单词数
    pub added: usize,
    /// 因为已存在而跳过的单词数
    pub skipped: usize,
    /// 新加入的单词里带复习进度的数量（有任何一张卡的进度就算）
    pub with_progress: usize,
    /// 新加入的单词 id
    pub added_ids: Vec<i64>,
    /// 词库里没有、没导入的单词
    pub not_found: Vec<String>,
}

/// 批量导入。已存在的单词（不区分大小写）跳过，不覆盖内容和进度，只加到单词本；词库里没有的词也跳过；
/// 整批在一个事务里。`book` 是导入时这一批单词统一加到的单词本（已存在的也加）。
pub fn import_entries(
    conn: &Connection,
    entries: &[crate::transfer::Entry],
    now: i64,
    book: Option<&str>,
) -> rusqlite::Result<ImportResult> {
    let mut result = ImportResult::default();
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        for e in entries {
            // 词库里没有的词跳过
            let Some(base) = dict_entry(conn, &e.word)? else {
                result.not_found.push(e.word.trim().to_string());
                continue;
            };
            let inserted = conn.execute(
                "INSERT OR IGNORE INTO words (word, created_at, suspended, flagged, mastered_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    e.word.trim(),
                    e.created_at.unwrap_or(now),
                    e.suspended,
                    e.flagged,
                    e.mastered_at
                ],
            )?;
            // 新插入的单词 id 要马上取：下面新建单词本也会改 last_insert_rowid
            let new_id = (inserted > 0).then(|| conn.last_insert_rowid());
            let mut book_ids = Vec::new();
            for name in e.books.iter().map(String::as_str).chain(book) {
                book_ids.extend(book_by_name_or_create(conn, name, now)?);
            }
            let Some(id) = new_id else {
                let id: i64 = conn.query_row(
                    "SELECT id FROM words WHERE word = ?1",
                    [e.word.trim()],
                    |r| r.get(0),
                )?;
                for b in &book_ids {
                    link_book(conn, id, *b)?;
                }
                result.skipped += 1;
                continue;
            };
            for b in &book_ids {
                link_book(conn, id, *b)?;
            }
            // 文件里空着的词性 / 释义用词库的；和词库不一样的才算用户改过的
            let or_base = |v: &str, auto: &str| {
                if v.trim().is_empty() {
                    auto.to_string()
                } else {
                    v.to_string()
                }
            };
            let fields = WordFields {
                word: e.word.clone(),
                note: e.note.clone(),
                pos: or_base(&e.pos, &base.pos),
                meaning: or_base(&e.meaning, &base.meaning),
                meaning_en: or_base(&e.meaning_en, &base.meaning_en),
                example: e.example.clone(),
                example_zh: e.example_zh.clone(),
            };
            save_fields(conn, id, &fields, &base)?;
            result.added += 1;
            result.added_ids.push(id);
            let mut has_progress = false;
            for r in e.cards.iter().filter(|r| CARD_KINDS.contains(&r.card)) {
                write_state(conn, id, r.card, &r.to_state(), r.due_at)?;
                has_progress = true;
            }
            if has_progress {
                result.with_progress += 1;
            }
        }
        Ok(())
    })();
    match res {
        Ok(()) => {
            conn.execute_batch("COMMIT")?;
            Ok(result)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 内存库 + 一个小的内存词库（测试里用到的词都在这里）
    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init_schema(&c).unwrap();
        attach_ecdict(&c, ":memory:").unwrap();
        c.execute(ECDICT_SCHEMA, []).unwrap();
        c.execute(PRESET_SCHEMA, []).unwrap();
        let words = [
            ("apple", "'æpl", "n. 苹果, 家伙\n[医] 苹果", 2695),
            ("apply", "ə'plai", "vt. 申请, 应用", 800),
            ("ample", "'æmpl", "a. 充足的", 9000),
            ("banana", "", "n. 香蕉", 5000),
            ("cat", "kæt", "n. 猫", 1775),
            ("dog", "dɔg", "n. 狗", 900),
            ("hello", "", "int. 喂", 1500),
            ("run", "rʌn", "vi. 跑\nn. 跑步", 202),
        ];
        for (w, ph, tr, rank) in words {
            c.execute(
                "INSERT INTO ecdict.ecdict (word, phonetic, translation, rank) VALUES (?1, ?2, ?3, ?4)",
                params![w, ph, tr, rank],
            )
            .unwrap();
        }
        // 其他测试里随手用的词：释义随便填
        for w in ["a", "b", "c", "d", "x", "dueA", "dueB", "later", "new1"] {
            c.execute(
                "INSERT INTO ecdict.ecdict (word, translation) VALUES (?1, '测试')",
                [w],
            )
            .unwrap();
        }
        c
    }

    #[test]
    fn import_with_new_book_keeps_the_right_word_ids() {
        // 之前的 bug：新建单词本会改 last_insert_rowid，第一个新词的内容写到了别的词上
        let c = mem();
        let cat = add_word(&c, "cat", "", "").unwrap();
        let entries = [crate::transfer::Entry {
            word: "dog".into(),
            note: "汪".into(),
            ..Default::default()
        }];
        let res = import_entries(&c, &entries, 100, Some("新单词本")).unwrap();
        let dog = get_word(&c, res.added_ids[0]).unwrap().unwrap();
        assert_eq!((dog.word.as_str(), dog.note.as_str()), ("dog", "汪"));
        assert_eq!(dog.books.len(), 1);
        let cat = get_word(&c, cat.id).unwrap().unwrap();
        assert!(cat.note.is_empty() && cat.books.is_empty());
    }

    #[test]
    fn presets_list_and_import_by_frequency() {
        let c = mem();
        for w in ["apple", "run", "cat", "ample"] {
            c.execute(
                "INSERT INTO ecdict.preset_word (preset, word) VALUES ('cet4', ?1)",
                [w],
            )
            .unwrap();
        }
        c.execute("INSERT INTO ecdict.preset_word VALUES ('gre', 'ample')", [])
            .unwrap();
        // cat 已经有了
        let cat = add_word(&c, "Cat", "", "").unwrap();
        let p = list_presets(&c).unwrap();
        assert_eq!(
            p,
            vec![
                Preset {
                    preset: "cet4".into(),
                    total: 4,
                    owned: 1
                },
                Preset {
                    preset: "gre".into(),
                    total: 1,
                    owned: 0
                },
            ]
        );

        let res = import_preset(&c, "cet4", "四级", 100).unwrap();
        assert_eq!((res.added, res.skipped), (3, 1));
        // 按词频添加：run(202) apple(2695) ample(9000)
        let order: Vec<String> = res
            .added_ids
            .iter()
            .map(|&id| get_word(&c, id).unwrap().unwrap().word)
            .collect();
        assert_eq!(order, ["run", "apple", "ample"]);
        let book = list_books(&c).unwrap();
        assert_eq!(book.len(), 1);
        assert_eq!((book[0].name.as_str(), book[0].words), ("四级", 4));
        // 已有的 cat 也加进了单词本，内容不变
        let cat2 = get_word(&c, cat.id).unwrap().unwrap();
        assert_eq!(cat2.books.len(), 1);
        assert_eq!(cat2.created_at, cat.created_at);
        assert_eq!(list_presets(&c).unwrap()[0].owned, 4);

        // 再导入一次：都已经有了，单词本不重复建
        let res = import_preset(&c, "cet4", "四级", 200).unwrap();
        assert_eq!((res.added, res.skipped), (0, 4));
        assert_eq!(list_books(&c).unwrap().len(), 1);
        // 没有的预设什么都不做
        assert_eq!(import_preset(&c, "nope", "x", 300).unwrap().added, 0);
    }

    #[test]
    fn review_histories_groups_cards_and_skips_incomplete() {
        let c = mem();
        let a = add_word(&c, "apple", "", "").unwrap();
        let b = add_word(&c, "cat", "", "").unwrap();
        // apple 卡 0：两次复习，进度里也是 2 次
        save_review(&c, a.id, 0, &state(1), 100, 3, 10).unwrap();
        save_review(
            &c,
            a.id,
            0,
            &SrsState {
                reps: 2,
                ..state(3)
            },
            200,
            1,
            20,
        )
        .unwrap();
        // apple 卡 1：一次
        save_review(&c, a.id, 1, &state(1), 100, 4, 15).unwrap();
        // cat：进度说复习过 5 次，记录只有 1 条（导入的），跳过
        save_review(
            &c,
            b.id,
            0,
            &SrsState {
                reps: 5,
                ..state(3)
            },
            100,
            3,
            30,
        )
        .unwrap();
        let h = review_histories(&c).unwrap();
        assert_eq!(
            h,
            vec![
                vec![(10, Rating::Good), (20, Rating::Again)],
                vec![(15, Rating::Easy)],
            ]
        );
    }

    fn state(interval_days: i64) -> SrsState {
        SrsState {
            phase: if interval_days > 0 {
                Phase::Review
            } else {
                Phase::Learning
            },
            step: 0,
            reps: 1,
            lapses: 0,
            stability: interval_days.max(1) as f64,
            difficulty: 5.0,
            interval_days,
            last_review: 0,
        }
    }

    #[test]
    fn init_schema_is_idempotent() {
        let c = mem();
        init_schema(&c).unwrap();
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
        assert_eq!(
            MIGRATIONS.len() as i64,
            SCHEMA_VERSION - 1,
            "每升一版都要有迁移"
        );
    }

    #[test]
    fn upgrades_v1_database_from_v0_1_0() {
        // 模拟 v0.1.0 的库：没有 mastered_at，版本号 1
        let c = mem();
        let w = add_word(&c, "apple", "", "").unwrap();
        c.execute_batch("ALTER TABLE words DROP COLUMN mastered_at; PRAGMA user_version = 1;")
            .unwrap();
        init_schema(&c).unwrap();
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
        let w = get_word(&c, w.id).unwrap().unwrap();
        assert_eq!((w.word.as_str(), w.mastered_at), ("apple", None));
    }

    #[test]
    fn add_list_delete() {
        let c = mem();
        let a = add_word(&c, "  apple ", "n.", "苹果").unwrap();
        assert_eq!(a.word, "apple");
        assert_eq!(a.pos, "n.");
        assert_eq!(a.audio_file, None);
        assert!(a.cards.is_empty());
        add_word(&c, "run", "", "").unwrap();
        assert_eq!(list_words(&c).unwrap().len(), 2);

        save_review(&c, a.id, 0, &state(2), 100, 3, 50).unwrap();
        let deleted = delete_word(&c, a.id).unwrap().unwrap();
        assert_eq!(deleted.word, "apple");
        assert_eq!(list_words(&c).unwrap().len(), 1);
        assert_eq!(delete_word(&c, a.id).unwrap(), None);
        let logs: i64 = c
            .query_row("SELECT COUNT(*) FROM review_log", [], |r| r.get(0))
            .unwrap();
        let states: i64 = c
            .query_row("SELECT COUNT(*) FROM review_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!((logs, states), (0, 0));
    }

    #[test]
    fn rejects_empty_duplicate_and_unknown() {
        let c = mem();
        assert_eq!(add_word(&c, "   ", "", ""), Err(WordError::Empty));
        add_word(&c, "Apple", "", "").unwrap();
        assert_eq!(add_word(&c, "apple", "", ""), Err(WordError::Duplicate));
        match add_word(&c, "aple", "", "") {
            Err(WordError::NotInDict { word, suggestions }) => {
                assert_eq!(word, "aple");
                // 编辑距离小的在前，一样时常用的在前
                assert_eq!(suggestions, vec!["apple", "ample", "apply"]);
            }
            other => panic!("应该提示词库里没有：{other:?}"),
        }
        assert!(suggest(&c, "zzz", 5).unwrap().is_empty());
    }

    #[test]
    fn word_content_comes_from_dict() {
        let c = mem();
        let w = add_word(&c, "Apple", "", "").unwrap();
        assert_eq!(
            (w.pos.as_str(), w.meaning.as_str(), w.phonetic.as_str()),
            ("n.", "n. 苹果；家伙", "ˈæpl")
        );
        assert_eq!((w.example.as_str(), w.customized), ("", false));
        assert_eq!(w.meaning_en, "", "词库里没有英文释义");
        c.execute(
            "UPDATE ecdict.ecdict SET definition = 'n fruit with red or yellow skin' WHERE word = 'apple'",
            [],
        )
        .unwrap();
        let w = get_word(&c, w.id).unwrap().unwrap();
        assert_eq!(w.meaning_en, "n. fruit with red or yellow skin");
        let e = dict_entry(&c, " APPLE ").unwrap().unwrap();
        assert_eq!(e.word, "apple");
        assert_eq!(dict_entry(&c, "aple").unwrap(), None);
    }

    fn fields(word: &str, meaning: &str, example: &str) -> WordFields {
        WordFields {
            word: word.into(),
            pos: "n.".into(),
            note: " 记住 ".into(),
            meaning: meaning.into(),
            meaning_en: String::new(),
            example: example.into(),
            example_zh: "例句翻译".into(),
        }
    }

    #[test]
    fn english_meaning_can_be_edited_and_reset() {
        let c = mem();
        c.execute(
            "UPDATE ecdict.ecdict SET definition = 'n feline mammal' WHERE word = 'cat'",
            [],
        )
        .unwrap();
        let w = add_word(&c, "cat", "", "").unwrap();
        assert_eq!(w.meaning_en, "n. feline mammal");

        // 和词库一样：不算改过
        let mut f = fields("cat", "n. 猫", "");
        f.meaning_en = " n. feline mammal ".into();
        let (_, after) = update_word(&c, w.id, &f).unwrap();
        assert!(!after.customized);

        f.meaning_en = "n. a small pet".into();
        let (_, after) = update_word(&c, w.id, &f).unwrap();
        assert_eq!(
            (
                after.meaning_en.as_str(),
                after.meaning.as_str(),
                after.customized
            ),
            ("n. a small pet", "n. 猫", true)
        );
        let stored: Option<String> = c
            .query_row("SELECT meaning_en FROM words WHERE id = ?1", [w.id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(stored.as_deref(), Some("n. a small pet"));

        let after = reset_custom(&c, w.id).unwrap();
        assert_eq!(
            (after.meaning_en.as_str(), after.customized),
            ("n. feline mammal", false)
        );

        // 词库里没有英文释义的词也能自己写
        let d = add_word(&c, "dog", "", "").unwrap();
        assert_eq!(d.meaning_en, "");
        let mut f = fields("dog", "n. 狗", "");
        f.meaning_en = "n. a loyal pet".into();
        let (_, after) = update_word(&c, d.id, &f).unwrap();
        assert_eq!(after.meaning_en, "n. a loyal pet");
    }

    #[test]
    fn update_word_changes_fields_and_keeps_progress() {
        let c = mem();
        let w = add_word(&c, "cat", "", "").unwrap();
        add_word(&c, "banana", "", "").unwrap();
        save_review(&c, w.id, 0, &state(5), 999, 3, 0).unwrap();

        // 没动词性 / 释义：不算改过；例句、备注照存
        let (before, after) = update_word(&c, w.id, &fields(" Cat ", "n. 猫", " A cat. ")).unwrap();
        assert_eq!(before.word, "cat");
        assert_eq!(
            (
                after.word.as_str(),
                after.note.as_str(),
                after.example.as_str()
            ),
            ("Cat", "记住", "A cat.")
        );
        assert_eq!(after.example_zh, "例句翻译");
        assert!(!after.customized);
        assert_eq!(card0(&after), (Some(999), Some(state(5))));

        // 改了释义：算用户的，词库不受影响
        let (_, after) = update_word(&c, w.id, &fields("cat", "我的释义", "")).unwrap();
        assert_eq!(
            (after.meaning.as_str(), after.customized),
            ("我的释义", true)
        );
        let custom: (Option<String>, Option<String>) = c
            .query_row(
                "SELECT pos, meaning FROM words WHERE id = ?1",
                [w.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(custom, (None, Some("我的释义".into())));
        let after = reset_custom(&c, w.id).unwrap();
        assert_eq!((after.meaning.as_str(), after.customized), ("n. 猫", false));
        assert_eq!(after.note, "记住", "恢复只管词性和释义");

        // 改拼写：新词也得在词库里；没改过的释义换成新词的，改过的保留
        assert!(matches!(
            update_word(&c, w.id, &fields("caat", "n. 猫", "")),
            Err(WordError::NotInDict { .. })
        ));
        let (_, after) = update_word(&c, w.id, &fields("dog", "n. 猫", "")).unwrap();
        assert_eq!(
            (after.word.as_str(), after.meaning.as_str()),
            ("dog", "n. 狗")
        );
        update_word(&c, w.id, &fields("dog", "我的狗", "")).unwrap();
        let (_, after) = update_word(&c, w.id, &fields("run", "我的狗", "")).unwrap();
        // 词性没改过，跟着新词走
        assert_eq!(
            (after.meaning.as_str(), after.pos.as_str()),
            ("我的狗", "v. n.")
        );

        assert_eq!(
            update_word(&c, w.id, &fields("BANANA", "", "")),
            Err(WordError::Duplicate)
        );
        assert_eq!(
            update_word(&c, w.id, &fields("  ", "", "")),
            Err(WordError::Empty)
        );
        assert_eq!(
            update_word(&c, 12345, &fields("x", "", "")),
            Err(WordError::NotFound)
        );
        assert!(reset_custom(&c, 999).is_err());
    }

    #[test]
    fn reset_progress_makes_word_new_again() {
        let c = mem();
        let w = add_word(&c, "cat", "", "备注").unwrap();
        save_review(&c, w.id, 0, &state(5), 999, 3, 100).unwrap();
        set_flags(&c, w.id, None, Some(true)).unwrap();

        let after = reset_progress(&c, w.id).unwrap();
        assert!(after.cards.is_empty());
        assert_eq!((after.note.as_str(), after.flagged), ("备注", true));
        let logs: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM review_log WHERE word_id = ?1",
                [w.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(logs, 1, "复习记录保留");
        // 变回新词，会出现在复习队列的新词里
        let q = review_queue(&c, 200, 0, None, &[0], None).unwrap();
        assert_eq!(q.iter().map(|x| x.word.id).collect::<Vec<_>>(), vec![w.id]);

        assert_eq!(reset_progress(&c, 9999), Err(WordError::NotFound));
    }

    #[test]
    fn delete_drops_user_content_but_keeps_audio() {
        let c = mem();
        let w = add_word(&c, "cat", "", "备注").unwrap();
        update_word(&c, w.id, &fields("cat", "我的释义", "My cat.")).unwrap();
        let id = audio_row(&c, "cat").unwrap();
        set_audio_file(&c, "CAT", Some(&format!("{id}.mp3"))).unwrap();
        delete_word(&c, w.id).unwrap();

        let again = add_word(&c, "Cat", "", "").unwrap();
        assert_eq!(
            (
                again.meaning.as_str(),
                again.example.as_str(),
                again.note.as_str()
            ),
            ("n. 猫", "", "")
        );
        assert_eq!(again.audio_file, Some(format!("{id}.mp3")));
        assert!(!again.customized);
    }

    #[test]
    fn audio_cache_states() {
        let c = mem();
        assert_eq!(audio_entry(&c, "cat").unwrap(), None, "还没查过");
        let id = audio_row(&c, "cat").unwrap();
        assert_eq!(audio_row(&c, "Cat").unwrap(), id);
        assert_eq!(
            audio_entry(&c, "cat").unwrap(),
            Some(None),
            "查过、没有真人发音"
        );
        set_audio_file(&c, "cat", Some("1.mp3")).unwrap();
        assert_eq!(audio_entry(&c, "CAT").unwrap(), Some(Some("1.mp3".into())));
        forget_audio(&c, "cat").unwrap();
        assert_eq!(audio_entry(&c, "cat").unwrap(), None);
    }

    #[test]
    fn save_review_upserts_and_logs() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        save_review(&c, w.id, 0, &state(2), 1000, 3, 10).unwrap();
        save_review(&c, w.id, 0, &state(5), 2000, 3, 20).unwrap();
        let got = get_word(&c, w.id).unwrap().unwrap();
        assert_eq!(card0(&got), (Some(2000), Some(state(5))));
        let logs: i64 = c
            .query_row("SELECT COUNT(*) FROM review_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(logs, 2);
    }

    #[test]
    fn queue_has_due_first_then_new() {
        let c = mem();
        add_word(&c, "new1", "", "").unwrap();
        let later = add_word(&c, "later", "", "").unwrap();
        let due_b = add_word(&c, "dueB", "", "").unwrap();
        let due_a = add_word(&c, "dueA", "", "").unwrap();
        save_review(&c, later.id, 0, &state(9), 900, 3, 0).unwrap();
        save_review(&c, due_b.id, 0, &state(1), 200, 3, 0).unwrap();
        save_review(&c, due_a.id, 0, &state(1), 100, 3, 0).unwrap();

        let q: Vec<String> = review_queue(&c, 200, 500, None, &[0], None)
            .unwrap()
            .into_iter()
            .map(|i| i.word.word)
            .collect();
        assert_eq!(q, vec!["dueA", "dueB", "new1"]);
        assert_eq!(
            review_queue(&c, 200, 1000, None, &[0], None).unwrap().len(),
            4
        );
    }

    fn names(items: Vec<QueueItem>) -> Vec<String> {
        items.into_iter().map(|i| i.word.word).collect()
    }

    /// 看英文想中文那张卡的 (到期时间, 状态)
    fn card0(w: &Word) -> (Option<i64>, Option<SrsState>) {
        match w.card(0) {
            Some(c) => (Some(c.due_at), Some(c.srs)),
            None => (None, None),
        }
    }

    #[test]
    fn undo_restores_previous_state_and_drops_log() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        let logs = |c: &Connection| -> i64 {
            c.query_row("SELECT COUNT(*) FROM review_log", [], |r| r.get(0))
                .unwrap()
        };
        // 新词评一次分，再撤销：回到新词，日志清空
        save_review(&c, w.id, 0, &state(0), 1600, 3, 1000).unwrap();
        let back = undo_review(&c, w.id, 0, None).unwrap();
        assert_eq!((card0(&back), logs(&c)), ((None, None), 0));

        // 连评两次，撤销第二次：回到第一次之后的状态，只剩一条日志
        save_review(&c, w.id, 0, &state(2), 5000, 3, 1000).unwrap();
        save_review(&c, w.id, 0, &state(6), 9000, 4, 2000).unwrap();
        let back = undo_review(&c, w.id, 0, Some((&state(2), 5000))).unwrap();
        assert_eq!((card0(&back), logs(&c)), ((Some(5000), Some(state(2))), 1));
        let left: i64 = c
            .query_row("SELECT reviewed_at FROM review_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1000);

        // 没有可撤销的记录时报错，状态不变
        undo_review(&c, w.id, 0, None).unwrap();
        assert!(undo_review(&c, w.id, 0, None).is_err());
    }

    #[test]
    fn mastered_at_is_set_once_and_cleared_by_undo_or_reset() {
        let c = mem();
        let w = add_word(&c, "cat", "", "").unwrap();
        let at = |c: &Connection| get_word(c, w.id).unwrap().unwrap().mastered_at;
        // 间隔不到 21 天：还没掌握
        save_review(&c, w.id, 0, &state(10), 5000, 3, 1000).unwrap();
        assert!(!mark_mastered(&c, w.id, &[0], 1000).unwrap());
        // 到 21 天：掌握，记下时间
        save_review(&c, w.id, 0, &state(25), 9000, 3, 2000).unwrap();
        assert!(mark_mastered(&c, w.id, &[0], 2000).unwrap());
        assert_eq!(at(&c), Some(2000));
        // 只看选了的复习方式：多选一种还没学过的就不算
        assert!(!mark_mastered(&c, 9999, &[0], 2000).unwrap());
        // 已经掌握过的不再改时间，忘了也保留
        save_review(&c, w.id, 0, &state(0), 9500, 1, 3000).unwrap();
        save_review(&c, w.id, 0, &state(30), 9900, 3, 4000).unwrap();
        assert!(!mark_mastered(&c, w.id, &[0], 4000).unwrap());
        assert_eq!(at(&c), Some(2000));
        // 撤销不是让它掌握的那次评分：掌握时间不变
        undo_review(&c, w.id, 0, Some((&state(0), 9500))).unwrap();
        assert_eq!(at(&c), Some(2000));
        // 撤销让它掌握的那次：清掉
        undo_review(&c, w.id, 0, Some((&state(0), 9500))).unwrap();
        undo_review(&c, w.id, 0, Some((&state(10), 5000))).unwrap();
        assert_eq!(at(&c), None);
        // 重置进度也清掉
        save_review(&c, w.id, 0, &state(25), 9000, 3, 6000).unwrap();
        assert!(mark_mastered(&c, w.id, &[0], 6000).unwrap());
        assert_eq!(reset_progress(&c, w.id).unwrap().mastered_at, None);
        // 选了两种复习方式、只学过一种：不算掌握
        save_review(&c, w.id, 0, &state(25), 9000, 3, 7000).unwrap();
        assert!(!mark_mastered(&c, w.id, &[0, 1], 7000).unwrap());
    }

    fn items(q: Vec<QueueItem>) -> Vec<(String, u8)> {
        q.into_iter().map(|i| (i.word.word, i.card)).collect()
    }

    fn item(w: &str, card: u8) -> (String, u8) {
        (w.to_string(), card)
    }

    #[test]
    fn queue_gives_each_word_one_card_per_day() {
        let c = mem();
        let a = add_word(&c, "a", "", "").unwrap();
        add_word(&c, "b", "", "").unwrap();
        let both = [0, 1];
        // 都没学过：每个词先出第一种卡
        assert_eq!(
            items(review_queue(&c, 200, 500, None, &both, None).unwrap()),
            vec![item("a", 0), item("b", 0)]
        );
        // 只选了「看中文想英文」：新卡就是这种
        assert_eq!(
            items(review_queue(&c, 200, 500, None, &[1], None).unwrap()),
            vec![item("a", 1), item("b", 1)]
        );

        // 今天学了 a 的第 0 张（还在学习步骤）：a 只出这张，不出第 1 张新卡
        save_review(&c, a.id, 0, &state(0), 1600, 3, 1000).unwrap();
        assert_eq!(
            items(review_queue(&c, 1000, 5000, None, &both, None).unwrap()),
            vec![item("a", 0), item("b", 0)]
        );
        // 第二天：第 0 张已毕业、还没到期，a 出第 1 张新卡
        save_review(&c, a.id, 0, &state(5), 9 * DAY, 3, 1100).unwrap();
        assert_eq!(
            items(review_queue(&c, DAY, 2 * DAY, None, &both, None).unwrap()),
            vec![item("a", 1), item("b", 0)]
        );
        // 两张都在复习阶段、都到期：只出最早到期的一张
        save_review(&c, a.id, 1, &state(3), 8 * DAY, 3, DAY + 10).unwrap();
        assert_eq!(
            items(review_queue(&c, 10 * DAY, 11 * DAY, Some(0), &both, None).unwrap()),
            vec![item("a", 1)]
        );
        // 今天已经复习过 a 的某张卡：其他到期的复习卡留到以后
        save_review(&c, a.id, 1, &state(4), 14 * DAY, 3, 10 * DAY + 5).unwrap();
        assert!(
            review_queue(&c, 10 * DAY, 11 * DAY, Some(0), &both, None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn new_limit_counts_cards() {
        let c = mem();
        let a = add_word(&c, "a", "", "").unwrap();
        add_word(&c, "b", "", "").unwrap();
        add_word(&c, "c", "", "").unwrap();
        // 昨天学了 a 的第 0 张，今天又学了 a 的第 1 张：今天的新卡算 1 张
        save_review(&c, a.id, 0, &state(5), 9 * DAY, 3, DAY - 10).unwrap();
        save_review(&c, a.id, 1, &state(0), DAY + 700, 3, DAY + 100).unwrap();
        assert_eq!(new_learned_since(&c, DAY).unwrap(), 1);
        assert_eq!(
            items(review_queue(&c, DAY, 2 * DAY, Some(2), &[0, 1], None).unwrap()),
            vec![item("a", 1), item("b", 0)]
        );
    }

    #[test]
    fn word_status_looks_at_chosen_kinds() {
        let c = mem();
        let a = add_word(&c, "a", "", "").unwrap();
        save_review(&c, a.id, 0, &state(30), 99 * DAY, 3, 0).unwrap();
        let w = get_word(&c, a.id).unwrap().unwrap();
        assert_eq!(word_status(&w, &[0]), WordStatus::Mastered);
        // 多选了一种还没学的：不算已掌握
        assert_eq!(word_status(&w, &[0, 2]), WordStatus::Young);
        assert_eq!(word_status(&w, &[2]), WordStatus::New);
        save_review(&c, a.id, 2, &state(0), 99 * DAY, 1, 10).unwrap();
        let w = get_word(&c, a.id).unwrap().unwrap();
        assert_eq!(word_status(&w, &[0, 2]), WordStatus::Learning);
        // 统计也只看选了的卡
        let s = stats(&c, 0, 0, &[0, 2]).unwrap();
        assert_eq!((s.learning, s.forecast.iter().sum::<i64>()), (1, 0));
        let s = stats(&c, 98 * DAY, 0, &[0]).unwrap();
        assert_eq!((s.mastered, s.forecast[1]), (1, 1));
    }

    #[test]
    fn undo_only_touches_one_card() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        save_review(&c, w.id, 0, &state(2), 5000, 3, 1000).unwrap();
        save_review(&c, w.id, 1, &state(0), 1600, 1, 1100).unwrap();
        let back = undo_review(&c, w.id, 0, None).unwrap();
        assert_eq!(card0(&back), (None, None));
        assert_eq!(
            back.card(1).map(|c| c.due_at),
            Some(1600),
            "另一张卡不受影响"
        );
        let left: i64 = c
            .query_row("SELECT card FROM review_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1);
    }

    fn book_names(w: &Word) -> Vec<&str> {
        w.books.iter().map(|b| b.name.as_str()).collect()
    }

    #[test]
    fn books_can_be_created_renamed_and_deleted() {
        let c = mem();
        let fruit = create_book(&c, "  水果 ", 10).unwrap();
        assert_eq!(fruit.name, "水果");
        assert_eq!(
            create_book(&c, "水果", 11).unwrap_err(),
            WordError::BookDuplicate("水果".into())
        );
        assert_eq!(
            create_book(&c, " ，", 11).unwrap_err(),
            WordError::BookEmpty
        );
        assert_eq!(normalize_book("a,b；c"), Some("a b c".into()));
        assert_eq!(
            normalize_book(&"长".repeat(30)).unwrap().chars().count(),
            BOOK_MAX_CHARS
        );
        let cet = create_book(&c, "cet4", 12).unwrap();
        // 只改大小写可以；和别的重名不行
        assert_eq!(rename_book(&c, cet.id, "CET4").unwrap().name, "CET4");
        assert!(matches!(
            rename_book(&c, cet.id, "水果"),
            Err(WordError::BookDuplicate(_))
        ));

        let apple = add_word(&c, "apple", "", "").unwrap();
        set_books(&c, apple.id, &[fruit.id, cet.id, 999]).unwrap();
        let apple = get_word(&c, apple.id).unwrap().unwrap();
        assert_eq!(book_names(&apple), vec!["水果", "CET4"]);
        let books = list_books(&c).unwrap();
        assert_eq!(
            books
                .iter()
                .map(|b| (b.name.as_str(), b.words))
                .collect::<Vec<_>>(),
            vec![("水果", 1), ("CET4", 1)]
        );

        // 删单词本：单词和进度留着，只是不在这个单词本里了
        save_review(&c, apple.id, 0, &state(3), 9999, 3, 100).unwrap();
        delete_book(&c, fruit.id).unwrap();
        let apple = get_word(&c, apple.id).unwrap().unwrap();
        assert_eq!(book_names(&apple), vec!["CET4"]);
        assert_eq!(apple.cards.len(), 1);
        assert_eq!(
            delete_book(&c, fruit.id).unwrap_err(),
            WordError::BookNotFound
        );

        // 删单词：单词本留着（变空）
        delete_word(&c, apple.id).unwrap();
        assert_eq!(list_books(&c).unwrap()[0].words, 0);
    }

    #[test]
    fn add_word_to_book_creates_or_reuses_word() {
        let c = mem();
        let pets = create_book(&c, "宠物", 0).unwrap();
        let cat = add_word(&c, "cat", "", "").unwrap();
        let (w, created) = add_word_to_book(&c, pets.id, " CAT ").unwrap();
        assert_eq!((w.id, created), (cat.id, false));
        let (w, created) = add_word_to_book(&c, pets.id, "dog").unwrap();
        assert!(created);
        assert_eq!(book_names(&w), vec!["宠物"]);
        assert!(matches!(
            add_word_to_book(&c, pets.id, "doggo"),
            Err(WordError::NotInDict { .. })
        ));
        assert_eq!(
            add_word_to_book(&c, 999, "cat").unwrap_err(),
            WordError::BookNotFound
        );
        assert_eq!(list_books(&c).unwrap()[0].words, 2);
    }

    #[test]
    fn queue_scope_by_book() {
        let c = mem();
        let fruit = create_book(&c, "水果", 0).unwrap();
        add_word_to_book(&c, fruit.id, "apple").unwrap();
        add_word_to_book(&c, fruit.id, "banana").unwrap();
        add_word(&c, "cat", "", "").unwrap();
        let q = |scope| names(review_queue(&c, 200, 500, None, &[0], scope).unwrap());
        assert_eq!(q(None), vec!["apple", "banana", "cat"]);
        assert_eq!(q(Some(fruit.id)), vec!["apple", "banana"]);
        assert_eq!(q(Some(SCOPE_NO_BOOK)), vec!["cat"]);
        assert!(q(Some(999)).is_empty());
    }

    #[test]
    fn import_adds_books_to_new_and_existing_words() {
        let c = mem();
        let cat = add_word(&c, "cat", "", "").unwrap();
        create_book(&c, "动物", 0).unwrap();
        let entries = vec![
            crate::transfer::Entry {
                word: "CAT".into(),
                books: vec!["动物".into()],
                ..Default::default()
            },
            crate::transfer::Entry {
                word: "dog".into(),
                books: vec!["动物".into(), "宠物".into()],
                ..Default::default()
            },
        ];
        let r = import_entries(&c, &entries, 1000, Some("第一课")).unwrap();
        assert_eq!((r.added, r.skipped), (1, 1));
        let cat = get_word(&c, cat.id).unwrap().unwrap();
        assert_eq!(book_names(&cat), vec!["动物", "第一课"]);
        let dog = get_word(&c, r.added_ids[0]).unwrap().unwrap();
        assert_eq!(book_names(&dog), vec!["动物", "第一课", "宠物"]);
        // 没有的单词本自动建，已有的不重复建
        assert_eq!(list_books(&c).unwrap().len(), 3);
    }

    #[test]
    fn suspended_words_leave_queue_and_stats() {
        let c = mem();
        let a = add_word(&c, "a", "", "").unwrap();
        let b = add_word(&c, "b", "", "").unwrap();
        save_review(&c, b.id, 0, &state(1), 500, 3, 100).unwrap();
        assert_eq!(
            names(review_queue(&c, 200, 1000, None, &[0], None).unwrap()),
            vec!["b", "a"]
        );

        // 暂停：两个都不进队列，统计里单独计数，未来到期也不算
        let a2 = set_flags(&c, a.id, Some(true), None).unwrap();
        assert!(a2.suspended && !a2.flagged);
        set_flags(&c, b.id, Some(true), Some(true)).unwrap();
        assert!(
            review_queue(&c, 200, 1000, None, &[0], None)
                .unwrap()
                .is_empty()
        );
        let s = stats(&c, 1000, 0, &[0]).unwrap();
        assert_eq!((s.total, s.suspended, s.new_words, s.young), (2, 2, 0, 0));
        assert_eq!(s.forecast.iter().sum::<i64>(), 0);

        // 只改星标不影响暂停；恢复后回到队列，进度还在
        let b2 = set_flags(&c, b.id, None, Some(false)).unwrap();
        assert!(b2.suspended && !b2.flagged);
        let b3 = set_flags(&c, b.id, Some(false), None).unwrap();
        assert_eq!(card0(&b3).1, Some(state(1)));
        assert_eq!(
            names(review_queue(&c, 200, 1000, None, &[0], None).unwrap()),
            vec!["b"]
        );
        assert!(set_flags(&c, 999, Some(true), None).is_err());
    }

    #[test]
    fn queue_respects_daily_new_limit() {
        let c = mem();
        for w in ["a", "b", "c", "d"] {
            add_word(&c, w, "", "").unwrap();
        }
        // 上限 2：只放前两个新词
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(2), &[0], None).unwrap()),
            vec!["a", "b"]
        );
        // 今天学了 a（a 变成 10 分钟后到期的复习词），新词名额还剩 1
        save_review(&c, 1, 0, &state(0), 1600, 1, 1000).unwrap();
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(2), &[0], None).unwrap()),
            vec!["a", "b"]
        );
        // 昨天学的不占今天的名额
        save_review(&c, 2, 0, &state(1), 9999, 3, 500).unwrap();
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(2), &[0], None).unwrap()),
            vec!["a", "c"]
        );
        // 上限 0：不出新词；不限：全部新词
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(0), &[0], None).unwrap()),
            vec!["a"]
        );
        assert_eq!(
            names(review_queue(&c, 1000, 5000, None, &[0], None).unwrap()),
            vec!["a", "c", "d"]
        );
    }

    #[test]
    fn stats_counts_by_local_day() {
        let c = mem();
        for w in ["a", "b", "c", "d"] {
            add_word(&c, w, "", "").unwrap();
        }
        // 东八区。本地 第 100 天 08:00 = UTC 第 100 天 00:00
        let off = 8 * 3600;
        let today0 = 100 * DAY - off; // 本地今天零点
        let now = today0 + 12 * 3600;
        // 前天、昨天、今天各复习过；a 已掌握，b 学习中且明天到期，c 今天第一次学
        save_review(
            &c,
            1,
            0,
            &state(30),
            now + 30 * DAY,
            3,
            today0 - 2 * DAY + 60,
        )
        .unwrap();
        save_review(&c, 2, 0, &state(1), today0 - 1, 3, today0 - DAY + 60).unwrap();
        save_review(&c, 2, 0, &state(2), today0 + DAY + 5, 3, today0 + 60).unwrap();
        save_review(&c, 3, 0, &state(0), now + 600, 1, now - 60).unwrap();

        let s = stats(&c, now, off, &[0]).unwrap();
        // c 选了重来，还在学习步骤里；b 已进入复习
        assert_eq!(
            (s.total, s.new_words, s.learning, s.young, s.mastered),
            (4, 1, 1, 1, 1)
        );
        assert_eq!((s.today_reviews, s.today_again, s.today_new), (2, 1, 1));
        assert_eq!((s.total_reviews, s.streak), (4, 3));
        assert_eq!(s.history.len(), 30);
        assert_eq!(&s.history[27..], &[1, 1, 2]);
        assert_eq!(s.forecast, vec![1, 1, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn streak_counts_from_yesterday_and_breaks_on_gap() {
        let c = mem();
        add_word(&c, "a", "", "").unwrap();
        let now = 50 * DAY + 3600;
        // 昨天、前天复习过，今天还没有；四天前也有但中间断了
        for d in [1, 2, 4] {
            save_review(&c, 1, 0, &state(1), now + DAY, 3, now - d * DAY).unwrap();
        }
        assert_eq!(stats(&c, now, 0, &[0]).unwrap().streak, 2);
    }

    #[test]
    fn import_uses_dict_and_skips_unknown_words() {
        use crate::transfer::Entry;
        let c = mem();
        let entries = vec![
            Entry {
                word: "cat".into(),
                meaning: "猫咪".into(),
                example: "A cat.".into(),
                note: "备注".into(),
                ..Default::default()
            },
            Entry {
                word: "Dog".into(),
                meaning: "n. 狗".into(),
                ..Default::default()
            },
            Entry {
                word: "caat".into(),
                ..Default::default()
            },
        ];
        let r = import_entries(&c, &entries, 1000, None).unwrap();
        assert_eq!(
            (r.added, r.not_found.clone()),
            (2, vec!["caat".to_string()])
        );
        let cat = get_word(&c, r.added_ids[0]).unwrap().unwrap();
        assert_eq!(
            (
                cat.meaning.as_str(),
                cat.example.as_str(),
                cat.note.as_str(),
                cat.customized
            ),
            ("猫咪", "A cat.", "备注", true)
        );
        let dog = get_word(&c, r.added_ids[1]).unwrap().unwrap();
        assert!(!dog.customized, "和词库一样的不算改过");
    }

    #[test]
    fn import_skips_existing_and_restores_progress() {
        use crate::transfer::{Entry, ReviewBackup};
        let c = mem();
        add_word(&c, "Apple", "", "").unwrap();
        let entries = vec![
            Entry {
                word: "apple".into(),
                meaning: "不应覆盖".into(),
                ..Default::default()
            },
            Entry {
                word: "cat".into(),
                meaning: "猫".into(),
                created_at: Some(42),
                cards: vec![ReviewBackup {
                    due_at: 777,
                    reps: 3,
                    phase: 2,
                    stability: 8.5,
                    difficulty: 4.0,
                    interval_days: 8,
                    last_review: 100,
                    ..Default::default()
                }],
                ..Default::default()
            },
            Entry {
                word: "dog".into(),
                ..Default::default()
            },
        ];
        let r = import_entries(&c, &entries, 1000, None).unwrap();
        assert_eq!((r.added, r.skipped, r.with_progress), (2, 1, 1));
        assert_eq!(r.added_ids.len(), 2);

        let cat = get_word(&c, r.added_ids[0]).unwrap().unwrap();
        assert_eq!(
            (cat.word.as_str(), cat.meaning.as_str(), cat.created_at),
            ("cat", "猫", 42)
        );
        assert_eq!(card0(&cat).0, Some(777));
        let st = card0(&cat).1.unwrap();
        assert_eq!(
            (
                st.interval_days,
                st.stability,
                st.difficulty,
                st.last_review
            ),
            (8, 8.5, 4.0, 100)
        );
        assert_eq!(st.phase, Phase::Review);
        let dog = get_word(&c, r.added_ids[1]).unwrap().unwrap();
        assert_eq!((dog.created_at, dog.cards.is_empty()), (1000, true));
        let apple = list_words(&c)
            .unwrap()
            .into_iter()
            .find(|w| w.word == "Apple")
            .unwrap();
        assert_eq!(
            (apple.meaning.as_str(), apple.customized),
            ("n. 苹果；家伙", false)
        );
    }
}
