//! 成就页：掌握墙、年度总结、成就徽章。
//! 都从 `words.mastered_at` 和 `review_log` 现算，不另外存；删掉单词（连带复习记录）后相应的数字也会变。
//! 所有按天、按小时的统计都用本地时间：`utc_offset` 是本地时区相对 UTC 的秒数（东八区为 28800）。

use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;

const DAY: i64 = 86_400;

/// 本地日期：距 1970-01-01 的天数
fn local_day(t: i64, off: i64) -> i64 {
    (t + off).div_euclid(DAY)
}

/// 本地时间的小时（0–23）
fn local_hour(t: i64, off: i64) -> usize {
    ((t + off).rem_euclid(DAY) / 3600) as usize
}

/// 天数 → (年, 月 1–12, 日)，公历（Howard Hinnant 的 civil_from_days）
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 一条复习日志
struct Log {
    word_id: i64,
    rating: i64,
    at: i64,
}

/// 全部复习日志，按时间排好
fn load_logs(conn: &Connection) -> rusqlite::Result<Vec<Log>> {
    let mut stmt = conn
        .prepare("SELECT word_id, rating, reviewed_at FROM review_log ORDER BY reviewed_at, id")?;
    stmt.query_map([], |r| {
        Ok(Log {
            word_id: r.get(0)?,
            rating: r.get(1)?,
            at: r.get(2)?,
        })
    })?
    .collect()
}

/// 掌握墙上的一个词：掌握前一共复习了几次、答错（重来）几次
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mastery {
    pub word_id: i64,
    pub mastered_at: i64,
    /// 第一次复习的时间（从备份导入、没有复习记录的为 None）
    pub first_review: Option<i64>,
    pub reviews: i64,
    pub again: i64,
}

/// 掌握过的词，最近掌握的在前
pub fn mastery_list(conn: &Connection) -> rusqlite::Result<Vec<Mastery>> {
    let mut stmt = conn.prepare(
        "SELECT w.id, w.mastered_at, MIN(l.reviewed_at), COUNT(l.id), COALESCE(SUM(l.rating = 1), 0)
         FROM words w
         LEFT JOIN review_log l ON l.word_id = w.id AND l.reviewed_at <= w.mastered_at
         WHERE w.mastered_at IS NOT NULL
         GROUP BY w.id
         ORDER BY w.mastered_at DESC, w.id DESC",
    )?;
    stmt.query_map([], |r| {
        Ok(Mastery {
            word_id: r.get(0)?,
            mastered_at: r.get(1)?,
            first_review: r.get(2)?,
            reviews: r.get(3)?,
            again: r.get(4)?,
        })
    })?
    .collect()
}

/// 掌握时间，从早到晚
fn mastered_times(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT mastered_at FROM words WHERE mastered_at IS NOT NULL ORDER BY mastered_at",
    )?;
    stmt.query_map([], |r| r.get(0))?.collect()
}

/// 某一天复习了多少次
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayCount {
    /// 那天本地零点（Unix 秒）
    pub day_start: i64,
    pub count: i64,
}

/// 某个词答错了几次
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordCount {
    pub word_id: i64,
    pub count: i64,
}

/// 一年的复习总结
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YearSummary {
    pub year: i64,
    pub reviews: i64,
    /// 「重来」次数
    pub again: i64,
    /// 有复习的天数
    pub days: i64,
    /// 这一年里最长连续复习天数
    pub longest_streak: i64,
    /// 这一年第一次开始学的词
    pub new_words: i64,
    /// 这一年掌握的词
    pub mastered: i64,
    /// 每月复习次数（1–12 月）
    pub monthly_reviews: Vec<i64>,
    /// 每月掌握的词数
    pub monthly_mastered: Vec<i64>,
    /// 复习最多的一天
    pub best_day: Option<DayCount>,
    /// 各个小时（本地 0–23 点）的复习次数
    pub hours: Vec<i64>,
    /// 这一年答错最多的词（最多 5 个，答错过的才算）
    pub hardest: Vec<WordCount>,
    /// 有记录以来第一次复习的时间
    pub first_review: Option<i64>,
}

