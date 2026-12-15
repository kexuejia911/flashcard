//! 离线词库 ECDICT（https://github.com/skywind3000/ECDICT，MIT 协议）的内容整理。
//! 词库文件 resources/ecdict.db 由 scripts/build_ecdict.py 生成，这里只放纯函数，方便单测。

/// 每个词性最多保留几个义项
const MAX_SENSES: usize = 4;

/// 把 ECDICT 的原始释义整理成 (词性, 释义)。
/// - 每行一个词性，如 "n. 苹果, 家伙"；"a." 换成 "adj."，"ad." 换成 "adv."
/// - 有带词性的行时，丢掉其他行（"[计] …" 这类专业释义、"run的过去式" 这类说明）；
///   都没有词性时保留普通行；只剩 "[网络] …" 这种时去掉方括号标记再用
/// - 每行最多保留 4 个义项，用"；"分隔
/// - 词性汇总去重，vt. / vi. 合并成 v.，如 "n. v. adj."
pub fn format(translation: &str) -> (String, String) {
    let lines: Vec<&str> = translation
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let with_pos: Vec<(&str, &str)> = lines.iter().filter_map(|l| split_pos(l)).collect();

    let mut pos_list: Vec<&str> = Vec::new();
    let meaning_lines: Vec<String> = if !with_pos.is_empty() {
        with_pos
            .iter()
            .map(|(p, rest)| {
                let p = normalize_pos(p);
                let summary = match p {
                    "vt." | "vi." => "v.",
                    p => p,
                };
                if !pos_list.contains(&summary) {
                    pos_list.push(summary);
                }
                format!("{p} {}", senses(rest))
            })
            .collect()
    } else {
        let plain: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| !l.starts_with('['))
            .collect();
        let chosen: Vec<&str> = if plain.is_empty() {
            lines.iter().map(|l| strip_tag(l)).collect()
        } else {
            plain
        };
        let mut out: Vec<String> = Vec::new();
        for l in chosen {
            let s = senses(l);
            if !s.is_empty() && !out.contains(&s) {
                out.push(s);
            }
        }
        out
    };
    (pos_list.join(" "), meaning_lines.join("\n"))
}

/// 英文释义每个词性最多保留几个义项
const MAX_SENSES_EN: usize = 3;

