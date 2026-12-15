//! 单词与复习数据的 SQLite 存储。所有函数只依赖 `&Connection`，方便用内存数据库做单测。
//!
//! 词性、释义、音标来自离线词库 ECDICT（只读，挂载为 `ecdict` 库，见 [`attach_ecdict`]）；
//! 词库里没有的词不能添加。`words` 里的 pos / meaning 是用户改过的内容，NULL 表示用词库的；
//! 例句、例句翻译、备注都是用户自己写的。删单词时这些一起删掉。
//! 真人发音缓存在 `audio_cache`（按单词一条，删单词时不删），第一次播放时才下载。

use crate::ecdict;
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
    /// 下次复习时间，Unix 秒；None 表示还没复习过的新词
    pub due_at: Option<i64>,
    /// 复习调度状态；None 表示新词
    pub srs: Option<SrsState>,
    /// 已暂停：不进复习队列，进度保留
    pub suspended: bool,
    /// 用户加了星标
    pub flagged: bool,
}

/// 表结构版本。第一次发布前不写迁移：表结构有变化就直接改下面的建表语句
/// （本地旧库先导出 JSON 备份，删掉 flashcard.db，再导入）。
pub const SCHEMA_VERSION: i64 = 1;

/// 打开数据库后调用：新库建表。
pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    conn.execute_batch(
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
            flagged     INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE review_state (
            word_id        INTEGER PRIMARY KEY REFERENCES words(id),
            due_at         INTEGER NOT NULL,
            phase          INTEGER NOT NULL,  -- 1 学习中 / 2 复习 / 3 重新学习
            step           INTEGER NOT NULL,
            reps           INTEGER NOT NULL,
            lapses         INTEGER NOT NULL,
            stability      REAL    NOT NULL,
            difficulty     REAL    NOT NULL,
            interval_days  INTEGER NOT NULL,
            last_review    INTEGER NOT NULL
        );
        CREATE INDEX idx_review_state_due ON review_state(due_at);
        CREATE TABLE review_log (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            word_id      INTEGER NOT NULL,
            rating       INTEGER NOT NULL,
            reviewed_at  INTEGER NOT NULL
        );
        CREATE INDEX idx_review_log_word ON review_log(word_id);
        PRAGMA user_version = 1;
        COMMIT;",
    )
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

/// 把离线词库挂载成 `ecdict` 库（只读用，从不写入）。
pub fn attach_ecdict(conn: &Connection, path: &str) -> rusqlite::Result<()> {
    conn.execute("ATTACH DATABASE ?1 AS ecdict", [path])?;
    Ok(())
}

const SELECT_WORD: &str = "SELECT w.id, w.word, w.pos, w.note, a.audio_file,
        w.created_at, rs.due_at, rs.reps, rs.lapses, rs.stability, rs.difficulty, rs.interval_days,
        rs.last_review, w.meaning, w.example, w.example_zh, rs.phase, rs.step, w.suspended, w.flagged,
        e.translation, e.phonetic, e.definition, w.meaning_en
    FROM words w
    LEFT JOIN review_state rs ON rs.word_id = w.id
    LEFT JOIN ecdict.ecdict e ON e.word = w.word
    LEFT JOIN audio_cache a ON a.word = w.word";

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
    let (auto_pos, auto_meaning) =
        ecdict::format(&r.get::<_, Option<String>>(20)?.unwrap_or_default());
    let pos: Option<String> = r.get(2)?;
    let meaning: Option<String> = r.get(13)?;
    let meaning_en: Option<String> = r.get(23)?;
    let auto_meaning_en = ecdict::format_en(&r.get::<_, Option<String>>(22)?.unwrap_or_default());
    Ok(Word {
        id: r.get(0)?,
        word: r.get(1)?,
        customized: pos.is_some() || meaning.is_some() || meaning_en.is_some(),
        pos: pos.unwrap_or(auto_pos),
        note: r.get(3)?,
        meaning: meaning.unwrap_or(auto_meaning),
        meaning_en: meaning_en.unwrap_or(auto_meaning_en),
        example: r.get(14)?,
        example_zh: r.get(15)?,
        phonetic: ecdict::phonetic(&r.get::<_, Option<String>>(21)?.unwrap_or_default()),
        audio_file: r.get(4)?,
        created_at: r.get(5)?,
        due_at,
        srs,
        suspended: r.get(18)?,
        flagged: r.get(19)?,
    })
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