/// 有复习记录或掌握记录的年份，新的在前
pub fn summary_years(conn: &Connection, off: i64) -> rusqlite::Result<Vec<i64>> {
    let year = |t: i64| civil_from_days(local_day(t, off)).0;
    let mut years: Vec<i64> = load_logs(conn)?.iter().map(|l| year(l.at)).collect();
    years.extend(mastered_times(conn)?.into_iter().map(year));
    years.sort_unstable_by(|a, b| b.cmp(a));
    years.dedup();
    Ok(years)
}

pub fn year_summary(conn: &Connection, year: i64, off: i64) -> rusqlite::Result<YearSummary> {
    let date = |t: i64| civil_from_days(local_day(t, off));
    let mut s = YearSummary {
        year,
        monthly_reviews: vec![0; 12],
        monthly_mastered: vec![0; 12],
        hours: vec![0; 24],
        ..Default::default()
    };
    let logs = load_logs(conn)?;
    s.first_review = logs.first().map(|l| l.at);

    let mut per_day: HashMap<i64, i64> = HashMap::new();
    let mut again_by_word: HashMap<i64, i64> = HashMap::new();
    let mut first_by_word: HashMap<i64, i64> = HashMap::new();
    for l in &logs {
        first_by_word.entry(l.word_id).or_insert(l.at);
        let (y, m, _) = date(l.at);
        if y != year {
            continue;
        }
        s.reviews += 1;
        s.monthly_reviews[m as usize - 1] += 1;
        s.hours[local_hour(l.at, off)] += 1;
        *per_day.entry(local_day(l.at, off)).or_insert(0) += 1;
        if l.rating == 1 {
            s.again += 1;
            *again_by_word.entry(l.word_id).or_insert(0) += 1;
        }
    }
    s.new_words = first_by_word
        .values()
        .filter(|&&t| date(t).0 == year)
        .count() as i64;

    let mut days: Vec<i64> = per_day.keys().copied().collect();
    days.sort_unstable();
    s.days = days.len() as i64;
    let mut run = 0;
    for (i, d) in days.iter().enumerate() {
        run = if i > 0 && days[i - 1] + 1 == *d {
            run + 1
        } else {
            1
        };
        s.longest_streak = s.longest_streak.max(run);
    }
    // 次数一样多的取较早的那天
    s.best_day = days
        .iter()
        .map(|d| (per_day[d], -d))
        .max()
        .map(|(count, neg)| DayCount {
            day_start: -neg * DAY - off,
            count,
        });

    let mut hardest: Vec<WordCount> = again_by_word
        .into_iter()
        .map(|(word_id, count)| WordCount { word_id, count })
        .collect();
    hardest.sort_by(|a, b| b.count.cmp(&a.count).then(a.word_id.cmp(&b.word_id)));
    hardest.truncate(5);
    s.hardest = hardest;

    for t in mastered_times(conn)? {
        let (y, m, _) = date(t);
        if y == year {
            s.mastered += 1;
            s.monthly_mastered[m as usize - 1] += 1;
        }
    }
    Ok(s)
}

/// 一枚成就徽章（同一系列分几档，`id` 是系列名，`target` 是这一档的目标）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    pub id: &'static str,
    pub target: i64,
    pub progress: i64,
    /// 解锁时间；没解锁为 None
    pub unlocked_at: Option<i64>,
}

