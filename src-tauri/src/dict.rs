//! 从有道词典网页版的 JSON 接口取中文释义和双语例句。
//! 注：非官方 API，拿不到时字段留空即可，不影响其他功能。

use serde_json::Value;

const DICT_API: &str = "https://dict.youdao.com/jsonapi_s?doctype=json&jsonversion=4&q=";
/// 每个词性最多保留几个义项（像 run 这种词有几十个）
const MAX_SENSES_PER_POS: usize = 3;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DictInfo {
    /// 词性，如 "v. n."
    pub pos: String,
    /// 中文释义，每个词性一行，如 "v. 跑，奔跑；参加（赛跑）"
    pub meaning: String,
    /// 英文例句
    pub example: String,
    /// 例句的中文翻译
    pub example_zh: String,
}

impl DictInfo {
    fn is_empty(&self) -> bool {
        self.meaning.is_empty() && self.example.is_empty()
    }
}

/// 查词。`Ok(None)` 表示词典里没有这个词；`Err` 表示网络等错误。
pub async fn lookup(client: &reqwest::Client, word: &str) -> Result<Option<DictInfo>, String> {
    let url = format!("{DICT_API}{}", crate::audio::urlencode(word));
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("词典接口返回 {}", resp.status()));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("词典返回格式异常：{e}"))?;
    Ok(parse(&json))
}

/// 从词典 JSON 中提取释义和例句（纯函数，便于单测）。
pub fn parse(json: &Value) -> Option<DictInfo> {
    let mut info = DictInfo::default();

    // ec.word 一般是对象，旧版本接口里是数组
    let word = match json.pointer("/ec/word") {
        Some(Value::Array(a)) => a.first(),
        other => other,
    };
    if let Some(trs) = word.and_then(|w| w.get("trs")).and_then(Value::as_array) {
        let mut poses = Vec::new();
        let mut lines = Vec::new();
        for tr in trs {
            let pos = tr.get("pos").and_then(Value::as_str).unwrap_or("").trim();
            let tran = tr.get("tran").and_then(Value::as_str).unwrap_or("");
            // 跳过人名、地名之类的条目（pos 形如"【名】"）
            if pos.starts_with('【') || tran.contains("（人名）") {
                continue;
            }
            let tran = shorten(tran);
            if tran.is_empty() {
                continue;
            }
            if pos.is_empty() {
                lines.push(tran);
            } else {
                if !poses.contains(&pos) {
                    poses.push(pos);
                }
                lines.push(format!("{pos} {tran}"));
            }
        }
        info.pos = poses.join(" ");
        info.meaning = lines.join("\n");
    }

    // 双语例句：挑最短的一句，方便记
    if let Some(pairs) = json
        .pointer("/blng_sents_part/sentence-pair")
        .and_then(Value::as_array)
    {
        let best = pairs
            .iter()
            .filter_map(|p| {
                let en = p.get("sentence").and_then(Value::as_str)?.trim();
                let zh = p
                    .get("sentence-translation")
                    .and_then(Value::as_str)?
                    .trim();
                (!en.is_empty()).then_some((en, zh))
            })
            .min_by_key(|(en, _)| en.chars().count());
        if let Some((en, zh)) = best {
            info.example = en.to_string();
            info.example_zh = zh.to_string();
        }
    }

    (!info.is_empty()).then_some(info)
}

/// 只保留前几个义项；义项里"：解释说明"的部分去掉。
fn shorten(tran: &str) -> String {
    tran.split('；')
        .map(|s| s.split('：').next().unwrap_or("").trim())
        .filter(|s| !s.is_empty())
        .take(MAX_SENSES_PER_POS)
        .collect::<Vec<_>>()
        .join("；")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_meaning_and_shortest_example() {
        let j = json!({
            "ec": { "word": { "trs": [
                { "pos": "v.", "tran": "跑，奔跑；参加（赛跑）；跑垒；奔忙" },
                { "pos": "n.", "tran": "跑步，赛跑" },
                { "pos": "【名】", "tran": "（Run）（塞）鲁恩（人名）" }
            ]}},
            "blng_sents_part": { "sentence-pair": [
                { "sentence": "Let her run wild in the garden.", "sentence-translation": "让她在花园里尽情奔跑吧。" },
                { "sentence": "I run daily.", "sentence-translation": "我每天跑步。" }
            ]}
        });
        let info = parse(&j).unwrap();
        assert_eq!(info.pos, "v. n.");
        assert_eq!(
            info.meaning,
            "v. 跑，奔跑；参加（赛跑）；跑垒\nn. 跑步，赛跑"
        );
        assert_eq!(info.example, "I run daily.");
        assert_eq!(info.example_zh, "我每天跑步。");
    }

    #[test]
    fn strips_explanations_after_colon() {
        let j = json!({ "ec": { "word": { "trs": [
            { "pos": "n.", "tran": "冰淇淋，雪糕：一种冷冻甜点；一客出售的冰淇淋" }
        ]}}});
        assert_eq!(
            parse(&j).unwrap().meaning,
            "n. 冰淇淋，雪糕；一客出售的冰淇淋"
        );
    }

    #[test]
    fn accepts_array_word_and_missing_pos() {
        let j = json!({ "ec": { "word": [ { "trs": [ { "tran": "你好" } ] } ] } });
        let info = parse(&j).unwrap();
        assert_eq!(info.meaning, "你好");
        assert_eq!(info.pos, "");
        assert_eq!(info.example, "");
    }

    #[test]
    fn none_for_unknown_word() {
        assert_eq!(parse(&json!({ "input": "qwzxv", "lang": "eng" })), None);
        assert_eq!(parse(&json!({ "ec": { "word": { "trs": null } } })), None);
    }
}
