//! 间隔重复调度（FSRS-5，默认参数），纯函数，不碰数据库。
//!
//! 每个词记两个量：
//! - 稳定性 S（天）：记忆保持率从 100% 掉到 90% 需要的天数
//! - 难度 D（1–10）：越难，S 每次涨得越慢
//!
//! 目标保持率 90%，所以毕业后的间隔 ≈ S 天，每次都按当前 S、D 和实际间隔现算，没有固定天数。
//!
//! 和 py-fsrs / Anki 一样分阶段：
//! - 学习中：新词先走学习步骤（1 分钟、10 分钟），当天反复几遍，走完才"毕业"按天安排；选「简单」直接毕业
//! - 复习：按 S 算间隔（天）。选「重来」算一次遗忘，进入重新学习
//! - 重新学习：走重学步骤（10 分钟），走完再回到复习
//!
//! 按天的间隔会加一点随机抖动（fuzz，和 py-fsrs 一样的幅度），免得一批同时加的词总在同一天到期。
//! 随机数由调用方给的种子算出，同样的输入总是同样的结果。
//!
//! 同一天内的再次复习用 FSRS-5 的短期公式更新 S。公式见
//! <https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-Algorithm>。

use serde::{Deserialize, Serialize};

pub const DAY: i64 = 86_400;
/// 新词的学习步骤（秒）
pub const LEARNING_STEPS: [i64; 2] = [60, 10 * 60];
/// 遗忘后的重学步骤（秒）
pub const RELEARNING_STEPS: [i64; 1] = [10 * 60];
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

/// 学习阶段（存数据库时用数字 1/2/3）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Learning = 1,
    Review = 2,
    Relearning = 3,
}

