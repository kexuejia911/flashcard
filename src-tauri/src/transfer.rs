//! 导入导出的格式转换（纯函数，不碰数据库和文件）。
//!
//! - JSON：完整备份，含复习进度（不含发音文件，导入后会重新下载）
//! - CSV：表格，UTF-8 带 BOM，Excel 能直接打开；表头用中文
//! - 导入 CSV / TXT：有表头就按表头认列；没表头时第 1 列是单词、第 2 列是中文释义

use crate::db::Word;
use crate::srs::{self, Phase, SrsState};
use serde::{Deserialize, Serialize};

pub const BACKUP_APP: &str = "flashcard";
/// 2：复习进度改为 FSRS（stability / difficulty / lastReview / phase / step）；仍能导入 1 版（ease）的备份
pub const BACKUP_VERSION: u32 = 2;

/// 导入 / 导出的一条单词
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    pub word: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
    pub example_zh: String,
    pub note: String,
    pub created_at: Option<i64>,
    /// 复习进度；None 表示新词
    pub review: Option<ReviewBackup>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewBackup {
    pub due_at: i64,
    pub reps: i64,
    pub lapses: i64,
    pub interval_days: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stability: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_review: Option<i64>,
    /// 学习阶段 1/2/3；没有时按间隔和遗忘次数推断
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<i64>,
    /// 1 版备份（SM-2）才有
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ease: Option<f64>,
}

impl ReviewBackup {
    /// 换成调度状态；缺 FSRS 字段时（旧版备份）由 ease 和间隔换算。
    pub fn to_state(&self) -> SrsState {
        let interval_days = self.interval_days.max(0);
        let (s0, d0) = srs::from_sm2(self.ease.unwrap_or(2.5), interval_days);
        SrsState {
            phase: self
                .phase
                .map_or(Phase::infer(interval_days, self.lapses), Phase::from_i64),
            step: self.step.unwrap_or(0).max(0),
            reps: self.reps.max(0),
            lapses: self.lapses.max(0),
            stability: self.stability.filter(|s| *s > 0.0).unwrap_or(s0),
            difficulty: self.difficulty.unwrap_or(d0).clamp(1.0, 10.0),
            interval_days,
            last_review: self.last_review.unwrap_or(self.due_at - interval_days * srs::DAY),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    app: String,
    version: u32,
    exported_at: i64,
    words: Vec<Entry>,
}

impl From<&Word> for Entry {
    fn from(w: &Word) -> Self {
        Entry {
            word: w.word.clone(),
            pos: w.pos.clone(),
            meaning: w.meaning.clone(),
            example: w.example.clone(),
            example_zh: w.example_zh.clone(),
            note: w.note.clone(),
            created_at: Some(w.created_at),
            review: match (w.due_at, &w.srs) {
                (Some(due_at), Some(s)) => Some(ReviewBackup {
                    due_at,
                    reps: s.reps,
                    lapses: s.lapses,
                    interval_days: s.interval_days,
                    stability: Some(s.stability),
                    difficulty: Some(s.difficulty),
                    last_review: Some(s.last_review),
                    phase: Some(s.phase as i64),
                    step: Some(s.step),
                    ease: None,
                }),
                _ => None,
            },
        }
    }
}

// ---------- JSON ----------

pub fn to_json(words: &[Word], now: i64) -> String {
    let backup = Backup {
        app: BACKUP_APP.into(),
        version: BACKUP_VERSION,
        exported_at: now,
        words: words.iter().map(Entry::from).collect(),
    };
    serde_json::to_string_pretty(&backup).expect("序列化不会失败")
}

/// 解析 JSON：本软件的备份文件，或者直接是单词数组。
pub fn parse_json(text: &str) -> Result<Vec<Entry>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("JSON 格式不对：{e}"))?;
    let words = if value.is_array() {
        value
    } else {
        value
            .get("words")
            .cloned()
            .ok_or("JSON 里没有找到 words 列表，不像是本软件导出的备份")?
    };
    let entries: Vec<Entry> =
        serde_json::from_value(words).map_err(|e| format!("JSON 内容不对：{e}"))?;
    Ok(clean(entries))
}

