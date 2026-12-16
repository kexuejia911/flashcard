//! 导入导出的格式转换（纯函数，不碰数据库和文件）。
//!
//! - JSON：完整备份，含复习进度（不含发音文件，导入后会重新下载）
//! - CSV：表格，UTF-8 带 BOM，Excel 能直接打开；表头用中文
//! - 导入 CSV / TXT：有表头就按表头认列；没表头时第 1 列是单词、第 2 列是中文释义

use crate::db::Word;
#[cfg(test)]
use crate::db::{BookRef, Card};
use crate::srs::{Phase, SrsState};
use serde::{Deserialize, Serialize};

pub const BACKUP_APP: &str = "flashcard";
/// 第一次发布前格式可以直接改，不做旧版兼容
pub const BACKUP_VERSION: u32 = 1;

/// 导入 / 导出的一条单词
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    pub word: String,
    pub pos: String,
    pub meaning: String,
    pub meaning_en: String,
    pub example: String,
    pub example_zh: String,
    pub note: String,
    pub created_at: Option<i64>,
    /// 各张卡的复习进度；空表示新词
    pub cards: Vec<ReviewBackup>,
    pub suspended: bool,
    pub flagged: bool,
    pub books: Vec<String>,
    /// 第一次掌握的时间（成就里的掌握墙用）
    pub mastered_at: Option<i64>,
}

/// 一张卡的复习进度，字段同 `SrsState`（阶段存数字 1 学习中 / 2 复习 / 3 重新学习）。
/// `card` 是卡片类型（见 `db::CARD_KINDS`），没写就是 0（看英文想中文）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewBackup {
    #[serde(default)]
    pub card: u8,
    pub due_at: i64,
    pub phase: i64,
    pub step: i64,
    pub reps: i64,
    pub lapses: i64,
    pub stability: f64,
    pub difficulty: f64,
    pub interval_days: i64,
    pub last_review: i64,
}

