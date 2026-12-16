mod achieve;
mod audio;
mod db;
mod ecdict;
mod optimize;
mod srs;
mod transfer;

use db::{QueueItem, Word};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State, ipc::Response, path::BaseDirectory};

struct AppState {
    db: Mutex<Connection>,
    /// 真人发音 mp3 的存放目录：<数据目录>/audio
    audio_dir: PathBuf,
    http: reqwest::Client,
}

impl AppState {
    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.db.lock().map_err(|_| "数据库已锁定".to_string())
    }
}

#[tauri::command]
fn list_words(state: State<'_, AppState>) -> Result<Vec<Word>, String> {
    db::list_words(&*state.conn()?).map_err(|e| e.to_string())
}

/// 添加单词。词性、释义、音标来自离线词库，词库里没有的词不能加。
#[tauri::command]
fn add_word(state: State<'_, AppState>, word: String, note: String) -> Result<Word, String> {
    db::add_word(&*state.conn()?, &word, "", &note).map_err(|e| e.to_string())
}

/// 修改单词；复习进度保留。
#[tauri::command]
fn update_word(
    state: State<'_, AppState>,
    id: i64,
    fields: db::WordFields,
) -> Result<Word, String> {
    db::update_word(&*state.conn()?, id, &fields)
        .map(|(_, after)| after)
        .map_err(|e| e.to_string())
}

/// 丢掉用户改过的词性 / 释义，恢复成词库内容。
#[tauri::command]
fn reset_word_content(state: State<'_, AppState>, id: i64) -> Result<Word, String> {
    db::reset_custom(&*state.conn()?, id).map_err(|e| e.to_string())
}

/// 返回单词真人发音 mp3 的原始字节，前端转成 Blob 播放。
/// 本地没有、且 `download` 为真时，第一次播放才去有道下载并缓存；没有真人发音或下载失败时返回 Err，
/// 前端改用系统语音。查过"没有真人发音"的词会记下来，不会反复请求。
#[tauri::command]
async fn get_audio(
    state: State<'_, AppState>,
    word: String,
    download: bool,
) -> Result<Response, String> {
    let cached = db::audio_entry(&*state.conn()?, &word).map_err(|e| e.to_string())?;
    match cached {
        Some(Some(file)) => {
            let bytes = std::fs::read(state.audio_dir.join(file)).map_err(|e| e.to_string())?;
            return Ok(Response::new(bytes));
        }
        Some(None) => return Err("没有真人发音".into()),
        None if !download => return Err("还没下载真人发音".into()),
        None => {}
    }
    match audio::download(&state.http, &word).await? {
        Some(bytes) => {
            let conn = state.conn()?;
            let id = db::audio_row(&conn, &word).map_err(|e| e.to_string())?;
            let name = format!("{id}.mp3");
            if let Err(e) = std::fs::write(state.audio_dir.join(&name), &bytes) {
                let _ = db::forget_audio(&conn, &word);
                return Err(e.to_string());
            }
            db::set_audio_file(&conn, &word, Some(&name)).map_err(|e| e.to_string())?;
            Ok(Response::new(bytes))
        }
        None => {
            db::audio_row(&*state.conn()?, &word).map_err(|e| e.to_string())?;
            Err("没有真人发音".into())
        }
    }
}

/// 删除单词和它的复习记录、用户写的内容。发音缓存保留。
#[tauri::command]
fn delete_word(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::delete_word(&*state.conn()?, id).map_err(|e| e.to_string())?;
    Ok(())
}

/// 复习队列。`cards` 是设置里选的复习方式（卡片类型）；`scope` 是复习范围：不传是全部，0 是不在任何单词本里的，否则是单词本 id。
#[tauri::command]
fn review_queue(
    state: State<'_, AppState>,
    since: i64,
    until: i64,
    new_limit: Option<i64>,
    cards: Vec<u8>,
    scope: Option<i64>,
) -> Result<Vec<QueueItem>, String> {
    db::review_queue(&*state.conn()?, since, until, new_limit, &cards, scope)
        .map_err(|e| e.to_string())
}

/// 复习统计。`utc_offset` 是本地时区相对 UTC 的秒数，用来按本地日期分天；`cards` 同上。
#[tauri::command]
fn review_stats(
    state: State<'_, AppState>,
    utc_offset: i64,
    cards: Vec<u8>,
) -> Result<db::Stats, String> {
    db::stats(&*state.conn()?, db::now_secs(), utc_offset, &cards).map_err(|e| e.to_string())
}