// ---------- CSV ----------

const CSV_HEADERS: [&str; 6] = ["单词", "词性", "中文释义", "英文例句", "例句翻译", "备注"];

pub fn to_csv(words: &[Word]) -> Vec<u8> {
    let mut out = "\u{feff}".as_bytes().to_vec(); // BOM，让 Excel 认出 UTF-8
    {
        let mut w = csv::WriterBuilder::new()
            .terminator(csv::Terminator::CRLF)
            .from_writer(&mut out);
        w.write_record(CSV_HEADERS).expect("写内存不会失败");
        for word in words {
            w.write_record([
                &word.word,
                &word.pos,
                &word.meaning,
                &word.example,
                &word.example_zh,
                &word.note,
            ])
            .expect("写内存不会失败");
        }
        w.flush().expect("写内存不会失败");
    }
    out
}

/// 把文件字节转成文本：去掉 BOM；不是 UTF-8 时按 GBK 解（中文 Windows 上 Excel 另存的 CSV 常是 GBK）。
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::GBK.decode(bytes).0.into_owned(),
    }
}

#[derive(Clone, Copy)]
enum Col {
    Word,
    Pos,
    Meaning,
    Example,
    ExampleZh,
    Note,
}

fn header_col(name: &str) -> Option<Col> {
    let n = name.trim().to_lowercase().replace([' ', '_', '-'], "");
    Some(match n.as_str() {
        "word" | "单词" | "英文" | "英文单词" => Col::Word,
        "pos" | "词性" => Col::Pos,
        "meaning" | "definition" | "释义" | "中文释义" | "中文" | "意思" => Col::Meaning,
        "example" | "例句" | "英文例句" => Col::Example,
        "examplezh" | "例句翻译" | "例句中文" => Col::ExampleZh,
        "note" | "notes" | "备注" => Col::Note,
        _ => return None,
    })
}

/// 解析 CSV / TXT（逗号或 Tab 分隔都行）。
pub fn parse_csv(text: &str) -> Result<Vec<Entry>, String> {
    let first_line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let delimiter = if first_line.contains('\t') && !first_line.contains(',') {
        b'\t'
    } else {
        b','
    };
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());

    let mut rows = Vec::new();
    for rec in reader.records() {
        let rec = rec.map_err(|e| format!("CSV 格式不对：{e}"))?;
        if rec.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        rows.push(rec.iter().map(|c| c.trim().to_string()).collect::<Vec<_>>());
    }
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    // 第一行里能认出"单词"列，就当它是表头
    let header: Vec<Option<Col>> = rows[0].iter().map(|c| header_col(c)).collect();
    let has_header = header.iter().any(|c| matches!(c, Some(Col::Word)));
    let (cols, data) = if has_header {
        (header, &rows[1..])
    } else {
        (vec![Some(Col::Word), Some(Col::Meaning)], &rows[..])
    };

    let entries = data
        .iter()
        .map(|row| {
            let mut e = Entry::default();
            for (cell, col) in row.iter().zip(cols.iter()) {
                let Some(col) = col else { continue };
                let field = match col {
                    Col::Word => &mut e.word,
                    Col::Pos => &mut e.pos,
                    Col::Meaning => &mut e.meaning,
                    Col::Example => &mut e.example,
                    Col::ExampleZh => &mut e.example_zh,
                    Col::Note => &mut e.note,
                };
                *field = cell.clone();
            }
            e
        })
        .collect();
    Ok(clean(entries))
}

