//! 单词与复习数据的 SQLite 存储。所有函数只依赖 `&Connection`，方便用内存数据库做单测。

use crate::dict::DictInfo;
use crate::srs::SrsState;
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
    /// 中文释义（自动从词典获取，可编辑），每个词性一行
    pub meaning: String,
    /// 英文例句（自动获取，可编辑）
    pub example: String,
    /// 例句中文翻译
    pub example_zh: String,
    /// 本地保存的真人发音文件名（位于数据目录 audio/ 下），没有则为 None
    pub audio_file: Option<String>,
    /// 创建时间，Unix 秒
    pub created_at: i64,
    /// 下次复习时间，Unix 秒；None 表示还没复习过的新词
    pub due_at: Option<i64>,
    /// 复习调度状态；None 表示新词
    pub srs: Option<SrsState>,
}

/// 打开数据库后调用：按 `PRAGMA user_version` 逐步迁移表结构。
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        conn.execute_batch(
            "CREATE TABLE words (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                word        TEXT NOT NULL UNIQUE COLLATE NOCASE,
                pos         TEXT NOT NULL DEFAULT '',
                note        TEXT NOT NULL DEFAULT '',
                audio_file  TEXT,
                created_at  INTEGER NOT NULL
            );
            PRAGMA user_version = 1;",
        )?;
    }
    if version < 2 {
        conn.execute_batch(
            "CREATE TABLE review_state (
                word_id        INTEGER PRIMARY KEY REFERENCES words(id),
                due_at         INTEGER NOT NULL,
                reps           INTEGER NOT NULL,
                lapses         INTEGER NOT NULL,
                ease           REAL    NOT NULL,
                interval_days  INTEGER NOT NULL
            );
            CREATE INDEX idx_review_state_due ON review_state(due_at);
            CREATE TABLE review_log (
                id           INTEGER PRIMARY KEY AUTOINCREMENT,
                word_id      INTEGER NOT NULL,
                rating       INTEGER NOT NULL,
                reviewed_at  INTEGER NOT NULL
            );
            CREATE INDEX idx_review_log_word ON review_log(word_id);
            PRAGMA user_version = 2;",
        )?;
    }
    if version < 3 {
        conn.execute_batch(
            "ALTER TABLE words ADD COLUMN meaning    TEXT NOT NULL DEFAULT '';
            ALTER TABLE words ADD COLUMN example    TEXT NOT NULL DEFAULT '';
            ALTER TABLE words ADD COLUMN example_zh TEXT NOT NULL DEFAULT '';
            PRAGMA user_version = 3;",
        )?;
    }
    Ok(())
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

const SELECT_WORD: &str = "SELECT w.id, w.word, w.pos, w.note, w.audio_file, w.created_at,
        rs.due_at, rs.reps, rs.lapses, rs.ease, rs.interval_days,
        w.meaning, w.example, w.example_zh
    FROM words w LEFT JOIN review_state rs ON rs.word_id = w.id";

fn row_to_word(r: &rusqlite::Row) -> rusqlite::Result<Word> {
    let due_at: Option<i64> = r.get(6)?;
    let srs = match due_at {
        Some(_) => Some(SrsState {
            reps: r.get(7)?,
            lapses: r.get(8)?,
            ease: r.get(9)?,
            interval_days: r.get(10)?,
        }),
        None => None,
    };
    Ok(Word {
        id: r.get(0)?,
        word: r.get(1)?,
        pos: r.get(2)?,
        note: r.get(3)?,
        meaning: r.get(11)?,
        example: r.get(12)?,
        example_zh: r.get(13)?,
        audio_file: r.get(4)?,
        created_at: r.get(5)?,
        due_at,
        srs,
    })
}

/// 最新添加的排在前面。
pub fn list_words(conn: &Connection) -> rusqlite::Result<Vec<Word>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT_WORD} ORDER BY w.created_at DESC, w.id DESC"
    ))?;
    let rows = stmt.query_map([], row_to_word)?;
    rows.collect()
}

pub fn get_word(conn: &Connection, id: i64) -> rusqlite::Result<Option<Word>> {
    conn.query_row(&format!("{SELECT_WORD} WHERE w.id = ?1"), [id], row_to_word)
        .optional()
}

#[derive(Debug, PartialEq)]
pub enum WordError {
    Empty,
    Duplicate,
    NotFound,
    Db(String),
}

impl std::fmt::Display for WordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WordError::Empty => write!(f, "单词不能为空"),
            WordError::Duplicate => write!(f, "这个单词已经存在"),
            WordError::NotFound => write!(f, "单词不存在"),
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