impl ReviewBackup {
    /// 换成调度状态，顺手把明显不合法的值夹到合理范围
    pub fn to_state(&self) -> SrsState {
        SrsState {
            phase: Phase::from_i64(self.phase),
            step: self.step.max(0),
            reps: self.reps.max(0),
            lapses: self.lapses.max(0),
            stability: self.stability.max(0.01),
            difficulty: self.difficulty.clamp(1.0, 10.0),
            interval_days: self.interval_days.max(0),
            last_review: self.last_review,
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
            meaning_en: w.meaning_en.clone(),
            example: w.example.clone(),
            example_zh: w.example_zh.clone(),
            note: w.note.clone(),
            created_at: Some(w.created_at),
            cards: w
                .cards
                .iter()
                .map(|c| ReviewBackup {
                    card: c.card,
                    due_at: c.due_at,
                    phase: c.srs.phase as i64,
                    step: c.srs.step,
                    reps: c.srs.reps,
                    lapses: c.srs.lapses,
                    stability: c.srs.stability,
                    difficulty: c.srs.difficulty,
                    interval_days: c.srs.interval_days,
                    last_review: c.srs.last_review,
                })
                .collect(),
            suspended: w.suspended,
            flagged: w.flagged,
            books: w.books.iter().map(|b| b.name.clone()).collect(),
            mastered_at: w.mastered_at,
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
        serde_json::from_str(text).map_err(|e| format!("JSON 格式无效：{e}"))?;
    let words = if value.is_array() {
        value
    } else {
        value
            .get("words")
            .cloned()
            .ok_or("JSON 中缺少 words 字段，不是有效的本软件备份文件")?
    };
    let entries: Vec<Entry> =
        serde_json::from_value(words).map_err(|e| format!("JSON 数据结构无效：{e}"))?;
    Ok(clean(entries))
}

// ---------- CSV ----------

const CSV_HEADERS: [&str; 8] = [
    "单词",
    "词性",
    "中文释义",
    "英文释义",
    "英文例句",
    "例句翻译",
    "备注",
    "单词本",
];

/// 一个词在几个单词本里时，表格里一格用的分隔符
const BOOK_SEPARATORS: [char; 5] = [',', ';', '，', '；', '、'];

/// 把一格里的几个单词本拆开（逗号、分号、顿号都行）
pub fn split_books(cell: &str) -> Vec<String> {
    cell.split(BOOK_SEPARATORS)
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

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
                &word.meaning_en,
                &word.example,
                &word.example_zh,
                &word.note,
                &word
                    .books
                    .iter()
                    .map(|b| b.name.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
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
    MeaningEn,
    Example,
    ExampleZh,
    Note,
    Books,
}

fn header_col(name: &str) -> Option<Col> {
    let n = name.trim().to_lowercase().replace([' ', '_', '-'], "");
    Some(match n.as_str() {
        "word" | "单词" | "英文" | "英文单词" => Col::Word,
        "pos" | "词性" => Col::Pos,
        "meaning" | "释义" | "中文释义" | "中文" | "意思" => Col::Meaning,
        "meaningen" | "definition" | "英文释义" | "英英释义" => Col::MeaningEn,
        "example" | "例句" | "英文例句" => Col::Example,
        "examplezh" | "例句翻译" | "例句中文" => Col::ExampleZh,
        "note" | "notes" | "备注" => Col::Note,
        "book" | "books" | "wordlist" | "wordlists" | "list" | "lists" | "单词本" => Col::Books,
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
        let rec = rec.map_err(|e| format!("CSV 格式无效：{e}"))?;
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
                if let Col::Books = col {
                    e.books = split_books(cell);
                    continue;
                }
                let field = match col {
                    Col::Word => &mut e.word,
                    Col::Pos => &mut e.pos,
                    Col::Meaning => &mut e.meaning,
                    Col::MeaningEn => &mut e.meaning_en,
                    Col::Example => &mut e.example,
                    Col::ExampleZh => &mut e.example_zh,
                    Col::Note => &mut e.note,
                    Col::Books => unreachable!(),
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

    fn srs() -> SrsState {
        SrsState {
            phase: Phase::Review,
            step: 0,
            reps: 2,
            lapses: 1,
            stability: 5.5,
            difficulty: 6.0,
            interval_days: 5,
            last_review: 4000,
        }
    }

    fn word(w: &str, reviewed: bool) -> Word {
        Word {
            id: 1,
            word: w.into(),
            pos: "n.".into(),
            note: "备注, 带逗号".into(),
            meaning_en: "n. a red fruit".into(),
            meaning: "n. 苹果\nn. 苹果树".into(),
            example: "He said \"apple\".".into(),
            example_zh: "他说“苹果”。".into(),
            audio_file: Some("1.mp3".into()),
            phonetic: "ˈæpl".into(),
            customized: false,
            created_at: 100,
            // 学过的：看英文想中文、听发音拼写两张卡有进度
            cards: if reviewed {
                [0, 3]
                    .into_iter()
                    .map(|card| Card {
                        card,
                        due_at: 5000 + card as i64,
                        srs: srs(),
                    })
                    .collect()
            } else {
                Vec::new()
            },
            suspended: reviewed,
            flagged: !reviewed,
            books: vec![
                BookRef {
                    id: 1,
                    name: "四级".into(),
                },
                BookRef {
                    id: 2,
                    name: "水果".into(),
                },
            ],
            mastered_at: reviewed.then_some(4500),
        }
    }

    #[test]
    fn json_roundtrip_keeps_progress() {
        let json = to_json(&[word("apple", true), word("pear", false)], 999);
        let entries = parse_json(&json).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], Entry::from(&word("apple", true)));
        let cards = &entries[0].cards;
        assert_eq!(
            cards.iter().map(|r| (r.card, r.due_at)).collect::<Vec<_>>(),
            vec![(0, 5000), (3, 5003)]
        );
        let r = &cards[0];
        assert_eq!((r.reps, r.lapses, r.interval_days), (2, 1, 5));
        assert_eq!(r.to_state(), srs());
        assert!(entries[1].cards.is_empty());
        assert_eq!(
            (entries[0].mastered_at, entries[1].mastered_at),
            (Some(4500), None)
        );
        assert!(entries[0].suspended && !entries[0].flagged);
        assert!(!entries[1].suspended && entries[1].flagged);
    }

    #[test]
    fn json_accepts_bare_array_with_missing_fields() {
        let entries =
            parse_json(r#"[{"word":" run "},{"word":"jump","meaning":"跳"},{"word":""}]"#).unwrap();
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
        assert_eq!(e.meaning_en, "n. a red fruit");
        assert_eq!(e.example, "He said \"apple\".");
        assert_eq!(e.note, "备注, 带逗号");
        assert_eq!(e.books, vec!["四级", "水果"]);
    }

    #[test]
    fn csv_books_column_splits_on_separators() {
        let entries = parse_csv(
            "单词,单词本
cat,\"动物, 宠物；第一课\"
dog,
",
        )
        .unwrap();
        assert_eq!(entries[0].books, vec!["动物", "宠物", "第一课"]);
        assert!(entries[1].books.is_empty());
    }

    #[test]
    fn csv_without_header_is_word_then_meaning() {
        let entries = parse_csv("apple,苹果\nbanana\n\n  Apple ,重复的\n").unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            (entries[0].word.as_str(), entries[0].meaning.as_str()),
            ("apple", "苹果")
        );
        assert_eq!(
            (entries[1].word.as_str(), entries[1].meaning.as_str()),
            ("banana", "")
        );
    }

    #[test]
    fn csv_header_in_any_order_and_english() {
        let entries = parse_csv("Note,Word,Meaning,whatever\nmy note,cat,猫,x\n").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (
                entries[0].word.as_str(),
                entries[0].meaning.as_str(),
                entries[0].note.as_str()
            ),
            ("cat", "猫", "my note")
        );
    }

    #[test]
    fn tab_separated_and_gbk() {
        let (gbk, _, _) = encoding_rs::GBK.encode("单词\t释义\ndog\t狗\n");
        let entries = parse_csv(&decode_text(&gbk)).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (entries[0].word.as_str(), entries[0].meaning.as_str()),
            ("dog", "狗")
        );
    }
}
