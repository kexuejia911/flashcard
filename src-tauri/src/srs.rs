//! 间隔重复调度（简化版 SM-2），纯函数，不碰数据库。
//!
//! - 间隔以「天」为单位；「重来」后 10 分钟内再次出现（当次复习里再练一遍）
//! - 新词 / 遗忘后的词：困难 1 天、良好 2 天、简单 4 天
//! - 之后：困难 ×1.2、良好 ×ease、简单 ×ease×1.3，且保证 困难 < 良好 < 简单
//! - ease 初始 2.5，重来 -0.2、困难 -0.15、简单 +0.15，下限 1.3

use serde::Serialize;

pub const DAY: i64 = 86_400;
/// 选「重来」后多久再出现
pub const RELEARN_SECS: i64 = 10 * 60;
const MIN_EASE: f64 = 1.3;
const MAX_INTERVAL_DAYS: i64 = 36_500;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SrsState {
    /// 连续答对次数（重来后清零）
    pub reps: i64,
    /// 遗忘（选重来）次数
    pub lapses: i64,
    pub ease: f64,
    /// 当前间隔（天），0 表示新词或刚遗忘
    pub interval_days: i64,
}

impl Default for SrsState {
    fn default() -> Self {
        SrsState {
            reps: 0,
            lapses: 0,
            ease: 2.5,
            interval_days: 0,
        }
    }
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
}

/// 三档"答对"在当前状态下各自的新间隔（天）：(困难, 良好, 简单)
fn next_intervals(s: &SrsState) -> (i64, i64, i64) {
    let (hard, good, easy) = if s.interval_days == 0 {
        (1, 2, 4)
    } else {
        let i = s.interval_days as f64;
        let hard = ((i * 1.2).round() as i64).max(1);
        let good = ((i * s.ease).round() as i64).max(hard + 1);
        let easy = ((i * s.ease * 1.3).round() as i64).max(good + 1);
        (hard, good, easy)
    };
    (
        hard.min(MAX_INTERVAL_DAYS),
        good.min(MAX_INTERVAL_DAYS),
        easy.min(MAX_INTERVAL_DAYS),
    )
}

/// 根据评分算出新状态，以及距现在多少秒后到期。
pub fn schedule(prev: Option<&SrsState>, rating: Rating) -> (SrsState, i64) {
    let s = prev.copied().unwrap_or_default();
    let (hard, good, easy) = next_intervals(&s);
    let (ease_delta, interval) = match rating {
        Rating::Again => (-0.2, 0),
        Rating::Hard => (-0.15, hard),
        Rating::Good => (0.0, good),
        Rating::Easy => (0.15, easy),
    };
    let next = SrsState {
        reps: if rating == Rating::Again {
            0
        } else {
            s.reps + 1
        },
        lapses: s.lapses + (rating == Rating::Again) as i64,
        ease: (s.ease + ease_delta).max(MIN_EASE),
        interval_days: interval,
    };
    let due_in = if rating == Rating::Again {
        RELEARN_SECS
    } else {
        interval * DAY
    };
    (next, due_in)
}

/// 四个按钮各自"多久后再出现"（秒），用于按钮上的提示。
pub fn previews(prev: Option<&SrsState>) -> [i64; 4] {
    Rating::ALL.map(|r| schedule(prev, r).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_from_u8() {
        assert_eq!(Rating::from_u8(1), Some(Rating::Again));
        assert_eq!(Rating::from_u8(4), Some(Rating::Easy));
        assert_eq!(Rating::from_u8(0), None);
        assert_eq!(Rating::from_u8(5), None);
    }

    #[test]
    fn new_word_intervals() {
        assert_eq!(previews(None), [RELEARN_SECS, DAY, 2 * DAY, 4 * DAY]);
    }

    #[test]
    fn good_grows_by_ease() {
        let (s1, d1) = schedule(None, Rating::Good);
        assert_eq!((s1.interval_days, d1), (2, 2 * DAY));
        let (s2, _) = schedule(Some(&s1), Rating::Good);
        assert_eq!(s2.interval_days, 5); // 2 × 2.5
        let (s3, _) = schedule(Some(&s2), Rating::Good);
        assert_eq!(s3.interval_days, 13); // 5 × 2.5 = 12.5 → 13
        assert_eq!(s3.reps, 3);
        assert_eq!(s3.ease, 2.5);
    }

    #[test]
    fn again_resets_and_counts_lapse() {
        let s = SrsState {
            reps: 4,
            lapses: 0,
            ease: 2.5,
            interval_days: 30,
        };
        let (n, due) = schedule(Some(&s), Rating::Again);
        assert_eq!(due, RELEARN_SECS);
        assert_eq!(n.reps, 0);
        assert_eq!(n.lapses, 1);
        assert_eq!(n.interval_days, 0);
        assert!((n.ease - 2.3).abs() < 1e-9);
        // 遗忘后按新词节奏重新开始
        assert_eq!(previews(Some(&n))[2], 2 * DAY);
    }

    #[test]
    fn buttons_are_strictly_increasing() {
        for ease in [1.3, 1.5, 2.5, 3.0] {
            for interval in [1, 2, 3, 10, 100] {
                let s = SrsState {
                    reps: 2,
                    lapses: 0,
                    ease,
                    interval_days: interval,
                };
                let p = previews(Some(&s));
                assert!(
                    p[0] < p[1] && p[1] < p[2] && p[2] < p[3],
                    "{p:?} ease={ease} i={interval}"
                );
            }
        }
    }

    #[test]
    fn ease_has_floor_and_interval_has_cap() {
        let mut s = SrsState::default();
        for _ in 0..20 {
            s = schedule(Some(&s), Rating::Hard).0;
        }
        assert_eq!(s.ease, MIN_EASE);
        let big = SrsState {
            reps: 10,
            lapses: 0,
            ease: 3.0,
            interval_days: 30_000,
        };
        assert_eq!(
            schedule(Some(&big), Rating::Easy).0.interval_days,
            MAX_INTERVAL_DAYS
        );
    }
}
