//! 单词数据的 SQLite 存储。所有函数只依赖 `&Connection`，方便用内存数据库做单测。

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub id: i64,
    pub word: String,
    /// 词性，如 n. / v. / adj.，可为空
    pub pos: String,
    /// 备注（释义、例句等随便写）
    pub note: String,
    /// 本地保存的真人发音文件名（位于数据目录 audio/ 下），没有则为 None
    pub audio_file: Option<String>,
    /// 创建时间，Unix 秒
    pub created_at: i64,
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
    Ok(())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn row_to_word(r: &rusqlite::Row) -> rusqlite::Result<Word> {
    Ok(Word {
        id: r.get(0)?,
        word: r.get(1)?,
        pos: r.get(2)?,
        note: r.get(3)?,
        audio_file: r.get(4)?,
        created_at: r.get(5)?,
    })
}

const COLUMNS: &str = "id, word, pos, note, audio_file, created_at";

/// 最新添加的排在前面。
pub fn list_words(conn: &Connection) -> rusqlite::Result<Vec<Word>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM words ORDER BY created_at DESC, id DESC"
    ))?;
    let rows = stmt.query_map([], row_to_word)?;
    rows.collect()
}

pub fn get_word(conn: &Connection, id: i64) -> rusqlite::Result<Option<Word>> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM words WHERE id = ?1"),
        [id],
        row_to_word,
    )
    .optional()
}

#[derive(Debug, PartialEq)]
pub enum AddError {
    Empty,
    Duplicate,
    Db(String),
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AddError::Empty => write!(f, "单词不能为空"),
            AddError::Duplicate => write!(f, "这个单词已经存在"),
            AddError::Db(e) => write!(f, "数据库错误：{e}"),
        }
    }
}

/// 添加单词。单词会去掉首尾空格，大小写不敏感地去重。
pub fn add_word(conn: &Connection, word: &str, pos: &str, note: &str) -> Result<Word, AddError> {
    let word = word.trim();
    if word.is_empty() {
        return Err(AddError::Empty);
    }
    let res = conn.execute(
        "INSERT INTO words (word, pos, note, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![word, pos.trim(), note.trim(), now_secs()],
    );
    match res {
        Ok(_) => {}
        Err(rusqlite::Error::SqliteFailure(e, _))
            if e.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            return Err(AddError::Duplicate)
        }
        Err(e) => return Err(AddError::Db(e.to_string())),
    }
    let id = conn.last_insert_rowid();
    get_word(conn, id)
        .map_err(|e| AddError::Db(e.to_string()))?
        .ok_or_else(|| AddError::Db("插入后读取失败".into()))
}

pub fn set_audio_file(conn: &Connection, id: i64, file: Option<&str>) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE words SET audio_file = ?1 WHERE id = ?2",
        params![file, id],
    )?;
    Ok(())
}

/// 删除单词，返回被删除的记录（调用方据此删掉对应的音频文件）。
pub fn delete_word(conn: &Connection, id: i64) -> rusqlite::Result<Option<Word>> {
    let w = get_word(conn, id)?;
    if w.is_some() {
        conn.execute("DELETE FROM words WHERE id = ?1", [id])?;
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        migrate(&c).unwrap();
        c
    }

    #[test]
    fn migrate_is_idempotent() {
        let c = mem();
        migrate(&c).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
    }

    #[test]
    fn add_list_delete() {
        let c = mem();
        let a = add_word(&c, "  apple ", "n.", "苹果").unwrap();
        assert_eq!(a.word, "apple");
        assert_eq!(a.pos, "n.");
        assert_eq!(a.audio_file, None);
        add_word(&c, "run", "", "").unwrap();
        assert_eq!(list_words(&c).unwrap().len(), 2);

        let deleted = delete_word(&c, a.id).unwrap().unwrap();
        assert_eq!(deleted.word, "apple");
        assert_eq!(list_words(&c).unwrap().len(), 1);
        assert_eq!(delete_word(&c, a.id).unwrap(), None);
    }

    #[test]
    fn rejects_empty_and_duplicate() {
        let c = mem();
        assert_eq!(add_word(&c, "   ", "", ""), Err(AddError::Empty));
        add_word(&c, "Apple", "", "").unwrap();
        assert_eq!(add_word(&c, "apple", "", ""), Err(AddError::Duplicate));
    }

    #[test]
    fn audio_file_roundtrip() {
        let c = mem();
        let w = add_word(&c, "hello", "", "").unwrap();
        set_audio_file(&c, w.id, Some("1.mp3")).unwrap();
        assert_eq!(get_word(&c, w.id).unwrap().unwrap().audio_file.as_deref(), Some("1.mp3"));
        set_audio_file(&c, w.id, None).unwrap();
        assert_eq!(get_word(&c, w.id).unwrap().unwrap().audio_file, None);
    }
}