/// 给单词的某张卡打分（1 重来 / 2 困难 / 3 良好 / 4 简单），返回更新后的单词。
/// `weights` 是自动优化出的 19 个参数（没有就用默认的），`retention` 是目标保持率；
/// `cards` 是设置里选的复习方式，评完分按它判断这个词是不是刚掌握（记下掌握时间）。
#[tauri::command]
fn review_word(
    state: State<'_, AppState>,
    id: i64,
    card: u8,
    rating: u8,
    weights: Option<Vec<f64>>,
    retention: f64,
    cards: Vec<u8>,
) -> Result<Word, String> {
    let r = srs::Rating::from_u8(rating).ok_or_else(|| format!("无效的评分：{rating}"))?;
    if !db::CARD_KINDS.contains(&card) {
        return Err(format!("无效的卡片类型：{card}"));
    }
    let conn = state.conn()?;
    let w = db::get_word(&conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "该单词不存在".to_string())?;
    let now = db::now_secs();
    let prev = w.card(card).map(|c| &c.srs);
    // 抖动的种子：同一个词、同一张卡、第几次复习，撤销后重新评分结果一样
    let reps = prev.map_or(0, |p| p.reps) as u64;
    let seed = (id as u64) << 24 ^ (card as u64) << 16 ^ reps;
    let params = srs::Params::new(weights.as_deref(), retention);
    let (next, due_in) = srs::schedule_fuzzed(&params, prev, r, now, seed);
    db::save_review(&conn, id, card, &next, now + due_in, rating, now)
        .map_err(|e| e.to_string())?;
    db::mark_mastered(&conn, id, &cards, now).map_err(|e| e.to_string())?;
    db::get_word(&conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "该单词不存在".to_string())
}

/// 撤销这张卡最近一次评分。`prev` / `prev_due_at` 是评分前的状态（前端保存的），都为空表示评分前是新卡。
#[tauri::command]
fn undo_review(
    state: State<'_, AppState>,
    id: i64,
    card: u8,
    prev: Option<srs::SrsState>,
    prev_due_at: Option<i64>,
) -> Result<Word, String> {
    let prev = match (&prev, prev_due_at) {
        (Some(s), Some(due)) => Some((s, due)),
        _ => None,
    };
    db::undo_review(&*state.conn()?, id, card, prev).map_err(|e| match e {
        db::WordError::NotFound => "没有可撤销的评分记录".to_string(),
        e => e.to_string(),
    })
}