/// 添加单词。单词会去掉首尾空格，大小写不敏感地去重。
pub fn add_word(conn: &Connection, word: &str, pos: &str, note: &str) -> Result<Word, WordError> {
    let word = word.trim();
    if word.is_empty() {
        return Err(WordError::Empty);
    }
    conn.execute(
        "INSERT INTO words (word, pos, note, created_at) VALUES (?1, ?2, ?3, ?4)",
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
    pub example: String,
    pub example_zh: String,
}

/// 修改单词的各个文本字段。复习进度和发音文件不在这里处理。
/// 返回 (修改前, 修改后)，调用方可据此判断拼写是否变了。
pub fn update_word(conn: &Connection, id: i64, f: &WordFields) -> Result<(Word, Word), WordError> {
    let word = f.word.trim();
    if word.is_empty() {
        return Err(WordError::Empty);
    }
    let before = get_word(conn, id)?.ok_or(WordError::NotFound)?;
    conn.execute(
        "UPDATE words SET word = ?1, pos = ?2, note = ?3, meaning = ?4, example = ?5, example_zh = ?6
         WHERE id = ?7",
        params![
            word,
            f.pos.trim(),
            f.note.trim(),
            f.meaning.trim(),
            f.example.trim(),
            f.example_zh.trim(),
            id
        ],
    )?;
    let after = get_word(conn, id)?.ok_or(WordError::NotFound)?;
    Ok((before, after))
}

/// 用词典结果填充"还空着"的字段（词性 / 释义 / 例句），不覆盖用户已填的内容。
pub fn fill_dict(conn: &Connection, id: i64, d: &DictInfo) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE words SET
            pos        = CASE WHEN pos = '' THEN ?1 ELSE pos END,
            meaning    = CASE WHEN meaning = '' THEN ?2 ELSE meaning END,
            example    = CASE WHEN example = '' THEN ?3 ELSE example END,
            example_zh = CASE WHEN example = '' THEN ?4 ELSE example_zh END
         WHERE id = ?5",
        params![d.pos, d.meaning, d.example, d.example_zh, id],
    )?;
    Ok(())
}

pub fn set_audio_file(conn: &Connection, id: i64, file: Option<&str>) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE words SET audio_file = ?1 WHERE id = ?2",
        params![file, id],
    )?;
    Ok(())
}

/// 删除单词及其复习记录，返回被删除的单词（调用方据此删掉对应的音频文件）。
pub fn delete_word(conn: &Connection, id: i64) -> rusqlite::Result<Option<Word>> {
    let w = get_word(conn, id)?;
    if w.is_some() {
        conn.execute_batch("BEGIN")?;
        let res = (|| {
            conn.execute("DELETE FROM review_log WHERE word_id = ?1", [id])?;
            conn.execute("DELETE FROM review_state WHERE word_id = ?1", [id])?;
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

/// 待复习队列：到期时间 ≤ `until` 的词（最早到期的在前），然后是从没复习过的新词（先加的在前）。
pub fn review_queue(conn: &Connection, until: i64) -> rusqlite::Result<Vec<Word>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT_WORD}
         WHERE rs.due_at IS NULL OR rs.due_at <= ?1
         ORDER BY rs.due_at IS NULL, rs.due_at, w.created_at, w.id"
    ))?;
    let rows = stmt.query_map([until], row_to_word)?;
    rows.collect()
}

