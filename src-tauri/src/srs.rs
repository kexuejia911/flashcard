//! 间隔重复调度（FSRS-5，默认参数），纯函数，不碰数据库。
//!
//! 每个词记两个量：
//! - 稳定性 S（天）：记忆保持率从 100% 掉到 90% 需要的天数
//! - 难度 D（1–10）：越难，S 每次涨得越慢
//!
//! 目标保持率 90%，所以下次间隔 ≈ S 天。「重来」后 10 分钟内再出现（当次复习里再练一遍）。
//! 同一天内的再次复习用 FSRS-5 的短期公式。公式见
//! <https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-Algorithm>。

use serde::Serialize;

pub const DAY: i64 = 86_400;
/// 选「重来」后多久再出现
pub const RELEARN_SECS: i64 = 10 * 60;
const MAX_INTERVAL_DAYS: i64 = 36_500;

/// FSRS-5 默认参数
const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];
const DECAY: f64 = -0.5;
/// 使 R(S, S) = 90% 的系数：0.9^(1/DECAY) - 1
const FACTOR: f64 = 19.0 / 81.0;
/// 目标保持率
const RETENTION: f64 = 0.9;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SrsState {
    /// 累计复习次数
    pub reps: i64,
    /// 遗忘（复习过后又选重来）次数
    pub lapses: i64,
    /// 稳定性（天）
    pub stability: f64,
    /// 难度 1–10
    pub difficulty: f64,
    /// 本次安排的间隔（天），0 表示刚选了重来
    pub interval_days: i64,
    /// 上次复习时间，Unix 秒
    pub last_review: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Rating {
    pub const ALL: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

    pub fn from_u8(n: u8) -> Option<Rating> {
        Rating::ALL.get((n as usize).wrapping_sub(1)).copied()
    }

    fn g(self) -> f64 {
        self as u8 as f64
    }
}

/// 过了 `elapsed_days` 天后还记得的概率
pub fn retrievability(elapsed_days: f64, stability: f64) -> f64 {
    (1.0 + FACTOR * elapsed_days / stability).powf(DECAY)
}

fn clamp_d(d: f64) -> f64 {
    d.clamp(1.0, 10.0)
}

fn init_stability(r: Rating) -> f64 {
    W[r as usize - 1]
}

fn init_difficulty(r: Rating) -> f64 {
    W[4] - (W[5] * (r.g() - 1.0)).exp() + 1.0
}

fn next_difficulty(d: f64, r: Rating) -> f64 {
    let delta = -W[6] * (r.g() - 3.0);
    let damped = d + delta * (10.0 - d) / 9.0;
    // 向"简单"的初始难度回归一点，避免难度只升不降
    clamp_d(W[7] * init_difficulty(Rating::Easy) + (1.0 - W[7]) * damped)
}

fn recall_stability(d: f64, s: f64, r: f64, rating: Rating) -> f64 {
    let hard = if rating == Rating::Hard { W[15] } else { 1.0 };
    let easy = if rating == Rating::Easy { W[16] } else { 1.0 };
    s * (W[8].exp() * (11.0 - d) * s.powf(-W[9]) * ((W[10] * (1.0 - r)).exp() - 1.0) * hard * easy
        + 1.0)
}

fn forget_stability(d: f64, s: f64, r: f64) -> f64 {
    let sf = W[11] * d.powf(-W[12]) * ((s + 1.0).powf(W[13]) - 1.0) * (W[14] * (1.0 - r)).exp();
    sf.min(s)
}

fn short_term_stability(s: f64, rating: Rating) -> f64 {
    let next = s * (W[17] * (rating.g() - 3.0 + W[18])).exp();
    // 当天再答对，稳定性不该下降
    if rating >= Rating::Good { next.max(s) } else { next }
}

/// 稳定性对应的间隔（天）
fn interval_for(s: f64) -> i64 {
    let days = s / FACTOR * (RETENTION.powf(1.0 / DECAY) - 1.0);
    (days.round() as i64).clamp(1, MAX_INTERVAL_DAYS)
}

impl PartialOrd for Rating {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        (*self as u8).partial_cmp(&(*other as u8))
    }
}