/// 掌握多少个词
pub const MASTERED_TIERS: &[i64] = &[1, 10, 50, 100, 500, 1000, 3000];
/// 一共复习多少次
pub const REVIEW_TIERS: &[i64] = &[100, 1000, 5000, 10_000, 50_000];
/// 开始学多少个词
pub const LEARNED_TIERS: &[i64] = &[10, 100, 1000, 5000];
/// 连续复习多少天
pub const STREAK_TIERS: &[i64] = &[3, 7, 30, 100, 365];
/// 一天复习多少次
pub const DAILY_TIERS: &[i64] = &[50, 100, 300];
/// 一次都没答错就掌握的词
pub const FLAWLESS_TIERS: &[i64] = &[10, 100];
/// 答错至少这么多次后还是掌握了，算「知耻后勇」
pub const COMEBACK_AGAIN: i64 = 5;
/// 单词本至少这么多词、全部掌握，算「整本拿下」
pub const BOOK_MIN_WORDS: i64 = 10;

/// 一个系列的各档：`reach[k]` 是数值第一次达到 k+1 的时间（从早到晚）
fn tiers(id: &'static str, targets: &[i64], reach: &[i64]) -> Vec<Achievement> {
    targets
        .iter()
        .map(|&target| Achievement {
            id,
            target,
            progress: (reach.len() as i64).min(target),
            unlocked_at: reach.get(target as usize - 1).copied(),
        })
        .collect()
}