/// 重置复习进度：删掉复习状态，变回新词（按添加顺序重新排进新词里）。
/// 复习记录 `review_log` 保留，统计里的历史次数不变；暂停、星标和用户写的内容都不动。
pub fn reset_progress(conn: &Connection, id: i64) -> Result<Word, WordError> {
    get_word(conn, id)?.ok_or(WordError::NotFound)?;
    conn.execute("DELETE FROM review_state WHERE word_id = ?1", [id])?;
    get_word(conn, id)?.ok_or(WordError::NotFound)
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
    /// 词库里没有这个词；带上拼写相近的候选
    NotInDict {
        word: String,
        suggestions: Vec<String>,
    },
    Duplicate,
    NotFound,
    Db(String),
}

impl std::fmt::Display for WordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WordError::Empty => write!(f, "单词不能为空"),
            WordError::NotInDict { word, suggestions } => {
                write!(f, "词库里没有「{word}」")?;
                if !suggestions.is_empty() {
                    write!(f, "，你是不是想找：{}", suggestions.join("、"))?;
                }
                Ok(())
            }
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
        "{SELECT_WORD} WHERE rs.due_at <= ?1 AND w.suspended = 0 ORDER BY rs.due_at, w.id"
    ))?;
    let mut out: Vec<Word> = stmt
        .query_map([until], row_to_word)?
        .collect::<Result<_, _>>()?;

    let room = match new_limit {
        Some(n) => (n - new_learned_since(conn, since)?).max(0),
        None => -1, // SQLite 里 LIMIT -1 表示不限
    };
    let mut stmt = conn.prepare(&format!(
        "{SELECT_WORD} WHERE rs.word_id IS NULL AND w.suspended = 0
         ORDER BY w.created_at, w.id LIMIT ?1"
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
                COALESCE(SUM(w.suspended), 0),
                COALESCE(SUM(w.suspended = 0 AND rs.word_id IS NULL), 0),
                COALESCE(SUM(w.suspended = 0 AND rs.phase <> 2), 0),
                COALESCE(SUM(w.suspended = 0 AND rs.phase = 2 AND rs.interval_days < ?1), 0),
                COALESCE(SUM(w.suspended = 0 AND rs.phase = 2 AND rs.interval_days >= ?1), 0)
         FROM words w LEFT JOIN review_state rs ON rs.word_id = w.id",
        [MASTERED_DAYS],
        |r| {
            s.total = r.get(0)?;
            s.suspended = r.get(1)?;
            s.new_words = r.get(2)?;
            s.learning = r.get(3)?;
            s.young = r.get(4)?;
            s.mastered = r.get(5)?;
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

    s.forecast = vec![0; 7];
    let mut stmt = conn.prepare(
        "SELECT rs.due_at FROM review_state rs JOIN words w ON w.id = rs.word_id WHERE w.suspended = 0",
    )?;
    for due in stmt.query_map([], |r| r.get::<_, i64>(0))? {
        let i = (day(due?) - today).max(0);
        if i < 7 {
            s.forecast[i as usize] += 1;
        }
    }
    Ok(s)
}

/// 撤销这个词最近一次评分：删掉它最后一条复习日志，把调度状态恢复成评分前的样子
/// （`prev` 为 None 表示评分前还是新词）。返回恢复后的单词。
pub fn undo_review(
    conn: &Connection,
    word_id: i64,
    prev: Option<(&SrsState, i64)>,
) -> Result<Word, WordError> {
    conn.execute_batch("BEGIN")?;
    let res = (|| -> Result<(), WordError> {
        let removed = conn.execute(
            "DELETE FROM review_log WHERE id = (SELECT MAX(id) FROM review_log WHERE word_id = ?1)",
            [word_id],
        )?;
        if removed == 0 {
            return Err(WordError::NotFound);
        }
        match prev {
            Some((state, due_at)) => {
                write_state(conn, word_id, state, due_at)?;
            }
            None => {
                conn.execute("DELETE FROM review_state WHERE word_id = ?1", [word_id])?;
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

/// 写入（插入或覆盖）一个词的调度状态
fn write_state(
    conn: &Connection,
    word_id: i64,
    state: &SrsState,
    due_at: i64,
) -> rusqlite::Result<usize> {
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
    )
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
        write_state(conn, word_id, state, due_at)?;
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
    /// 新加入的单词 id
    pub added_ids: Vec<i64>,
    /// 词库里没有、没导入的单词
    pub not_found: Vec<String>,
}

/// 批量导入。已存在的单词（不区分大小写）跳过，不覆盖；词库里没有的词也跳过；整批在一个事务里。
pub fn import_entries(
    conn: &Connection,
    entries: &[crate::transfer::Entry],
    now: i64,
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
                "INSERT OR IGNORE INTO words (word, created_at, suspended, flagged)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    e.word.trim(),
                    e.created_at.unwrap_or(now),
                    e.suspended,
                    e.flagged
                ],
            )?;
            if inserted == 0 {
                result.skipped += 1;
                continue;
            }
            let id = conn.last_insert_rowid();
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

    /// 内存库 + 一个小的内存词库（测试里用到的词都在这里）
    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init_schema(&c).unwrap();
        attach_ecdict(&c, ":memory:").unwrap();
        c.execute(ECDICT_SCHEMA, []).unwrap();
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
        save_review(&c, w.id, &state(5), 999, 3, 0).unwrap();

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
        assert_eq!((after.due_at, after.srs), (Some(999), Some(state(5))));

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
        save_review(&c, w.id, &state(5), 999, 3, 100).unwrap();
        set_flags(&c, w.id, None, Some(true)).unwrap();

        let after = reset_progress(&c, w.id).unwrap();
        assert_eq!((after.due_at, after.srs), (None, None));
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
        let q = review_queue(&c, 0, 0, None).unwrap();
        assert_eq!(q.iter().map(|x| x.id).collect::<Vec<_>>(), vec![w.id]);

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
    fn undo_restores_previous_state_and_drops_log() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        let logs = |c: &Connection| -> i64 {
            c.query_row("SELECT COUNT(*) FROM review_log", [], |r| r.get(0))
                .unwrap()
        };
        // 新词评一次分，再撤销：回到新词，日志清空
        save_review(&c, w.id, &state(0), 1600, 3, 1000).unwrap();
        let back = undo_review(&c, w.id, None).unwrap();
        assert_eq!((back.srs, back.due_at, logs(&c)), (None, None, 0));

        // 连评两次，撤销第二次：回到第一次之后的状态，只剩一条日志
        save_review(&c, w.id, &state(2), 5000, 3, 1000).unwrap();
        save_review(&c, w.id, &state(6), 9000, 4, 2000).unwrap();
        let back = undo_review(&c, w.id, Some((&state(2), 5000))).unwrap();
        assert_eq!(
            (back.srs, back.due_at, logs(&c)),
            (Some(state(2)), Some(5000), 1)
        );
        let left: i64 = c
            .query_row("SELECT reviewed_at FROM review_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1000);

        // 没有可撤销的记录时报错，状态不变
        undo_review(&c, w.id, None).unwrap();
        assert!(undo_review(&c, w.id, None).is_err());
    }

    #[test]
    fn suspended_words_leave_queue_and_stats() {
        let c = mem();
        let a = add_word(&c, "a", "", "").unwrap();
        let b = add_word(&c, "b", "", "").unwrap();
        save_review(&c, b.id, &state(1), 500, 3, 100).unwrap();
        assert_eq!(
            names(review_queue(&c, 0, 1000, None).unwrap()),
            vec!["b", "a"]
        );

        // 暂停：两个都不进队列，统计里单独计数，未来到期也不算
        let a2 = set_flags(&c, a.id, Some(true), None).unwrap();
        assert!(a2.suspended && !a2.flagged);
        set_flags(&c, b.id, Some(true), Some(true)).unwrap();
        assert!(review_queue(&c, 0, 1000, None).unwrap().is_empty());
        let s = stats(&c, 1000, 0).unwrap();
        assert_eq!((s.total, s.suspended, s.new_words, s.young), (2, 2, 0, 0));
        assert_eq!(s.forecast.iter().sum::<i64>(), 0);

        // 只改星标不影响暂停；恢复后回到队列，进度还在
        let b2 = set_flags(&c, b.id, None, Some(false)).unwrap();
        assert!(b2.suspended && !b2.flagged);
        let b3 = set_flags(&c, b.id, Some(false), None).unwrap();
        assert_eq!(b3.srs, Some(state(1)));
        assert_eq!(names(review_queue(&c, 0, 1000, None).unwrap()), vec!["b"]);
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
            names(review_queue(&c, 1000, 5000, Some(2)).unwrap()),
            vec!["a", "b"]
        );
        // 今天学了 a（a 变成 10 分钟后到期的复习词），新词名额还剩 1
        save_review(&c, 1, &state(0), 1600, 1, 1000).unwrap();
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(2)).unwrap()),
            vec!["a", "b"]
        );
        // 昨天学的不占今天的名额
        save_review(&c, 2, &state(1), 9999, 3, 500).unwrap();
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(2)).unwrap()),
            vec!["a", "c"]
        );
        // 上限 0：不出新词；不限：全部新词
        assert_eq!(
            names(review_queue(&c, 1000, 5000, Some(0)).unwrap()),
            vec!["a"]
        );
        assert_eq!(
            names(review_queue(&c, 1000, 5000, None).unwrap()),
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
        save_review(&c, 1, &state(30), now + 30 * DAY, 3, today0 - 2 * DAY + 60).unwrap();
        save_review(&c, 2, &state(1), today0 - 1, 3, today0 - DAY + 60).unwrap();
        save_review(&c, 2, &state(2), today0 + DAY + 5, 3, today0 + 60).unwrap();
        save_review(&c, 3, &state(0), now + 600, 1, now - 60).unwrap();

        let s = stats(&c, now, off).unwrap();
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
            save_review(&c, 1, &state(1), now + DAY, 3, now - d * DAY).unwrap();
        }
        assert_eq!(stats(&c, now, 0).unwrap().streak, 2);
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
        let r = import_entries(&c, &entries, 1000).unwrap();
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
                review: Some(ReviewBackup {
                    due_at: 777,
                    reps: 3,
                    phase: 2,
                    stability: 8.5,
                    difficulty: 4.0,
                    interval_days: 8,
                    last_review: 100,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Entry {
                word: "dog".into(),
                ..Default::default()
            },
        ];
        let r = import_entries(&c, &entries, 1000).unwrap();
        assert_eq!((r.added, r.skipped, r.with_progress), (2, 1, 1));
        assert_eq!(r.added_ids.len(), 2);

        let cat = get_word(&c, r.added_ids[0]).unwrap().unwrap();
        assert_eq!(
            (cat.word.as_str(), cat.meaning.as_str(), cat.created_at),
            ("cat", "猫", 42)
        );
        assert_eq!(cat.due_at, Some(777));
        let st = cat.srs.unwrap();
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
        assert_eq!((dog.created_at, dog.srs), (1000, None));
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