/// 保存一次复习：更新调度状态并记一条日志。
pub fn save_review(
    conn: &Connection,
    word_id: i64,
    state: &SrsState,
    due_at: i64,
    rating: u8,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        conn.execute(
            "INSERT INTO review_state (word_id, due_at, reps, lapses, ease, interval_days)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(word_id) DO UPDATE SET
                due_at = excluded.due_at, reps = excluded.reps, lapses = excluded.lapses,
                ease = excluded.ease, interval_days = excluded.interval_days",
            params![
                word_id,
                due_at,
                state.reps,
                state.lapses,
                state.ease,
                state.interval_days
            ],
        )?;
        conn.execute(
            "INSERT INTO review_log (word_id, rating, reviewed_at) VALUES (?1, ?2, ?3)",
            params![word_id, rating, now],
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
    /// 新加入的单词里带复习进度的数量
    pub with_progress: usize,
    /// 新加入的单词 id（前端据此逐个联网补全）
    pub added_ids: Vec<i64>,
}

/// 批量导入。已存在的单词（不区分大小写）跳过，不覆盖；整批在一个事务里。
pub fn import_entries(
    conn: &Connection,
    entries: &[crate::transfer::Entry],
    now: i64,
) -> rusqlite::Result<ImportResult> {
    let mut result = ImportResult::default();
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        for e in entries {
            let inserted = conn.execute(
                "INSERT OR IGNORE INTO words (word, pos, note, meaning, example, example_zh, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    e.word.trim(),
                    e.pos.trim(),
                    e.note.trim(),
                    e.meaning.trim(),
                    e.example.trim(),
                    e.example_zh.trim(),
                    e.created_at.unwrap_or(now)
                ],
            )?;
            if inserted == 0 {
                result.skipped += 1;
                continue;
            }
            let id = conn.last_insert_rowid();
            result.added += 1;
            result.added_ids.push(id);
            if let Some(r) = &e.review {
                conn.execute(
                    "INSERT INTO review_state (word_id, due_at, reps, lapses, ease, interval_days)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        id,
                        r.due_at,
                        r.reps.max(0),
                        r.lapses.max(0),
                        r.ease.max(1.3),
                        r.interval_days.max(0)
                    ],
                )?;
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

    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        migrate(&c).unwrap();
        c
    }

    fn state(interval_days: i64) -> SrsState {
        SrsState {
            reps: 1,
            lapses: 0,
            ease: 2.5,
            interval_days,
        }
    }

    #[test]
    fn migrate_is_idempotent() {
        let c = mem();
        migrate(&c).unwrap();
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 3);
    }

    #[test]
    fn migrates_from_v1_keeping_words() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE words (id INTEGER PRIMARY KEY AUTOINCREMENT,
                word TEXT NOT NULL UNIQUE COLLATE NOCASE, pos TEXT NOT NULL DEFAULT '',
                note TEXT NOT NULL DEFAULT '', audio_file TEXT, created_at INTEGER NOT NULL);
             INSERT INTO words (word, created_at) VALUES ('old', 1);
             PRAGMA user_version = 1;",
        )
        .unwrap();
        migrate(&c).unwrap();
        let ws = list_words(&c).unwrap();
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].word, "old");
        assert_eq!(ws[0].srs, None);
        assert_eq!((ws[0].meaning.as_str(), ws[0].example.as_str()), ("", ""));
    }

    #[test]
    fn add_list_delete() {
        let c = mem();
        let a = add_word(&c, "  apple ", "n.", "苹果").unwrap();
        assert_eq!(a.word, "apple");
        assert_eq!(a.pos, "n.");
        assert_eq!(a.audio_file, None);
        assert_eq!(a.due_at, None);
        add_word(&c, "run", "", "").unwrap();
        assert_eq!(list_words(&c).unwrap().len(), 2);

        save_review(&c, a.id, &state(2), 100, 3, 50).unwrap();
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
    fn rejects_empty_and_duplicate() {
        let c = mem();
        assert_eq!(add_word(&c, "   ", "", ""), Err(WordError::Empty));
        add_word(&c, "Apple", "", "").unwrap();
        assert_eq!(add_word(&c, "apple", "", ""), Err(WordError::Duplicate));
    }

    #[test]
    fn update_word_changes_fields_and_keeps_progress() {
        let c = mem();
        let w = add_word(&c, "aple", "", "").unwrap();
        add_word(&c, "banana", "", "").unwrap();
        save_review(&c, w.id, &state(5), 999, 3, 0).unwrap();

        let f = WordFields {
            word: " apple ".into(),
            pos: "n.".into(),
            note: " 记住 ".into(),
            meaning: "苹果".into(),
            example: "I ate an apple.".into(),
            example_zh: "我吃了个苹果。".into(),
        };
        let (before, after) = update_word(&c, w.id, &f).unwrap();
        assert_eq!(before.word, "aple");
        assert_eq!(
            (after.word.as_str(), after.pos.as_str(), after.note.as_str()),
            ("apple", "n.", "记住")
        );
        assert_eq!(
            (after.meaning.as_str(), after.example.as_str()),
            ("苹果", "I ate an apple.")
        );
        assert_eq!(after.example_zh, "我吃了个苹果。");
        assert_eq!(after.due_at, Some(999));
        assert_eq!(after.srs, Some(state(5)));

        let named = |word: &str| WordFields {
            word: word.into(),
            ..Default::default()
        };
        // 只改大小写自己不算重复
        assert_eq!(
            update_word(&c, w.id, &named("Apple")).unwrap().1.word,
            "Apple"
        );
        assert_eq!(
            update_word(&c, w.id, &named("BANANA")),
            Err(WordError::Duplicate)
        );
        assert_eq!(update_word(&c, w.id, &named("  ")), Err(WordError::Empty));
        assert_eq!(
            update_word(&c, 12345, &named("x")),
            Err(WordError::NotFound)
        );
    }

    #[test]
    fn fill_dict_only_fills_empty_fields() {
        let c = mem();
        let w = add_word(&c, "run", "", "").unwrap();
        let d = DictInfo {
            pos: "v. n.".into(),
            meaning: "v. 跑".into(),
            example: "I run.".into(),
            example_zh: "我跑。".into(),
        };
        fill_dict(&c, w.id, &d).unwrap();
        let got = get_word(&c, w.id).unwrap().unwrap();
        assert_eq!((got.pos.as_str(), got.meaning.as_str()), ("v. n.", "v. 跑"));
        assert_eq!(
            (got.example.as_str(), got.example_zh.as_str()),
            ("I run.", "我跑。")
        );

        // 用户改过的内容不会被覆盖
        let mine = add_word(&c, "walk", "v.", "").unwrap();
        c.execute("UPDATE words SET meaning = '走' WHERE id = ?1", [mine.id])
            .unwrap();
        fill_dict(&c, mine.id, &d).unwrap();
        let got = get_word(&c, mine.id).unwrap().unwrap();
        assert_eq!((got.pos.as_str(), got.meaning.as_str()), ("v.", "走"));
        assert_eq!(got.example, "I run.");
    }

    #[test]
    fn audio_file_roundtrip() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        set_audio_file(&c, w.id, Some("1.mp3")).unwrap();
        assert_eq!(
            get_word(&c, w.id).unwrap().unwrap().audio_file.as_deref(),
            Some("1.mp3")
        );
        set_audio_file(&c, w.id, None).unwrap();
        assert_eq!(get_word(&c, w.id).unwrap().unwrap().audio_file, None);
    }

    #[test]
    fn save_review_upserts_and_logs() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        save_review(&c, w.id, &state(2), 1000, 3, 10).unwrap();
        save_review(&c, w.id, &state(5), 2000, 3, 20).unwrap();
        let got = get_word(&c, w.id).unwrap().unwrap();
        assert_eq!(got.due_at, Some(2000));
        assert_eq!(got.srs, Some(state(5)));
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
        save_review(&c, later.id, &state(9), 900, 3, 0).unwrap();
        save_review(&c, due_b.id, &state(1), 200, 3, 0).unwrap();
        save_review(&c, due_a.id, &state(1), 100, 3, 0).unwrap();

        let q: Vec<String> = review_queue(&c, 500)
            .unwrap()
            .into_iter()
            .map(|w| w.word)
            .collect();
        assert_eq!(q, vec!["dueA", "dueB", "new1"]);
        assert_eq!(review_queue(&c, 1000).unwrap().len(), 4);
    }

    #[test]
    fn import_skips_existing_and_restores_progress() {
        use crate::transfer::{Entry, ReviewBackup};
        let c = mem();
        add_word(&c, "Apple", "", "").unwrap();
        let entries = vec![
            Entry { word: "apple".into(), meaning: "不应覆盖".into(), ..Default::default() },
            Entry {
                word: "cat".into(),
                meaning: "猫".into(),
                created_at: Some(42),
                review: Some(ReviewBackup { due_at: 777, reps: 3, lapses: 0, ease: 2.6, interval_days: 8 }),
                ..Default::default()
            },
            Entry { word: "dog".into(), ..Default::default() },
        ];
        let r = import_entries(&c, &entries, 1000).unwrap();
        assert_eq!((r.added, r.skipped, r.with_progress), (2, 1, 1));
        assert_eq!(r.added_ids.len(), 2);

        let cat = get_word(&c, r.added_ids[0]).unwrap().unwrap();
        assert_eq!((cat.word.as_str(), cat.meaning.as_str(), cat.created_at), ("cat", "猫", 42));
        assert_eq!(cat.due_at, Some(777));
        assert_eq!(cat.srs.unwrap().interval_days, 8);
        let dog = get_word(&c, r.added_ids[1]).unwrap().unwrap();
        assert_eq!((dog.created_at, dog.srs), (1000, None));
        let apple = list_words(&c).unwrap().into_iter().find(|w| w.word == "Apple").unwrap();
        assert_eq!(apple.meaning, "");
    }
}