/// 某个评分之后的 (稳定性, 难度)
fn memory_after(prev: Option<&SrsState>, rating: Rating, now: i64) -> (f64, f64) {
    let Some(p) = prev else {
        return (init_stability(rating), clamp_d(init_difficulty(rating)));
    };
    let elapsed = (now - p.last_review).max(0) as f64 / DAY as f64;
    let d = next_difficulty(p.difficulty, rating);
    let s = if elapsed < 1.0 {
        short_term_stability(p.stability, rating)
    } else {
        let r = retrievability(elapsed, p.stability);
        if rating == Rating::Again {
            forget_stability(p.difficulty, p.stability, r)
        } else {
            recall_stability(p.difficulty, p.stability, r, rating)
        }
    };
    (s.max(0.01), d)
}

/// 三档"答对"各自的间隔（天），保证 困难 < 良好 < 简单
fn intervals(prev: Option<&SrsState>, now: i64) -> [i64; 3] {
    let i = |r| interval_for(memory_after(prev, r, now).0);
    let hard = i(Rating::Hard);
    let good = i(Rating::Good).max(hard + 1);
    let easy = i(Rating::Easy).max(good + 1);
    [hard, good, easy].map(|d| d.min(MAX_INTERVAL_DAYS))
}

/// 根据评分算出新状态，以及距现在多少秒后到期。
pub fn schedule(prev: Option<&SrsState>, rating: Rating, now: i64) -> (SrsState, i64) {
    let (stability, difficulty) = memory_after(prev, rating, now);
    let interval_days = match rating {
        Rating::Again => 0,
        r => intervals(prev, now)[r as usize - 2],
    };
    let next = SrsState {
        reps: prev.map_or(0, |p| p.reps) + 1,
        lapses: prev.map_or(0, |p| p.lapses) + (prev.is_some() && rating == Rating::Again) as i64,
        stability,
        difficulty,
        interval_days,
        last_review: now,
    };
    let due_in = if rating == Rating::Again {
        RELEARN_SECS
    } else {
        interval_days * DAY
    };
    (next, due_in)
}

/// 四个按钮各自"多久后再出现"（秒），用于按钮上的提示。
pub fn previews(prev: Option<&SrsState>, now: i64) -> [i64; 4] {
    Rating::ALL.map(|r| schedule(prev, r, now).1)
}

