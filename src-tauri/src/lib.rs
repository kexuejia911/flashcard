mod audio;
mod db;
mod srs;

use db::Word;
use serde::Serialize;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{ipc::Response, Manager, State};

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

/// 下载真人发音并存到本地。词典里没有该词时原样返回；网络错误时返回 Err。
async fn fetch_and_store(state: &AppState, w: &Word) -> Result<Word, String> {
    let Some(bytes) = audio::download(&state.http, &w.word).await? else {
        return Ok(w.clone());
    };
    let name = format!("{}.mp3", w.id);
    std::fs::write(state.audio_dir.join(&name), bytes).map_err(|e| e.to_string())?;
    let conn = state.conn()?;
    db::set_audio_file(&conn, w.id, Some(&name)).map_err(|e| e.to_string())?;
    db::get_word(&conn, w.id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())
}

#[tauri::command]
fn list_words(state: State<'_, AppState>) -> Result<Vec<Word>, String> {
    db::list_words(&*state.conn()?).map_err(|e| e.to_string())
}

/// 添加单词；联网时顺带下载真人发音，下载失败不影响添加。
#[tauri::command]
async fn add_word(
    state: State<'_, AppState>,
    word: String,
    pos: String,
    note: String,
) -> Result<Word, String> {
    let w = {
        let conn = state.conn()?;
        db::add_word(&conn, &word, &pos, &note).map_err(|e| e.to_string())?
    };
    Ok(fetch_and_store(&state, &w).await.unwrap_or(w))
}

/// 修改单词。拼写变了（忽略大小写）时旧发音作废，并尝试下载新发音；复习进度保留。
#[tauri::command]
async fn update_word(
    state: State<'_, AppState>,
    id: i64,
    word: String,
    pos: String,
    note: String,
) -> Result<Word, String> {
    let (before, after) = {
        let conn = state.conn()?;
        db::update_word(&conn, id, &word, &pos, &note).map_err(|e| e.to_string())?
    };
    if before.word.to_lowercase() == after.word.to_lowercase() {
        return Ok(after);
    }
    if let Some(file) = &before.audio_file {
        let _ = std::fs::remove_file(state.audio_dir.join(file));
        db::set_audio_file(&*state.conn()?, id, None).map_err(|e| e.to_string())?;
    }
    let cleared = Word { audio_file: None, ..after };
    Ok(fetch_and_store(&state, &cleared).await.unwrap_or(cleared))
}

/// 手动重新获取真人发音（例如添加时没联网）。
#[tauri::command]
async fn fetch_audio(state: State<'_, AppState>, id: i64) -> Result<Word, String> {
    let w = db::get_word(&*state.conn()?, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())?;
    fetch_and_store(&state, &w)
        .await
        .map_err(|e| format!("获取发音失败（可能没联网）：{e}"))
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

/// 复习队列里的一项：单词 + 四个评分按钮各自"多久后再出现"（秒）。
#[derive(Serialize)]
struct ReviewItem {
    word: Word,
    previews: [i64; 4],
}

impl From<Word> for ReviewItem {
    fn from(word: Word) -> Self {
        let previews = srs::previews(word.srs.as_ref());
        ReviewItem { word, previews }
    }
}

/// 取待复习队列。`until` 由前端传入（通常是本地时间今天结束的时刻），
/// 这样今天内到期的词今天都能复习到。
#[tauri::command]
fn review_queue(state: State<'_, AppState>, until: i64) -> Result<Vec<ReviewItem>, String> {
    let words = db::review_queue(&*state.conn()?, until).map_err(|e| e.to_string())?;
    Ok(words.into_iter().map(ReviewItem::from).collect())
}

/// 给单词打分（1 重来 / 2 困难 / 3 良好 / 4 简单），返回更新后的单词。
#[tauri::command]
fn review_word(state: State<'_, AppState>, id: i64, rating: u8) -> Result<ReviewItem, String> {
    let r = srs::Rating::from_u8(rating).ok_or_else(|| format!("无效的评分：{rating}"))?;
    let conn = state.conn()?;
    let w = db::get_word(&conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())?;
    let (next, due_in) = srs::schedule(w.srs.as_ref(), r);
    let now = db::now_secs();
    db::save_review(&conn, id, &next, now + due_in, rating, now).map_err(|e| e.to_string())?;
    let updated = db::get_word(&conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "单词不存在".to_string())?;
    Ok(updated.into())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let audio_dir = data_dir.join("audio");
            std::fs::create_dir_all(&audio_dir)?;
            let conn = Connection::open(data_dir.join("flashcard.db"))?;
            db::migrate(&conn)?;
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
            fetch_audio,
            get_audio,
            delete_word,
            review_queue,
            review_word
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