/// 去掉空单词、首尾空格，文件内重复的单词只保留第一个（不区分大小写）。
fn clean(entries: Vec<Entry>) -> Vec<Entry> {
    let mut seen = std::collections::HashSet::new();
    entries
        .into_iter()
        .filter_map(|mut e| {
            e.word = e.word.trim().to_string();
            (!e.word.is_empty() && seen.insert(e.word.to_lowercase())).then_some(e)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(w: &str, reviewed: bool) -> Word {
        Word {
            id: 1,
            word: w.into(),
            pos: "n.".into(),
            note: "备注, 带逗号".into(),
            meaning: "n. 苹果\nn. 苹果树".into(),
            example: "He said \"apple\".".into(),
            example_zh: "他说“苹果”。".into(),
            audio_file: Some("1.mp3".into()),
            created_at: 100,
            due_at: reviewed.then_some(5000),
            srs: reviewed.then_some(SrsState {
                phase: Phase::Review,
                step: 0,
                reps: 2,
                lapses: 1,
                stability: 5.5,
                difficulty: 6.0,
                interval_days: 5,
                last_review: 4000,
            }),
        }
    }

    #[test]
    fn json_roundtrip_keeps_progress() {
        let json = to_json(&[word("apple", true), word("pear", false)], 999);
        let entries = parse_json(&json).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], Entry::from(&word("apple", true)));
        let r = entries[0].review.as_ref().unwrap();
        assert_eq!((r.due_at, r.reps, r.lapses, r.interval_days), (5000, 2, 1, 5));
        assert_eq!(r.to_state(), word("apple", true).srs.unwrap());
        assert_eq!(entries[1].review, None);
    }

    #[test]
    fn json_v1_backup_with_ease_still_imports() {
        let json = r#"{"app":"flashcard","version":1,"exportedAt":1,"words":[
            {"word":"old","review":{"dueAt":3000000,"reps":2,"lapses":0,"ease":2.5,"intervalDays":10}}]}"#;
        let st = parse_json(json).unwrap()[0].review.as_ref().unwrap().to_state();
        assert_eq!((st.reps, st.interval_days, st.stability), (2, 10, 10.0));
        assert_eq!(st.last_review, 3000000 - 10 * srs::DAY);
        assert!((st.difficulty - 5.28).abs() < 0.01);
        assert_eq!(st.phase, Phase::Review);
    }

    #[test]
    fn json_accepts_bare_array_with_missing_fields() {
        let entries = parse_json(r#"[{"word":" run "},{"word":"jump","meaning":"跳"},{"word":""}]"#).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].word, "run");
        assert_eq!(entries[1].meaning, "跳");
    }

    #[test]
    fn json_rejects_garbage() {
        assert!(parse_json("not json").is_err());
        assert!(parse_json(r#"{"foo": 1}"#).is_err());
    }

    #[test]
    fn csv_roundtrip() {
        let bytes = to_csv(&[word("apple", true)]);
        assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
        let entries = parse_csv(&decode_text(&bytes)).unwrap();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.word, "apple");
        assert_eq!(e.meaning, "n. 苹果\nn. 苹果树");
        assert_eq!(e.example, "He said \"apple\".");
        assert_eq!(e.note, "备注, 带逗号");
    }

    #[test]
    fn csv_without_header_is_word_then_meaning() {
        let entries = parse_csv("apple,苹果\nbanana\n\n  Apple ,重复的\n").unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].word.as_str(), entries[0].meaning.as_str()), ("apple", "苹果"));
        assert_eq!((entries[1].word.as_str(), entries[1].meaning.as_str()), ("banana", ""));
    }

    #[test]
    fn csv_header_in_any_order_and_english() {
        let entries = parse_csv("Note,Word,Meaning,whatever\nmy note,cat,猫,x\n").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (entries[0].word.as_str(), entries[0].meaning.as_str(), entries[0].note.as_str()),
            ("cat", "猫", "my note")
        );
    }

    #[test]
    fn tab_separated_and_gbk() {
        let (gbk, _, _) = encoding_rs::GBK.encode("单词\t释义\ndog\t狗\n");
        let entries = parse_csv(&decode_text(&gbk)).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].word.as_str(), entries[0].meaning.as_str()), ("dog", "狗"));
    }
}
