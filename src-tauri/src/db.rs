//! 单词与复习数据的 SQLite 存储。所有函数只依赖 `&Connection`，方便用内存数据库做单测。

use crate::dict::DictInfo;
use crate::srs::{Phase, SrsState};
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

/// 当前表结构版本
pub const SCHEMA_VERSION: i64 = 5;

/// 打开数据库后调用：按 `PRAGMA user_version` 逐步迁移表结构。
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    migrate_to(conn, SCHEMA_VERSION)
}

/// 迁移到指定版本（单测里用来造旧版本数据库）。
fn migrate_to(conn: &Connection, target: i64) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 && target >= 1 {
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
    if version < 2 && target >= 2 {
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
    if version < 3 && target >= 3 {
        conn.execute_batch(
            "ALTER TABLE words ADD COLUMN meaning    TEXT NOT NULL DEFAULT '';
            ALTER TABLE words ADD COLUMN example    TEXT NOT NULL DEFAULT '';
            ALTER TABLE words ADD COLUMN example_zh TEXT NOT NULL DEFAULT '';
            PRAGMA user_version = 3;",
        )?;
    }
    if version < 4 && target >= 4 {
        migrate_v4(conn)?;
    }
    if version < 5 && target >= 5 {
        // v5：加学习阶段（1 学习中 / 2 复习 / 3 重新学习）和步骤，规则同 srs::Phase::infer
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE review_state ADD COLUMN phase INTEGER NOT NULL DEFAULT 2;
             ALTER TABLE review_state ADD COLUMN step  INTEGER NOT NULL DEFAULT 0;
             UPDATE review_state SET phase = CASE
                WHEN interval_days > 0 THEN 2 WHEN lapses > 0 THEN 3 ELSE 1 END;
             PRAGMA user_version = 5;
             COMMIT;",
        )?;
    }
    Ok(())
}

/// v4：调度从 SM-2 换成 FSRS。加 stability / difficulty / last_review，把旧进度换算过来，去掉 ease。
fn migrate_v4(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("BEGIN")?;
    let res = (|| {
        conn.execute_batch(
            "ALTER TABLE review_state ADD COLUMN stability   REAL    NOT NULL DEFAULT 1;
             ALTER TABLE review_state ADD COLUMN difficulty  REAL    NOT NULL DEFAULT 5;
             ALTER TABLE review_state ADD COLUMN last_review INTEGER NOT NULL DEFAULT 0;",
        )?;
        let old: Vec<(i64, f64, i64, i64, Option<i64>)> = conn
            .prepare(
                "SELECT rs.word_id, rs.ease, rs.interval_days, rs.due_at,
                        (SELECT MAX(reviewed_at) FROM review_log l WHERE l.word_id = rs.word_id)
                 FROM review_state rs",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<Result<_, _>>()?;
        for (id, ease, interval, due_at, last_log) in old {
            let (stability, difficulty) = crate::srs::from_sm2(ease, interval);
            let last_review = last_log.unwrap_or(due_at - interval * crate::srs::DAY);
            conn.execute(
                "UPDATE review_state SET stability = ?2, difficulty = ?3, last_review = ?4 WHERE word_id = ?1",
                params![id, stability, difficulty, last_review],
            )?;
        }
        conn.execute_batch("ALTER TABLE review_state DROP COLUMN ease; PRAGMA user_version = 4;")
    })();
    match res {
        Ok(()) => conn.execute_batch("COMMIT"),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

const SELECT_WORD: &str = "SELECT w.id, w.word, w.pos, w.note, w.audio_file, w.created_at,
        rs.due_at, rs.reps, rs.lapses, rs.stability, rs.difficulty, rs.interval_days,
        rs.last_review, w.meaning, w.example, w.example_zh, rs.phase, rs.step
    FROM words w LEFT JOIN review_state rs ON rs.word_id = w.id";

fn row_to_word(r: &rusqlite::Row) -> rusqlite::Result<Word> {
    let due_at: Option<i64> = r.get(6)?;
    let srs = match due_at {
        Some(_) => Some(SrsState {
            phase: Phase::from_i64(r.get(16)?),
            step: r.get(17)?,
            reps: r.get(7)?,
            lapses: r.get(8)?,
            stability: r.get(9)?,
            difficulty: r.get(10)?,
            interval_days: r.get(11)?,
            last_review: r.get(12)?,
        }),
        None => None,
    };
    Ok(Word {
        id: r.get(0)?,
        word: r.get(1)?,
        pos: r.get(2)?,
        note: r.get(3)?,
        meaning: r.get(13)?,
        example: r.get(14)?,
        example_zh: r.get(15)?,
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

/// `since` 之后第一次复习的单词数（也就是今天学了几个新词）。
pub fn new_learned_since(conn: &Connection, since: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM (SELECT word_id FROM review_log GROUP BY word_id HAVING MIN(reviewed_at) >= ?1)",
        [since],
        |r| r.get(0),
    )
}

/// 待复习队列：到期时间 ≤ `until` 的词（最早到期的在前），然后是从没复习过的新词（先加的在前）。
/// `new_limit` 是每天新词上限：减去 `since`（今天开始）以来已经学过的新词数，剩下几个就放几个新词；`None` 表示不限。
pub fn review_queue(
    conn: &Connection,
    since: i64,
    until: i64,
    new_limit: Option<i64>,
) -> rusqlite::Result<Vec<Word>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT_WORD} WHERE rs.due_at <= ?1 ORDER BY rs.due_at, w.id"
    ))?;
    let mut out: Vec<Word> = stmt.query_map([until], row_to_word)?.collect::<Result<_, _>>()?;

    let room = match new_limit {
        Some(n) => (n - new_learned_since(conn, since)?).max(0),
        None => -1, // SQLite 里 LIMIT -1 表示不限
    };
    let mut stmt = conn.prepare(&format!(
        "{SELECT_WORD} WHERE rs.word_id IS NULL ORDER BY w.created_at, w.id LIMIT ?1"
    ))?;
    for w in stmt.query_map([room], row_to_word)? {
        out.push(w?);
    }
    Ok(out)
}

/// 复习统计
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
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
    /// 今天第一次学的新词数
    pub today_new: i64,
    pub total_reviews: i64,
    /// 连续打卡天数（今天还没复习的话，从昨天往前数）
    pub streak: i64,
    /// 最近 30 天每天的复习次数，最后一个是今天
    pub history: Vec<i64>,
    /// 未来 7 天每天到期的词数，第一个是今天（含已过期的）
    pub forecast: Vec<i64>,
}

