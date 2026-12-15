mod audio;
mod db;
mod dict;
mod srs;
mod transfer;

use db::Word;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State, ipc::Response};

struct AppState {
    db: Mutex<Connection>,
    /// 真人发音 mp3 的存放目录：<数据目录>/audio
    audio_dir: PathBuf,
    http: reqwest::Client,
}

impl AppState {
    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.db.lock().map_err(|_| "数据库被锁住了".to_string())
    }
}

fn get(conn: &Connection, id: i64) -> Result<Word, String> {
    db::get_word(conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())
}

/// 联网补全单词缺的内容：真人发音、中文释义、例句（只补空着的，不覆盖已有内容）。
/// 全部失败且什么都没补上时返回 Err（通常是没联网）。
async fn complete(state: &AppState, w: &Word) -> Result<Word, String> {
    let mut errors = Vec::new();

    if w.audio_file.is_none() {
        match audio::download(&state.http, &w.word).await {
            Ok(Some(bytes)) => {
                let name = format!("{}.mp3", w.id);
                std::fs::write(state.audio_dir.join(&name), bytes).map_err(|e| e.to_string())?;
                db::set_audio_file(&*state.conn()?, w.id, Some(&name))
                    .map_err(|e| e.to_string())?;
            }
            Ok(None) => {}
            Err(e) => errors.push(format!("发音：{e}")),
        }
    }

    if w.meaning.is_empty() || w.example.is_empty() {
        match dict::lookup(&state.http, &w.word).await {
            Ok(Some(info)) => {
                db::fill_dict(&*state.conn()?, w.id, &info).map_err(|e| e.to_string())?
            }
            Ok(None) => {}
            Err(e) => errors.push(format!("释义：{e}")),
        }
    }

    let updated = get(&*state.conn()?, w.id)?;
    if !errors.is_empty() && updated == *w {
        return Err(errors.join("；"));
    }
    Ok(updated)
}

#[tauri::command]
fn list_words(state: State<'_, AppState>) -> Result<Vec<Word>, String> {
    db::list_words(&*state.conn()?).map_err(|e| e.to_string())
}

/// 添加单词；联网时自动补全词性、释义、例句、发音，失败不影响添加。
#[tauri::command]
async fn add_word(state: State<'_, AppState>, word: String, note: String) -> Result<Word, String> {
    let w = {
        let conn = state.conn()?;
        db::add_word(&conn, &word, "", &note).map_err(|e| e.to_string())?
    };
    Ok(complete(&state, &w).await.unwrap_or(w))
}

/// 修改单词；复习进度保留。
/// 拼写变了（忽略大小写）时：旧发音作废；这次没被手动改过的释义 / 例句也作废；然后联网补全。
#[tauri::command]
async fn update_word(
    state: State<'_, AppState>,
    id: i64,
    fields: db::WordFields,
) -> Result<Word, String> {
    let (before, after) = {
        let conn = state.conn()?;
        db::update_word(&conn, id, &fields).map_err(|e| e.to_string())?
    };
    if before.word.to_lowercase() == after.word.to_lowercase() {
        return Ok(after);
    }

    if let Some(file) = &before.audio_file {
        let _ = std::fs::remove_file(state.audio_dir.join(file));
        db::set_audio_file(&*state.conn()?, id, None).map_err(|e| e.to_string())?;
    }
    let stale_meaning = after.meaning == before.meaning;
    let stale_example = after.example == before.example && after.example_zh == before.example_zh;
    if stale_meaning || stale_example {
        let cleared = db::WordFields {
            word: after.word.clone(),
            pos: after.pos.clone(),
            note: after.note.clone(),
            meaning: if stale_meaning {
                String::new()
            } else {
                after.meaning.clone()
            },
            example: if stale_example {
                String::new()
            } else {
                after.example.clone()
            },
            example_zh: if stale_example {
                String::new()
            } else {
                after.example_zh.clone()
            },
        };
        db::update_word(&*state.conn()?, id, &cleared).map_err(|e| e.to_string())?;
    }
    let after = get(&*state.conn()?, id)?;
    Ok(complete(&state, &after).await.unwrap_or(after))
}

/// 手动联网补全（例如添加时没联网，或老单词还没有释义 / 例句）。
#[tauri::command]
async fn complete_word(state: State<'_, AppState>, id: i64) -> Result<Word, String> {
    let w = get(&*state.conn()?, id)?;
    complete(&state, &w)
        .await
        .map_err(|e| format!("联网补全失败（可能没联网）：{e}"))
}

/// 返回本地 mp3 的原始字节，前端转成 Blob 播放。
#[tauri::command]
fn get_audio(state: State<'_, AppState>, id: i64) -> Result<Response, String> {
    let w = db::get_word(&*state.conn()?, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())?;
    let file = w.audio_file.ok_or_else(|| "没有真人发音".to_string())?;
    let bytes = std::fs::read(state.audio_dir.join(file)).map_err(|e| e.to_string())?;
    Ok(Response::new(bytes))
}