/// 把 ECDICT 的英文释义（主要来自 WordNet）整理成每个词性一行，如 "n. sense one; sense two"。
/// - 词性写法不统一（"n" / "n." / "a" / "s." / "r" …），统一成 n. / v. / adj. / adv. 等，同一词性合并成一行
/// - 以空白开头的行是上一行的续行；以 ">" 开头的是例子，丢掉
/// - 有带词性的行时只留这些；都没有时保留前两行（如 "plural of apple"）
pub fn format_en(definition: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for l in definition.lines() {
        let l = l.trim_end();
        if l.trim().is_empty() || l.starts_with('>') {
            continue;
        }
        match lines.last_mut() {
            Some(prev) if l.starts_with(char::is_whitespace) => {
                prev.push(' ');
                prev.push_str(l.trim());
            }
            _ => lines.push(l.trim().to_string()),
        }
    }

    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for l in &lines {
        let Some((head, rest)) = l.split_once(' ') else {
            continue;
        };
        let Some(pos) = en_pos(head) else { continue };
        let sense = rest.trim();
        if sense.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(p, _)| *p == pos) {
            Some((_, senses)) => {
                if senses.len() < MAX_SENSES_EN && !senses.contains(&sense) {
                    senses.push(sense);
                }
            }
            None => groups.push((pos, vec![sense])),
        }
    }
    if groups.is_empty() {
        return lines.into_iter().take(2).collect::<Vec<_>>().join("\n");
    }
    groups
        .iter()
        .map(|(p, senses)| format!("{p} {}", senses.join("; ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 英文释义开头的词性标记 → 统一写法；不是词性返回 None
fn en_pos(head: &str) -> Option<&'static str> {
    Some(match head.trim_end_matches('.') {
        "n" => "n.",
        "v" => "v.",
        "vt" => "vt.",
        "vi" => "vi.",
        "a" | "s" | "adj" => "adj.",
        "r" | "adv" => "adv.",
        "prep" => "prep.",
        "conj" => "conj.",
        "pron" => "pron.",
        "interj" | "int" => "int.",
        _ => return None,
    })
}

/// "n. 苹果" → Some(("n.", "苹果"))；开头不是词性就返回 None
fn split_pos(line: &str) -> Option<(&str, &str)> {
    let (head, rest) = line.split_once(' ')?;
    let is_pos = head.len() <= 6
        && head.ends_with('.')
        && head[..head.len() - 1]
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '.');
    (is_pos && head.len() > 1).then(|| (head, rest.trim()))
}

fn normalize_pos(p: &str) -> &str {
    match p {
        "a." => "adj.",
        "ad." => "adv.",
        p => p,
    }
}

/// 去掉开头的 "[网络] " 这类标记
fn strip_tag(line: &str) -> &str {
    match line.split_once(']') {
        Some((_, rest)) if line.starts_with('[') => rest.trim(),
        _ => line,
    }
}

/// 义项用 ", "（逗号加空格）或 "；" 分隔，保留前几个，用"；"连起来。
/// 括号里不带空格的逗号（如"使(马,鹰等)戴头罩"）不拆。
fn senses(text: &str) -> String {
    text.replace(", ", "；")
        .split(['；', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(MAX_SENSES)
        .collect::<Vec<_>>()
        .join("；")
}

/// ECDICT 的音标用 ' 和 , 表示重音、ә 表示弱读，换成常见写法：'æpl → ˈæpl
pub fn phonetic(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| match c {
            '\'' => 'ˈ',
            ',' => 'ˌ',
            'ә' => 'ə',
            c => c,
        })
        .collect()
}

/// 编辑距离（按字符，相邻两个字母对调也算一步，如 recieve → receive），用来给拼错的词找候选
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    // d[i][j]：a 的前 i 个字符变成 b 的前 j 个字符要几步
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j - 1] + cost)
                .min(d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_pos_lines_and_drops_tags() {
        let (pos, meaning) = format("n. 苹果, 家伙\n[医] 苹果");
        assert_eq!((pos.as_str(), meaning.as_str()), ("n.", "n. 苹果；家伙"));

        let raw = "n. 跑, 赛跑, 奔跑, 奔跑的路程, 趋向\nvi. 跑, 奔跑\nvt. 使跑, 参赛\na. 熔化的\nrun的过去式和过去分词\n[计] 运行";
        let (pos, meaning) = format(raw);
        assert_eq!(pos, "n. v. adj.");
        assert_eq!(
            meaning,
            "n. 跑；赛跑；奔跑；奔跑的路程\nvi. 跑；奔跑\nvt. 使跑；参赛\nadj. 熔化的"
        );
        assert_eq!(format("ad. 明亮地").0, "adv.");
        assert_eq!(
            format("v. 覆盖；使(马,鹰等)戴头罩").1,
            "v. 覆盖；使(马,鹰等)戴头罩"
        );
    }

    #[test]
    fn keeps_plain_lines_when_no_pos() {
        assert_eq!(format("run的过去式").1, "run的过去式");
        assert_eq!(
            format("冰淇淋\n[化] 冰淇淋"),
            (String::new(), "冰淇淋".into())
        );
        assert_eq!(format("[网络] 甲板间；二层舱").1, "甲板间；二层舱");
        assert_eq!(format("[经] 取消\n[网络] 取消").1, "取消");
    }

    #[test]
    fn does_not_mistake_text_for_pos() {
        // "e.g." 之类不在开头时不算；没有空格的也不算
        assert_eq!(split_pos("abc. def"), Some(("abc.", "def")));
        assert_eq!(split_pos("苹果. 好"), None);
        assert_eq!(split_pos("n.苹果"), None);
        assert_eq!(split_pos("hello world"), None);
    }

    #[test]
    fn formats_english_definition() {
        let raw = "n. the trait of lacking restraint\nv. forsake, leave behind\nv. give up\nv. stop maintaining\nv. leave someone\n> an example";
        assert_eq!(
            format_en(raw),
            "n. the trait of lacking restraint\nv. forsake, leave behind; give up; stop maintaining"
        );
        assert_eq!(
            format_en("a of or relating to abasia\ns having inherent ability\nr at or near"),
            "adj. of or relating to abasia; having inherent ability\nadv. at or near"
        );
        // 续行接到上一行；没有词性的行在有词性行时丢掉
        assert_eq!(
            format_en("imp. & p. p. of Abase\na. Borne lower than usual,\n   as a fess."),
            "adj. Borne lower than usual, as a fess."
        );
        assert_eq!(format_en("plural of apple"), "plural of apple");
        assert_eq!(format_en(""), "");
    }

    #[test]
    fn converts_phonetic() {
        assert_eq!(phonetic("'æpl"), "ˈæpl");
        assert_eq!(phonetic(",serәn'dipitәs"), "ˌserənˈdipitəs");
    }

    #[test]
    fn computes_edit_distance() {
        assert_eq!(edit_distance("apple", "apple"), 0);
        assert_eq!(edit_distance("aple", "apple"), 1);
        assert_eq!(edit_distance("recieve", "receive"), 1, "相邻对调算一步");
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "abc"), 3);
    }
}