impl Phase {
    pub fn from_i64(n: i64) -> Phase {
        match n {
            1 => Phase::Learning,
            3 => Phase::Relearning,
            _ => Phase::Review,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SrsState {
    pub phase: Phase,
    /// 学习 / 重学步骤走到第几步（从 0 开始）
    pub step: i64,
    /// 累计复习次数
    pub reps: i64,
    /// 遗忘（复习过后又选重来）次数
    pub lapses: i64,
    /// 稳定性（天）
    pub stability: f64,
    /// 难度 1–10
    pub difficulty: f64,
    /// 本次安排的间隔（天），学习 / 重学中为 0
    pub interval_days: i64,
    /// 上次复习时间，Unix 秒
    pub last_review: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd)]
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
    if rating >= Rating::Good {
        next.max(s)
    } else {
        next
    }
}

/// 稳定性对应的间隔（天）
fn interval_for(s: f64) -> i64 {
    let days = s / FACTOR * (RETENTION.powf(1.0 / DECAY) - 1.0);
    (days.round() as i64).clamp(1, MAX_INTERVAL_DAYS)
}

/// 由种子得到 [0, 1) 里的伪随机数（splitmix64）
pub fn unit_random(seed: u64) -> f64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// 给间隔（天）加抖动，`u` 是 [0, 1) 的随机数。和 py-fsrs 一样：不到 2.5 天不抖；
/// 抖动幅度 = 1 天 + 间隔落在 2.5–7 天那段的 15% + 7–20 天那段的 10% + 20 天以上那段的 5%，结果不少于 2 天
pub fn fuzz_days(days: i64, u: f64) -> i64 {
    let ivl = days as f64;
    if ivl < 2.5 {
        return days;
    }
    let ranges = [
        (2.5, 7.0, 0.15),
        (7.0, 20.0, 0.1),
        (20.0, f64::INFINITY, 0.05),
    ];
    let delta = 1.0
        + ranges
            .iter()
            .map(|&(start, end, factor)| factor * (ivl.min(end) - start).max(0.0))
            .sum::<f64>();
    let lo = ((ivl - delta).round() as i64).max(2);
    let hi = ((ivl + delta).round() as i64).min(MAX_INTERVAL_DAYS);
    (lo + (u * (hi - lo + 1) as f64).floor() as i64).min(hi)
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

/// 复习阶段三档"答对"各自的间隔（天），保证 困难 < 良好 < 简单。
/// 三档用同一个随机数抖动，抖完再保证一次递增
fn review_intervals(prev: Option<&SrsState>, now: i64, u: Option<f64>) -> [i64; 3] {
    let i = |r| {
        let days = interval_for(memory_after(prev, r, now).0);
        u.map_or(days, |u| fuzz_days(days, u))
    };
    let hard = i(Rating::Hard);
    let good = i(Rating::Good).max(hard + 1);
    let easy = i(Rating::Easy).max(good + 1);
    [hard, good, easy].map(|d| d.min(MAX_INTERVAL_DAYS))
}

/// 在学习 / 重学步骤里的下一步：Some((步骤, 秒)) 继续走步骤，None 表示毕业
fn step_next(steps: &[i64], step: usize, rating: Rating) -> Option<(usize, i64)> {
    let step = step.min(steps.len() - 1);
    match rating {
        Rating::Again => Some((0, steps[0])),
        Rating::Hard => {
            // 与 py-fsrs 一致：第一步时取 第一步与第二步的平均（只有一步时取 1.5 倍），否则重复当前步
            let secs = match (step, steps.len()) {
                (0, 1) => steps[0] * 3 / 2,
                (0, _) => (steps[0] + steps[1]) / 2,
                _ => steps[step],
            };
            Some((step, secs))
        }
        Rating::Good if step + 1 < steps.len() => Some((step + 1, steps[step + 1])),
        _ => None,
    }
}

/// 根据评分算出新状态，以及距现在多少秒后到期。不加抖动，只在单测里用。
#[cfg(test)]
pub fn schedule(prev: Option<&SrsState>, rating: Rating, now: i64) -> (SrsState, i64) {
    schedule_with(prev, rating, now, None)
}

/// 根据评分算出新状态，以及距现在多少秒后到期；按天的间隔加抖动，`seed` 决定抖多少
pub fn schedule_fuzzed(
    prev: Option<&SrsState>,
    rating: Rating,
    now: i64,
    seed: u64,
) -> (SrsState, i64) {
    schedule_with(prev, rating, now, Some(unit_random(seed)))
}

fn schedule_with(
    prev: Option<&SrsState>,
    rating: Rating,
    now: i64,
    u: Option<f64>,
) -> (SrsState, i64) {
    let fuzz = |days: i64| u.map_or(days, |u| fuzz_days(days, u));
    let (stability, difficulty) = memory_after(prev, rating, now);
    let phase = prev.map_or(Phase::Learning, |p| p.phase);
    let step = prev.map_or(0, |p| p.step.max(0) as usize);

    let (phase, step, interval_days, due_in) = match phase {
        Phase::Review => match rating {
            Rating::Again => (Phase::Relearning, 0, 0, RELEARNING_STEPS[0]),
            r => {
                let days = review_intervals(prev, now, u)[r as usize - 2];
                (Phase::Review, 0, days, days * DAY)
            }
        },
        Phase::Learning | Phase::Relearning => {
            let steps: &[i64] = if phase == Phase::Learning {
                &LEARNING_STEPS
            } else {
                &RELEARNING_STEPS
            };
            match step_next(steps, step, rating) {
                Some((step, secs)) => (phase, step, 0, secs),
                None => {
                    // 毕业：按稳定性定间隔；选简单时至少比选良好毕业多 1 天
                    let mut days = fuzz(interval_for(stability));
                    if rating == Rating::Easy {
                        let good = fuzz(interval_for(memory_after(prev, Rating::Good, now).0));
                        days = days.max(good + 1).min(MAX_INTERVAL_DAYS);
                    }
                    (Phase::Review, 0, days, days * DAY)
                }
            }
        }
    };
    let lapsed = prev.is_some_and(|p| p.phase == Phase::Review) && rating == Rating::Again;
    let next = SrsState {
        phase,
        step: step as i64,
        reps: prev.map_or(0, |p| p.reps) + 1,
        lapses: prev.map_or(0, |p| p.lapses) + lapsed as i64,
        stability,
        difficulty,
        interval_days,
        last_review: now,
    };
    (next, due_in)
}

/// 四个评分各自"多久后再出现"（秒）。界面上不显示（用户决定），只在单测里用来检查调度。
#[cfg(test)]
pub fn previews(prev: Option<&SrsState>, now: i64) -> [i64; 4] {
    Rating::ALL.map(|r| schedule(prev, r, now).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_000_000_000;
    const MIN: i64 = 60;

    fn days(n: i64) -> i64 {
        n * DAY
    }

    fn review(stability: f64, difficulty: f64) -> SrsState {
        SrsState {
            phase: Phase::Review,
            step: 0,
            reps: 3,
            lapses: 0,
            stability,
            difficulty,
            interval_days: stability.round() as i64,
            last_review: T0,
        }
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
    fn new_word_goes_through_learning_steps() {
        let p = previews(None, T0);
        // 重来 1 分钟、困难 5.5 分钟、良好 10 分钟（进入第 2 步），简单直接毕业（按初始稳定性算）
        assert_eq!(&p[..3], &[MIN, 330, 10 * MIN]);
        assert_eq!(p[3], days(interval_for(W[3])));

        let (s1, due) = schedule(None, Rating::Good, T0);
        assert_eq!(
            (s1.phase, s1.step, s1.interval_days, due),
            (Phase::Learning, 1, 0, 10 * MIN)
        );
        assert!((s1.difficulty - 5.28).abs() < 0.01, "{}", s1.difficulty);

        // 10 分钟后再选良好：毕业，间隔由短期公式更新后的稳定性决定
        let (s2, due) = schedule(Some(&s1), Rating::Good, T0 + 10 * MIN);
        assert_eq!(s2.phase, Phase::Review);
        assert!(s2.stability > s1.stability);
        assert_eq!(due, days(interval_for(s2.stability)));
        assert_eq!((s2.reps, s2.lapses), (2, 0));
    }

    #[test]
    fn learning_again_and_hard_stay_in_steps() {
        let (s1, _) = schedule(None, Rating::Good, T0);
        let p = previews(Some(&s1), T0 + 10 * MIN);
        assert_eq!(&p[..2], &[MIN, 10 * MIN]);
        let (s2, due) = schedule(Some(&s1), Rating::Again, T0 + 10 * MIN);
        assert_eq!(
            (s2.phase, s2.step, due, s2.lapses),
            (Phase::Learning, 0, MIN, 0)
        );
    }

    #[test]
    fn review_grows_with_stability() {
        let s = review(3.0, 5.28);
        let (s2, due) = schedule(Some(&s), Rating::Good, T0 + days(3));
        assert_eq!(s2.phase, Phase::Review);
        assert!(
            s2.stability > 8.0 && s2.stability < 14.0,
            "{}",
            s2.stability
        );
        assert_eq!(due, days(s2.interval_days));
        // 迟复习但答对，稳定性涨得更多
        let (late, _) = schedule(Some(&s), Rating::Good, T0 + days(9));
        assert!(late.stability > s2.stability);
    }

    #[test]
    fn review_again_relearns_then_returns() {
        let s = review(20.0, 5.0);
        let (r, due) = schedule(Some(&s), Rating::Again, T0 + days(25));
        assert_eq!(
            (r.phase, r.step, r.interval_days, r.lapses, due),
            (Phase::Relearning, 0, 0, 1, 10 * MIN)
        );
        assert!(r.stability < s.stability && r.difficulty > s.difficulty);
        // 重学：重来 10 分钟、困难 15 分钟，良好就回到复习
        let p = previews(Some(&r), T0 + days(25) + 10 * MIN);
        assert_eq!(&p[..2], &[10 * MIN, 15 * MIN]);
        let (back, _) = schedule(Some(&r), Rating::Good, T0 + days(25) + 10 * MIN);
        assert_eq!((back.phase, back.lapses), (Phase::Review, 1));
        assert!(back.interval_days >= 1 && back.interval_days < s.interval_days);
    }

    #[test]
    fn harder_words_grow_slower() {
        let now = T0 + days(10);
        let easy = schedule(Some(&review(10.0, 2.0)), Rating::Good, now).0;
        let hard = schedule(Some(&review(10.0, 9.0)), Rating::Good, now).0;
        assert!(easy.stability > hard.stability);
    }

    #[test]
    fn buttons_are_strictly_increasing() {
        let mut states = vec![None];
        for phase in [Phase::Learning, Phase::Review, Phase::Relearning] {
            for step in [0, 1] {
                for (s, d) in [
                    (0.1, 1.0),
                    (1.0, 5.0),
                    (3.0, 10.0),
                    (30.0, 5.0),
                    (300.0, 1.0),
                ] {
                    states.push(Some(SrsState {
                        phase,
                        step,
                        ..review(s, d)
                    }));
                }
            }
        }
        for st in &states {
            for late in [0, MIN * 10, days(1), days(5), days(100)] {
                let p = previews(st.as_ref(), T0 + late);
                assert!(
                    p[0] < p[1] && p[1] < p[2] && p[2] < p[3],
                    "{p:?} {st:?} late={late}"
                );
                // 加了抖动也一样
                for seed in 0..20 {
                    let p = Rating::ALL.map(|r| schedule_fuzzed(st.as_ref(), r, T0 + late, seed).1);
                    assert!(
                        p[0] < p[1] && p[1] < p[2] && p[2] < p[3],
                        "{p:?} {st:?} late={late} seed={seed}"
                    );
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
        let big = review(30_000.0, 1.0);
        assert_eq!(
            schedule(Some(&big), Rating::Easy, T0 + days(30_000))
                .0
                .interval_days,
            MAX_INTERVAL_DAYS
        );
    }

    #[test]
    fn fuzz_keeps_short_intervals_and_stays_in_range() {
        for u in [0.0, 0.3, 0.999] {
            assert_eq!(fuzz_days(1, u), 1);
            assert_eq!(fuzz_days(2, u), 2);
        }
        // 3 天：幅度 1.075 天 → 2–4 天
        assert_eq!(fuzz_days(3, 0.0), 2);
        assert_eq!(fuzz_days(3, 0.999), 4);
        // 100 天：幅度 1 + 0.675 + 1.3 + 4 = 6.975 → 93–107 天
        assert_eq!(fuzz_days(100, 0.0), 93);
        assert_eq!(fuzz_days(100, 0.999), 107);
        assert!(fuzz_days(MAX_INTERVAL_DAYS, 0.999) <= MAX_INTERVAL_DAYS);
        // 随机数越大间隔不变短
        for days in [3, 10, 50, 400] {
            let mut last = 0;
            for i in 0..100 {
                let d = fuzz_days(days, i as f64 / 100.0);
                assert!(d >= last);
                last = d;
            }
        }
    }

    #[test]
    fn unit_random_is_deterministic_and_spread() {
        assert_eq!(unit_random(42), unit_random(42));
        let xs: Vec<f64> = (0..1000).map(unit_random).collect();
        assert!(xs.iter().all(|x| (0.0..1.0).contains(x)));
        let low = xs.iter().filter(|&&x| x < 0.5).count();
        assert!((400..600).contains(&low), "{low}");
    }

    #[test]
    fn fuzzed_schedule_spreads_due_days_but_keeps_order() {
        let st = review(20.0, 5.0);
        let now = T0 + days(20);
        let plain = schedule(Some(&st), Rating::Good, now).0.interval_days;
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let fuzzed: Vec<i64> = Rating::ALL
                .map(|r| schedule_fuzzed(Some(&st), r, now, seed).1)
                .to_vec();
            assert!(fuzzed.windows(2).all(|w| w[0] < w[1]), "{fuzzed:?}");
            let good = schedule_fuzzed(Some(&st), Rating::Good, now, seed).0;
            assert_eq!(good.interval_days * DAY, fuzzed[2]);
            assert!(
                (good.interval_days - plain).abs() <= 1 + plain / 10,
                "{plain} {good:?}"
            );
            seen.insert(good.interval_days);
        }
        // 同样的词同一天复习，到期日分散到好几天
        assert!(seen.len() >= 3, "{seen:?}");
        // 同样的种子结果一样
        assert_eq!(
            schedule_fuzzed(Some(&st), Rating::Good, now, 7),
            schedule_fuzzed(Some(&st), Rating::Good, now, 7)
        );
        // 学习步骤里（按分钟）不抖
        assert_eq!(
            schedule_fuzzed(None, Rating::Good, T0, 7),
            schedule(None, Rating::Good, T0)
        );
    }
}