/// 把旧版（SM-2）的复习进度换算成 FSRS 的 (稳定性, 难度)：
/// 稳定性取原来的间隔；难度由 ease 线性换算，ease 2.5 ≈ 新词选"良好"时的难度。
pub fn from_sm2(ease: f64, interval_days: i64) -> (f64, f64) {
    let stability = (interval_days as f64).max(1.0);
    let difficulty = clamp_d(init_difficulty(Rating::Good) + (2.5 - ease) * 4.0);
    (stability, difficulty)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_000_000_000;

    fn days(n: i64) -> i64 {
        n * DAY
    }

    #[test]
    fn rating_from_u8() {
        assert_eq!(Rating::from_u8(1), Some(Rating::Again));
        assert_eq!(Rating::from_u8(4), Some(Rating::Easy));
        assert_eq!(Rating::from_u8(0), None);
        assert_eq!(Rating::from_u8(5), None);
    }

    #[test]
    fn retention_is_90_percent_after_s_days() {
        assert!((retrievability(7.0, 7.0) - 0.9).abs() < 1e-9);
        assert_eq!(interval_for(7.4), 7);
    }

    #[test]
    fn new_word_uses_initial_stability() {
        // 默认参数：困难 1.18 天、良好 3.17 天、简单 15.7 天
        assert_eq!(previews(None, T0), [RELEARN_SECS, days(1), days(3), days(16)]);
        let (s, _) = schedule(None, Rating::Good, T0);
        assert_eq!((s.reps, s.lapses, s.interval_days, s.last_review), (1, 0, 3, T0));
        assert!((s.difficulty - 5.28).abs() < 0.01, "{}", s.difficulty);
    }

    #[test]
    fn good_on_time_grows_interval() {
        let (s1, _) = schedule(None, Rating::Good, T0);
        let (s2, _) = schedule(Some(&s1), Rating::Good, T0 + days(3));
        assert!(s2.interval_days >= 8 && s2.interval_days <= 14, "{}", s2.interval_days);
        let (s3, _) = schedule(Some(&s2), Rating::Good, T0 + days(3 + s2.interval_days));
        assert!(s3.interval_days > s2.interval_days * 2, "{} -> {}", s2.interval_days, s3.interval_days);
        assert_eq!(s3.reps, 3);
    }

    #[test]
    fn again_shrinks_stability_and_counts_lapse() {
        let (s1, _) = schedule(None, Rating::Good, T0);
        let (s2, _) = schedule(Some(&s1), Rating::Good, T0 + days(3));
        let (n, due) = schedule(Some(&s2), Rating::Again, T0 + days(15));
        assert_eq!((due, n.interval_days, n.lapses), (RELEARN_SECS, 0, 1));
        assert!(n.stability < s2.stability);
        assert!(n.difficulty > s2.difficulty);
        // 新词第一次就选重来不算遗忘
        assert_eq!(schedule(None, Rating::Again, T0).0.lapses, 0);
    }

    #[test]
    fn same_day_review_after_again_gives_short_intervals() {
        let (s1, _) = schedule(None, Rating::Again, T0);
        let p = previews(Some(&s1), T0 + RELEARN_SECS);
        assert_eq!(p, [RELEARN_SECS, days(1), days(2), days(3)]);
    }

    #[test]
    fn harder_words_grow_slower() {
        let easy_word = SrsState { reps: 3, lapses: 0, stability: 10.0, difficulty: 2.0, interval_days: 10, last_review: T0 };
        let hard_word = SrsState { difficulty: 9.0, ..easy_word };
        let now = T0 + days(10);
        assert!(schedule(Some(&easy_word), Rating::Good, now).0.stability > schedule(Some(&hard_word), Rating::Good, now).0.stability);
    }

    #[test]
    fn buttons_are_strictly_increasing() {
        for d in [1.0, 5.0, 10.0] {
            for s in [0.1, 1.0, 3.0, 30.0, 300.0] {
                for late in [0, 1, 5, 100] {
                    let st = SrsState { reps: 2, lapses: 0, stability: s, difficulty: d, interval_days: 1, last_review: T0 };
                    let p = previews(Some(&st), T0 + days(late));
                    assert!(p[0] < p[1] && p[1] < p[2] && p[2] < p[3], "{p:?} d={d} s={s} late={late}");
                }
            }
        }
    }

    #[test]
    fn difficulty_and_interval_are_bounded() {
        let mut s = schedule(None, Rating::Hard, T0).0;
        for i in 1..30 {
            s = schedule(Some(&s), Rating::Again, T0 + days(i)).0;
        }
        assert!(s.difficulty <= 10.0 && s.stability > 0.0);
        let big = SrsState { reps: 10, lapses: 0, stability: 30_000.0, difficulty: 1.0, interval_days: 30_000, last_review: T0 };
        assert_eq!(schedule(Some(&big), Rating::Easy, T0 + days(30_000)).0.interval_days, MAX_INTERVAL_DAYS);
    }

    #[test]
    fn sm2_conversion() {
        let (s, d) = from_sm2(2.5, 20);
        assert_eq!(s, 20.0);
        assert!((d - init_difficulty(Rating::Good)).abs() < 1e-9);
        assert_eq!(from_sm2(1.3, 0), (1.0, 10.0));
        assert!(from_sm2(3.0, 5).1 < d);
    }
}