/// 重置复习进度：变回新词，复习记录保留。
#[tauri::command]
fn reset_progress(state: State<'_, AppState>, id: i64) -> Result<Word, String> {
    db::reset_progress(&*state.conn()?, id).map_err(|e| e.to_string())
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

/// 把单词所在的单词本换成 `books`
#[tauri::command]
fn set_word_books(state: State<'_, AppState>, id: i64, books: Vec<i64>) -> Result<Word, String> {
    db::set_books(&*state.conn()?, id, &books).map_err(|e| e.to_string())
}

/// 单词本和它今天要复习几张卡（参数同 `review_queue`）
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct BookSummary {
    #[serde(flatten)]
    book: db::Book,
    due: usize,
}

#[tauri::command]
fn list_books(
    state: State<'_, AppState>,
    since: i64,
    until: i64,
    new_limit: Option<i64>,
    cards: Vec<u8>,
) -> Result<Vec<BookSummary>, String> {
    let conn = state.conn()?;
    let books = db::list_books(&conn).map_err(|e| e.to_string())?;
    books
        .into_iter()
        .map(|book| {
            let due = db::review_queue(&conn, since, until, new_limit, &cards, Some(book.id))
                .map_err(|e| e.to_string())?
                .len();
            Ok(BookSummary { book, due })
        })
        .collect()
}

#[tauri::command]
fn create_book(state: State<'_, AppState>, name: String) -> Result<db::Book, String> {
    db::create_book(&*state.conn()?, &name, db::now_secs()).map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_book(state: State<'_, AppState>, id: i64, name: String) -> Result<db::Book, String> {
    db::rename_book(&*state.conn()?, id, &name).map_err(|e| e.to_string())
}

/// 删除单词本（单词留着）
#[tauri::command]
fn delete_book(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::delete_book(&*state.conn()?, id).map_err(|e| e.to_string())
}

/// 往单词本里加词，返回单词和是不是新建的
#[tauri::command]
fn add_word_to_book(
    state: State<'_, AppState>,
    book: i64,
    word: String,
) -> Result<(Word, bool), String> {
    db::add_word_to_book(&*state.conn()?, book, &word).map_err(|e| e.to_string())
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
fn import_words(
    state: State<'_, AppState>,
    path: String,
    book: Option<String>,
) -> Result<db::ImportResult, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("读取文件失败：{e}"))?;
    let text = transfer::decode_text(&bytes);
    let entries = if is_ext(&path, "json") {
        transfer::parse_json(&text)?
    } else {
        transfer::parse_csv(&text)?
    };
    if entries.is_empty() {
        return Err("文件中未找到有效单词".into());
    }
    let book = book.as_deref().and_then(db::normalize_book);
    db::import_entries(&*state.conn()?, &entries, db::now_secs(), book.as_deref())
        .map_err(|e| e.to_string())
}

/// 预设单词本（考试词汇）和词数
#[tauri::command]
fn list_presets(state: State<'_, AppState>) -> Result<Vec<db::Preset>, String> {
    db::list_presets(&*state.conn()?).map_err(|e| e.to_string())
}

/// 一键导入预设单词本，单词本名字由前端按界面语言给
#[tauri::command]
fn import_preset(
    state: State<'_, AppState>,
    preset: String,
    book: String,
) -> Result<db::ImportResult, String> {
    let book = db::normalize_book(&book).ok_or_else(|| "单词本名称不能为空".to_string())?;
    db::import_preset(&*state.conn()?, &preset, &book, db::now_secs()).map_err(|e| e.to_string())
}

/// 掌握墙：掌握过的词，最近掌握的在前
#[tauri::command]
fn mastery_list(state: State<'_, AppState>) -> Result<Vec<achieve::Mastery>, String> {
    achieve::mastery_list(&*state.conn()?).map_err(|e| e.to_string())
}

/// 有记录的年份（新的在前），`utc_offset` 同 `review_stats`
#[tauri::command]
fn summary_years(state: State<'_, AppState>, utc_offset: i64) -> Result<Vec<i64>, String> {
    achieve::summary_years(&*state.conn()?, utc_offset).map_err(|e| e.to_string())
}

/// 某一年的年度总结
#[tauri::command]
fn year_summary(
    state: State<'_, AppState>,
    year: i64,
    utc_offset: i64,
) -> Result<achieve::YearSummary, String> {
    achieve::year_summary(&*state.conn()?, year, utc_offset).map_err(|e| e.to_string())
}

/// 成就徽章（挑战类的在前端算）
#[tauri::command]
fn achievements(
    state: State<'_, AppState>,
    utc_offset: i64,
) -> Result<Vec<achieve::Achievement>, String> {
    achieve::achievements(&*state.conn()?, utc_offset).map_err(|e| e.to_string())
}

/// 隔天以上的复习次数（自动优化 FSRS 参数要够 `optimize::MIN_REVIEWS` 次）
#[tauri::command]
fn fsrs_review_count(state: State<'_, AppState>) -> Result<usize, String> {
    let histories = db::review_histories(&*state.conn()?).map_err(|e| e.to_string())?;
    Ok(optimize::eligible_reviews(&histories))
}

/// 条件符合时用复习记录优化 FSRS 参数，不符合返回 None。`last_reviews` 是上次优化时用了多少次复习。
/// 在后台线程里算，不卡界面
#[tauri::command]
async fn auto_optimize(
    state: State<'_, AppState>,
    last_reviews: Option<usize>,
) -> Result<Option<optimize::Optimized>, String> {
    let histories = db::review_histories(&*state.conn()?).map_err(|e| e.to_string())?;
    if !optimize::should_optimize(optimize::eligible_reviews(&histories), last_reviews) {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || optimize::optimize(&histories))
        .await
        .map_err(|e| e.to_string())?
        .map(Some)
        .map_err(|e| e.to_string())
}

/// 开机自启动时带的命令行参数
const AUTOSTART_ARG: &str = "--autostart";

/// 这次是不是开机自启动的
#[tauri::command]
fn launched_at_login() -> bool {
    std::env::args().any(|a| a == AUTOSTART_ARG)
}

/// 显示主窗口并放到最前（从托盘、再次打开软件时）
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 只开一个：缩在托盘时再打开软件，就把已有的窗口叫出来（要第一个注册）
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART_ARG)
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let audio_dir = data_dir.join("audio");
            std::fs::create_dir_all(&audio_dir)?;
            let conn = Connection::open(data_dir.join("flashcard.db"))?;
            db::init_schema(&conn)?;
            // 离线词库随安装包装在程序目录（开发时在 src-tauri/resources/，由 scripts/build_ecdict.py 生成）
            let ecdict = app
                .path()
                .resolve("resources/ecdict.db", BaseDirectory::Resource)?;
            if !ecdict.exists() {
                return Err(format!(
                    "找不到离线词库 {}，请先运行 python scripts/build_ecdict.py",
                    ecdict.display()
                )
                .into());
            }
            db::attach_ecdict(&conn, &ecdict.to_string_lossy())?;
            if conn
                .query_row("SELECT 1 FROM ecdict.preset_word LIMIT 1", [], |_| Ok(()))
                .is_err()
            {
                return Err(format!(
                    "离线词库 {} 是旧版本，请重新运行 python scripts/build_ecdict.py",
                    ecdict.display()
                )
                .into());
            }
            app.manage(AppState {
                db: Mutex::new(conn),
                audio_dir,
                http: audio::http_client(),
            });
            // 窗口一开始是隐藏的（tauri.conf.json 的 visible: false）。
            // 开机自启动时由前端决定：开了托盘就留在托盘，没开就最小化
            if !launched_at_login() {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_words,
            add_word,
            update_word,
            reset_word_content,
            get_audio,
            delete_word,
            review_queue,
            review_word,
            undo_review,
            set_word_flags,
            set_word_books,
            list_books,
            create_book,
            rename_book,
            delete_book,
            add_word_to_book,
            reset_progress,
            review_stats,
            export_words,
            import_words,
            launched_at_login,
            fsrs_review_count,
            list_presets,
            import_preset,
            auto_optimize,
            mastery_list,
            summary_years,
            year_summary,
            achievements
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