#[tauri::command]
fn delete_word(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let deleted = db::delete_word(&*state.conn()?, id).map_err(|e| e.to_string())?;
    if let Some(file) = deleted.and_then(|w| w.audio_file) {
        let _ = std::fs::remove_file(state.audio_dir.join(file));
    }
    Ok(())
}

/// 取待复习队列。`until` 由前端传入（通常是本地时间今天结束的时刻），
/// 这样今天内到期的词今天都能复习到。
#[tauri::command]
fn review_queue(
    state: State<'_, AppState>,
    since: i64,
    until: i64,
    new_limit: Option<i64>,
) -> Result<Vec<Word>, String> {
    db::review_queue(&*state.conn()?, since, until, new_limit).map_err(|e| e.to_string())
}

/// 复习统计。`utc_offset` 是本地时区相对 UTC 的秒数，用来按本地日期分天。
#[tauri::command]
fn review_stats(state: State<'_, AppState>, utc_offset: i64) -> Result<db::Stats, String> {
    db::stats(&*state.conn()?, db::now_secs(), utc_offset).map_err(|e| e.to_string())
}

/// 给单词打分（1 重来 / 2 困难 / 3 良好 / 4 简单），返回更新后的单词。
#[tauri::command]
fn review_word(state: State<'_, AppState>, id: i64, rating: u8) -> Result<Word, String> {
    let r = srs::Rating::from_u8(rating).ok_or_else(|| format!("无效的评分：{rating}"))?;
    let conn = state.conn()?;
    let w = db::get_word(&conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())?;
    let now = db::now_secs();
    let (next, due_in) = srs::schedule(w.srs.as_ref(), r, now);
    db::save_review(&conn, id, &next, now + due_in, rating, now).map_err(|e| e.to_string())?;
    db::get_word(&conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())
}

/// 撤销这个词最近一次评分。`prev` / `prev_due_at` 是评分前的状态（前端保存的），都为空表示评分前是新词。
#[tauri::command]
fn undo_review(
    state: State<'_, AppState>,
    id: i64,
    prev: Option<srs::SrsState>,
    prev_due_at: Option<i64>,
) -> Result<Word, String> {
    let prev = match (&prev, prev_due_at) {
        (Some(s), Some(due)) => Some((s, due)),
        _ => None,
    };
    db::undo_review(&*state.conn()?, id, prev).map_err(|e| match e {
        db::WordError::NotFound => "没有可以撤销的评分".to_string(),
        e => e.to_string(),
    })
}

/// 暂停 / 恢复、加星标 / 取消星标（不传的不改）
#[tauri::command]
fn set_word_flags(
    state: State<'_, AppState>,
    id: i64,
    suspended: Option<bool>,
    flagged: Option<bool>,
) -> Result<Word, String> {
    db::set_flags(&*state.conn()?, id, suspended, flagged).map_err(|e| e.to_string())
}

fn is_ext(path: &str, ext: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// 导出全部单词。按扩展名决定格式：.json 完整备份（含复习进度），.csv 表格。返回导出的单词数。
#[tauri::command]
fn export_words(state: State<'_, AppState>, path: String) -> Result<usize, String> {
    let words = db::list_words(&*state.conn()?).map_err(|e| e.to_string())?;
    let bytes = if is_ext(&path, "csv") {
        transfer::to_csv(&words)
    } else {
        transfer::to_json(&words, db::now_secs()).into_bytes()
    };
    std::fs::write(&path, bytes).map_err(|e| format!("写入文件失败：{e}"))?;
    Ok(words.len())
}

/// 从文件导入单词：.json 是备份文件，其他（.csv / .txt）按表格解析。已存在的单词跳过。
#[tauri::command]
fn import_words(state: State<'_, AppState>, path: String) -> Result<db::ImportResult, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("读取文件失败：{e}"))?;
    let text = transfer::decode_text(&bytes);
    let entries = if is_ext(&path, "json") {
        transfer::parse_json(&text)?
    } else {
        transfer::parse_csv(&text)?
    };
    if entries.is_empty() {
        return Err("文件里没有找到单词".into());
    }
    db::import_entries(&*state.conn()?, &entries, db::now_secs()).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let audio_dir = data_dir.join("audio");
            std::fs::create_dir_all(&audio_dir)?;
            let conn = Connection::open(data_dir.join("flashcard.db"))?;
            db::init_schema(&conn)?;
            app.manage(AppState {
                db: Mutex::new(conn),
                audio_dir,
                http: audio::http_client(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_words,
            add_word,
            update_word,
            complete_word,
            get_audio,
            delete_word,
            review_queue,
            review_word,
            undo_review,
            set_word_flags,
            review_stats,
            export_words,
            import_words
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