pub const MASTERED_DAYS: i64 = 21;
const DAY: i64 = 86_400;

/// `utc_offset` 是本地时区相对 UTC 的秒数（东八区为 28800），用来按本地日期分天。
pub fn stats(conn: &Connection, now: i64, utc_offset: i64) -> rusqlite::Result<Stats> {
    let day = |t: i64| (t + utc_offset).div_euclid(DAY);
    let today = day(now);
    let today_start = today * DAY - utc_offset;
    let mut s = Stats::default();

    conn.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(rs.word_id IS NULL), 0),
                COALESCE(SUM(rs.phase <> 2), 0),
                COALESCE(SUM(rs.phase = 2 AND rs.interval_days < ?1), 0),
                COALESCE(SUM(rs.phase = 2 AND rs.interval_days >= ?1), 0)
         FROM words w LEFT JOIN review_state rs ON rs.word_id = w.id",
        [MASTERED_DAYS],
        |r| {
            s.total = r.get(0)?;
            s.new_words = r.get(1)?;
            s.learning = r.get(2)?;
            s.young = r.get(3)?;
            s.mastered = r.get(4)?;
            Ok(())
        },
    )?;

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
    s.history = (today - 29..=today).map(|d| *per_day.get(&d).unwrap_or(&0)).collect();
    let mut d = if per_day.contains_key(&today) { today } else { today - 1 };
    while per_day.contains_key(&d) {
        s.streak += 1;
        d -= 1;
    }

    s.forecast = vec![0; 7];
    let mut stmt = conn.prepare("SELECT due_at FROM review_state")?;
    for due in stmt.query_map([], |r| r.get::<_, i64>(0))? {
        let i = (day(due?) - today).max(0);
        if i < 7 {
            s.forecast[i as usize] += 1;
        }
    }
    Ok(s)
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
            "INSERT INTO review_state (word_id, due_at, reps, lapses, stability, difficulty,
                interval_days, last_review, phase, step)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(word_id) DO UPDATE SET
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
                state.step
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
                let st = r.to_state();
                conn.execute(
                    "INSERT INTO review_state (word_id, due_at, reps, lapses, stability, difficulty,
                        interval_days, last_review, phase, step)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        id,
                        r.due_at,
                        st.reps,
                        st.lapses,
                        st.stability,
                        st.difficulty,
                        st.interval_days,
                        st.last_review,
                        st.phase as i64,
                        st.step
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
            phase: Phase::infer(interval_days, 0),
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
    fn migrate_is_idempotent() {
        let c = mem();
        migrate(&c).unwrap();
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
    }

    #[test]
    fn migrates_sm2_progress_to_fsrs() {
        let c = Connection::open_in_memory().unwrap();
        migrate_to(&c, 3).unwrap();
        c.execute_batch(
            "INSERT INTO words (word, created_at) VALUES ('seen', 1), ('logged', 1), ('fresh', 1);
             INSERT INTO review_state (word_id, due_at, reps, lapses, ease, interval_days)
                VALUES (1, 2000000, 3, 1, 2.5, 20), (2, 900000, 1, 0, 1.3, 0);
             INSERT INTO review_log (word_id, rating, reviewed_at) VALUES (2, 1, 899400);",
        )
        .unwrap();
        migrate(&c).unwrap();
        let ws = list_words(&c).unwrap();
        let get = |w: &str| ws.iter().find(|x| x.word == w).unwrap().clone();

        let seen = get("seen").srs.unwrap();
        assert_eq!((seen.reps, seen.lapses, seen.interval_days), (3, 1, 20));
        assert_eq!(seen.stability, 20.0);
        assert!((seen.difficulty - 5.28).abs() < 0.01);
        // 没有日志时，上次复习时间按 到期 − 间隔 推算
        assert_eq!(seen.last_review, 2000000 - 20 * 86400);
        assert_eq!(get("seen").due_at, Some(2000000));

        assert_eq!(seen.phase, Phase::Review);

        let logged = get("logged").srs.unwrap();
        assert_eq!((logged.stability, logged.difficulty, logged.last_review), (1.0, 10.0, 899400));
        // 间隔 0、没忘过：当作还在学习步骤里
        assert_eq!((logged.phase, logged.step), (Phase::Learning, 0));
        assert_eq!(get("fresh").srs, None);
        // ease 列已去掉
        assert!(c.prepare("SELECT ease FROM review_state").is_err());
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

        let q: Vec<String> = review_queue(&c, 0, 500, None)
            .unwrap()
            .into_iter()
            .map(|w| w.word)
            .collect();
        assert_eq!(q, vec!["dueA", "dueB", "new1"]);
        assert_eq!(review_queue(&c, 0, 1000, None).unwrap().len(), 4);
    }

    fn names(ws: Vec<Word>) -> Vec<String> {
        ws.into_iter().map(|w| w.word).collect()
    }

    #[test]
    fn queue_respects_daily_new_limit() {
        let c = mem();
        for w in ["a", "b", "c", "d"] {
            add_word(&c, w, "", "").unwrap();
        }
        // 上限 2：只放前两个新词
        assert_eq!(names(review_queue(&c, 1000, 5000, Some(2)).unwrap()), vec!["a", "b"]);
        // 今天学了 a（a 变成 10 分钟后到期的复习词），新词名额还剩 1
        save_review(&c, 1, &state(0), 1600, 1, 1000).unwrap();
        assert_eq!(names(review_queue(&c, 1000, 5000, Some(2)).unwrap()), vec!["a", "b"]);
        // 昨天学的不占今天的名额
        save_review(&c, 2, &state(1), 9999, 3, 500).unwrap();
        assert_eq!(names(review_queue(&c, 1000, 5000, Some(2)).unwrap()), vec!["a", "c"]);
        // 上限 0：不出新词；不限：全部新词
        assert_eq!(names(review_queue(&c, 1000, 5000, Some(0)).unwrap()), vec!["a"]);
        assert_eq!(names(review_queue(&c, 1000, 5000, None).unwrap()), vec!["a", "c", "d"]);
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
        save_review(&c, 1, &state(30), now + 30 * DAY, 3, today0 - 2 * DAY + 60).unwrap();
        save_review(&c, 2, &state(1), today0 - 1, 3, today0 - DAY + 60).unwrap();
        save_review(&c, 2, &state(2), today0 + DAY + 5, 3, today0 + 60).unwrap();
        save_review(&c, 3, &state(0), now + 600, 1, now - 60).unwrap();

        let s = stats(&c, now, off).unwrap();
        // c 选了重来，还在学习步骤里；b 已进入复习
        assert_eq!((s.total, s.new_words, s.learning, s.young, s.mastered), (4, 1, 1, 1, 1));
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
            save_review(&c, 1, &state(1), now + DAY, 3, now - d * DAY).unwrap();
        }
        assert_eq!(stats(&c, now, 0).unwrap().streak, 2);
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
                review: Some(ReviewBackup {
                    due_at: 777,
                    reps: 3,
                    stability: Some(8.5),
                    difficulty: Some(4.0),
                    interval_days: 8,
                    last_review: Some(100),
                    ..Default::default()
                }),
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
        let st = cat.srs.unwrap();
        assert_eq!((st.interval_days, st.stability, st.difficulty, st.last_review), (8, 8.5, 4.0, 100));
        assert_eq!(st.phase, Phase::Review);
        let dog = get_word(&c, r.added_ids[1]).unwrap().unwrap();
        assert_eq!((dog.created_at, dog.srs), (1000, None));
        let apple = list_words(&c).unwrap().into_iter().find(|w| w.word == "Apple").unwrap();
        assert_eq!(apple.meaning, "");
    }
}