/// 全部成就（挑战的成就在前端按挑战最高分算）
pub fn achievements(conn: &Connection, off: i64) -> rusqlite::Result<Vec<Achievement>> {
    let logs = load_logs(conn)?;
    let mut out = Vec::new();

    out.extend(tiers("mastered", MASTERED_TIERS, &mastered_times(conn)?));
    let all: Vec<i64> = logs.iter().map(|l| l.at).collect();
    out.extend(tiers("reviews", REVIEW_TIERS, &all));

    // 每个词第一次复习的时间
    let mut seen = std::collections::HashSet::new();
    let learned: Vec<i64> = logs
        .iter()
        .filter(|l| seen.insert(l.word_id))
        .map(|l| l.at)
        .collect();
    out.extend(tiers("learned", LEARNED_TIERS, &learned));

    // 连续天数、单日次数：创新高时记下时间
    let (mut streak_reach, mut daily_reach) = (Vec::new(), Vec::new());
    let (mut prev_day, mut run, mut day_count) = (None::<i64>, 0i64, 0i64);
    for l in &logs {
        let d = local_day(l.at, off);
        if prev_day != Some(d) {
            run = if prev_day == Some(d - 1) { run + 1 } else { 1 };
            day_count = 0;
            prev_day = Some(d);
            if run > streak_reach.len() as i64 {
                streak_reach.push(l.at);
            }
        }
        day_count += 1;
        if day_count > daily_reach.len() as i64 {
            daily_reach.push(l.at);
        }
    }
    out.extend(tiers("streak", STREAK_TIERS, &streak_reach));
    out.extend(tiers("daily", DAILY_TIERS, &daily_reach));

    // 掌握前答错的次数
    let mut flawless = Vec::new();
    let mut comeback = Vec::new();
    let mut list = mastery_list(conn)?;
    list.sort_by_key(|m| (m.mastered_at, m.word_id));
    for m in &list {
        if m.reviews > 0 && m.again == 0 {
            flawless.push(m.mastered_at);
        }
        if m.again >= COMEBACK_AGAIN {
            comeback.push(m.mastered_at);
        }
    }
    out.extend(tiers("flawless", FLAWLESS_TIERS, &flawless));
    out.extend(tiers("comeback", &[1], &comeback));

    // 整本拿下：单词本里的词都掌握过，取最后一个掌握的时间
    let mut stmt = conn.prepare(
        "SELECT MAX(w.mastered_at) FROM word_books wb JOIN words w ON w.id = wb.word_id
         GROUP BY wb.book_id
         HAVING COUNT(*) >= ?1 AND COUNT(w.mastered_at) = COUNT(*)",
    )?;
    let mut books: Vec<i64> = stmt
        .query_map([BOOK_MIN_WORDS], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    books.sort_unstable();
    out.extend(tiers("book", &[1, 5], &books));

    // 夜猫子（0–4 点）、早起鸟（5–6 点）
    let at_hours = |from: usize, to: usize| -> Vec<i64> {
        all.iter()
            .copied()
            .filter(|&t| (from..to).contains(&local_hour(t, off)))
            .take(1)
            .collect()
    };
    out.extend(tiers("night", &[1], &at_hours(0, 5)));
    out.extend(tiers("early", &[1], &at_hours(5, 7)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    /// 只建表，不挂词库（这里的查询不碰词库）
    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::db::init_schema(&c).unwrap();
        c
    }

    fn word(c: &Connection, w: &str, mastered_at: Option<i64>) -> i64 {
        c.execute(
            "INSERT INTO words (word, created_at, mastered_at) VALUES (?1, 0, ?2)",
            params![w, mastered_at],
        )
        .unwrap();
        c.last_insert_rowid()
    }

    fn log(c: &Connection, word_id: i64, rating: i64, at: i64) {
        c.execute(
            "INSERT INTO review_log (word_id, card, rating, reviewed_at) VALUES (?1, 0, ?2, ?3)",
            params![word_id, rating, at],
        )
        .unwrap();
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_088), (2024, 12, 31));
    }

    #[test]
    fn mastery_counts_reviews_before_mastering() {
        let c = mem();
        let a = word(&c, "a", Some(5000));
        let b = word(&c, "b", Some(9000));
        word(&c, "c", None);
        log(&c, a, 3, 1000);
        log(&c, a, 1, 2000);
        log(&c, a, 3, 5000);
        log(&c, a, 3, 8000); // 掌握之后的不算
        let list = mastery_list(&c).unwrap();
        assert_eq!(
            list,
            vec![
                Mastery {
                    word_id: b,
                    mastered_at: 9000,
                    first_review: None,
                    reviews: 0,
                    again: 0
                },
                Mastery {
                    word_id: a,
                    mastered_at: 5000,
                    first_review: Some(1000),
                    reviews: 3,
                    again: 1
                },
            ]
        );
    }

    #[test]
    fn year_summary_uses_local_dates() {
        let c = mem();
        let off = 8 * 3600;
        // 本地 2024-01-01 零点
        let jan1 = 19_723 * DAY - off;
        let a = word(&c, "a", Some(jan1 + 40 * DAY)); // 2 月掌握
        let b = word(&c, "b", None);
        // 2023-12-31 23:30（本地）：算 2023 年，b 是那年开始学的
        log(&c, b, 3, jan1 - 1800);
        // 2024：1/1 两次、1/2 一次、1/4 三次（其中 b 答错两次）
        log(&c, a, 3, jan1 + 9 * 3600);
        log(&c, a, 1, jan1 + 9 * 3600 + 60);
        log(&c, a, 3, jan1 + DAY + 22 * 3600);
        log(&c, b, 1, jan1 + 3 * DAY + 3600);
        log(&c, b, 1, jan1 + 3 * DAY + 7200);
        log(&c, a, 3, jan1 + 3 * DAY + 7300);

        let s = year_summary(&c, 2024, off).unwrap();
        assert_eq!((s.reviews, s.again, s.days, s.longest_streak), (6, 3, 3, 2));
        assert_eq!((s.new_words, s.mastered), (1, 1));
        assert_eq!(s.monthly_reviews[0], 6);
        assert_eq!(s.monthly_mastered[1], 1);
        assert_eq!(
            s.best_day,
            Some(DayCount {
                day_start: jan1 + 3 * DAY,
                count: 3
            })
        );
        assert_eq!(
            (s.hours[9], s.hours[22], s.hours[1], s.hours[2]),
            (2, 1, 1, 2)
        );
        assert_eq!(
            s.hardest,
            vec![
                WordCount {
                    word_id: b,
                    count: 2
                },
                WordCount {
                    word_id: a,
                    count: 1
                }
            ]
        );
        assert_eq!(s.first_review, Some(jan1 - 1800));
        assert_eq!(year_summary(&c, 2023, off).unwrap().new_words, 1);
        assert_eq!(summary_years(&c, off).unwrap(), vec![2024, 2023]);
    }

    fn find(list: &[Achievement], id: &str, target: i64) -> (i64, Option<i64>) {
        let a = list
            .iter()
            .find(|a| a.id == id && a.target == target)
            .unwrap();
        (a.progress, a.unlocked_at)
    }

    #[test]
    fn achievements_unlock_when_thresholds_are_reached() {
        let c = mem();
        // 10 个词，每天复习一个，连续 10 天（UTC），第 3 天那次在凌晨 2 点
        let mut ids = Vec::new();
        for i in 0..10 {
            let at = 100 * DAY + i * DAY + if i == 2 { 2 * 3600 } else { 12 * 3600 };
            let id = word(&c, &format!("w{i}"), Some(at));
            log(&c, id, if i == 9 { 1 } else { 3 }, at);
            ids.push((id, at));
        }
        // 第 9 个词：掌握前答错 5 次（同一天，加在掌握之前）
        let (w9, at9) = ids[9];
        for k in 1..=5 {
            log(&c, w9, 1, at9 - k * 60);
        }
        let list = achievements(&c, 0).unwrap();

        // 掌握 1 个：第一个词掌握时解锁；10 个：第 10 个
        assert_eq!(find(&list, "mastered", 1), (1, Some(ids[0].1)));
        assert_eq!(find(&list, "mastered", 10), (10, Some(ids[9].1)));
        assert_eq!(find(&list, "mastered", 50), (10, None));
        assert_eq!(find(&list, "learned", 10).1, Some(ids[9].1 - 5 * 60));
        // 连续 3 天：第 3 天第一次复习时；连续 7 天：第 7 天
        assert_eq!(find(&list, "streak", 3), (3, Some(ids[2].1)));
        assert_eq!(find(&list, "streak", 7), (7, Some(ids[6].1)));
        assert_eq!(find(&list, "streak", 30), (10, None));
        // 一天最多 6 次（第 10 天：5 次答错 + 1 次）
        assert_eq!(find(&list, "daily", 50), (6, None));
        // 零失误掌握 9 个；知耻后勇：第 10 个词
        assert_eq!(find(&list, "flawless", 10), (9, None));
        assert_eq!(find(&list, "comeback", 1), (1, Some(ids[9].1)));
        // 夜猫子：第 3 天凌晨 2 点；没有早起
        assert_eq!(find(&list, "night", 1), (1, Some(ids[2].1)));
        assert_eq!(find(&list, "early", 1), (0, None));
        // 东八区看，中午 12 点（UTC）是晚上 8 点，凌晨 2 点（UTC）是上午 10 点：不是夜猫子
        assert_eq!(
            find(&achievements(&c, 8 * 3600).unwrap(), "night", 1).1,
            None
        );

        // 整本拿下：10 个词的单词本全掌握；少一个就不算
        assert_eq!(find(&list, "book", 1).1, None);
        c.execute("INSERT INTO books (name, created_at) VALUES ('本', 0)", [])
            .unwrap();
        for (id, _) in &ids {
            c.execute(
                "INSERT INTO word_books (word_id, book_id) VALUES (?1, 1)",
                [id],
            )
            .unwrap();
        }
        assert_eq!(
            find(&achievements(&c, 0).unwrap(), "book", 1).1,
            Some(ids[9].1)
        );
        c.execute(
            "UPDATE words SET mastered_at = NULL WHERE id = ?1",
            [ids[3].0],
        )
        .unwrap();
        assert_eq!(find(&achievements(&c, 0).unwrap(), "book", 1).1, None);
    }
}
