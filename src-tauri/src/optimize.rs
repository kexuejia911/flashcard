//! 用自己的复习记录优化 FSRS 参数（纯函数，不碰数据库）。
//!
//! 做法和 FSRS 官方优化器一样：用一组参数按时间顺序重放每张卡的复习记录，
//! 每次隔天以上的复习都先算"这时还记得的概率" R，再和实际（选了重来就是忘了）比，
//! 对数损失越小说明参数越贴合这个人的记忆。用 Adam 梯度下降找损失最小的参数，
//! 梯度用中心差分算（参数只有 19 个，够快）。
//!
//! 记录少时容易过拟合，所以损失里加了一项把参数往默认值拉的惩罚，记录越多拉得越轻；
//! 参数始终夹在 `srs::W_BOUNDS` 里。

use crate::srs::{DAY, DEFAULT_W, Memory, Rating, clip_weights, next_memory, retrievability};
use serde::Serialize;
use std::fmt;

/// 至少要这么多次隔天以上的复习才优化
pub const MIN_REVIEWS: usize = 400;
const ITERATIONS: usize = 300;
const LEARNING_RATE: f64 = 0.05;
/// 往默认值拉的强度：相当于每个参数多了这么多条"支持默认值"的记录
const PRIOR_STRENGTH: f64 = 4.0;

/// 一张卡按时间排好的复习记录：(复习时间, 评分)
pub type History = Vec<(i64, Rating)>;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Optimized {
    /// 优化后的 19 个参数；没有比默认更好时就是默认参数
    pub weights: Vec<f64>,
    /// 用了多少次隔天以上的复习
    pub reviews: usize,
    /// 默认参数的平均对数损失
    pub loss_before: f64,
    /// 优化后参数的平均对数损失
    pub loss_after: f64,
    /// 有没有找到比默认更好的参数
    pub improved: bool,
}

#[derive(Debug, PartialEq)]
pub enum OptimizeError {
    NotEnough { have: usize },
}

impl fmt::Display for OptimizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OptimizeError::NotEnough { have } => write!(
                f,
                "复习记录还不够：至少要 {MIN_REVIEWS} 次隔天以上的复习，现在有 {have} 次"
            ),
        }
    }
}

/// 要不要自动优化：隔天以上的复习够 [`MIN_REVIEWS`] 次，并且从没优化过，
/// 或者比上次优化时多了 20%（至少 100 次）
pub fn should_optimize(eligible: usize, last: Option<usize>) -> bool {
    eligible >= MIN_REVIEWS && last.is_none_or(|l| eligible >= l + (l / 5).max(100))
}

/// 隔天以上的复习次数（参与计算损失的次数），和参数无关
pub fn eligible_reviews(histories: &[History]) -> usize {
    histories
        .iter()
        .map(|h| h.windows(2).filter(|p| p[1].0 - p[0].0 >= DAY).count())
        .sum()
}

/// 用参数 `w` 重放所有复习记录，返回对数损失之和
pub fn total_loss(histories: &[History], w: &[f64; 19]) -> f64 {
    let mut sum = 0.0;
    for h in histories {
        let mut mem: Option<Memory> = None;
        for &(at, rating) in h {
            if let Some((s, _, last)) = mem
                && at - last >= DAY
            {
                let r = retrievability((at - last) as f64 / DAY as f64, s).clamp(1e-4, 1.0 - 1e-4);
                sum -= if rating == Rating::Again {
                    (1.0 - r).ln()
                } else {
                    r.ln()
                };
            }
            let (s, d) = next_memory(w, mem, rating, at);
            mem = Some((s, d, at));
        }
    }
    sum
}

/// 每个参数的尺度：梯度下降在"参数 / 尺度"上做，大参数（初始稳定性几到几十天）和小参数一样好调
fn scales() -> [f64; 19] {
    DEFAULT_W.map(|d| d.abs().max(0.1))
}

/// 优化目标：平均对数损失 + 往默认值拉的惩罚
fn objective(histories: &[History], w: &[f64; 19], n: usize, scale: &[f64; 19]) -> f64 {
    let prior: f64 = w
        .iter()
        .zip(DEFAULT_W.iter())
        .zip(scale.iter())
        .map(|((x, d), s)| ((x - d) / s).powi(2))
        .sum();
    (total_loss(histories, w) + PRIOR_STRENGTH * prior) / n as f64
}

/// 用复习记录优化参数
pub fn optimize(histories: &[History]) -> Result<Optimized, OptimizeError> {
    let n = eligible_reviews(histories);
    if n < MIN_REVIEWS {
        return Err(OptimizeError::NotEnough { have: n });
    }
    let scale = scales();
    let mut w = DEFAULT_W;
    let mut best = (objective(histories, &w, n, &scale), w);
    let (mut m, mut v) = ([0.0f64; 19], [0.0f64; 19]);
    let (beta1, beta2, eps, h) = (0.9, 0.999, 1e-8, 1e-4);

    for t in 1..=ITERATIONS {
        // 中心差分求梯度（对 参数 / 尺度）
        let mut grad = [0.0f64; 19];
        for i in 0..19 {
            let mut plus = w;
            let mut minus = w;
            plus[i] += h * scale[i];
            minus[i] -= h * scale[i];
            grad[i] = (objective(histories, &plus, n, &scale)
                - objective(histories, &minus, n, &scale))
                / (2.0 * h);
        }
        // 学习率线性降到 1/10
        let lr = LEARNING_RATE * (1.0 - 0.9 * t as f64 / ITERATIONS as f64);
        for i in 0..19 {
            m[i] = beta1 * m[i] + (1.0 - beta1) * grad[i];
            v[i] = beta2 * v[i] + (1.0 - beta2) * grad[i] * grad[i];
            let m_hat = m[i] / (1.0 - beta1.powi(t as i32));
            let v_hat = v[i] / (1.0 - beta2.powi(t as i32));
            w[i] -= lr * m_hat / (v_hat.sqrt() + eps) * scale[i];
        }
        clip_weights(&mut w);
        let obj = objective(histories, &w, n, &scale);
        if obj < best.0 {
            best = (obj, w);
        }
    }

    let loss_before = total_loss(histories, &DEFAULT_W) / n as f64;
    let loss_after = total_loss(histories, &best.1) / n as f64;
    let improved = loss_after < loss_before;
    let weights = if improved { best.1 } else { DEFAULT_W };
    Ok(Optimized {
        weights: weights.to_vec(),
        reviews: n,
        loss_before,
        loss_after: loss_after.min(loss_before),
        improved,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::srs::{Params, SrsState, W_BOUNDS, schedule_fuzzed, unit_random};

    const T0: i64 = 1_700_000_000;

    /// 按"真实"参数模拟一个人复习：每次到期就复习，记不记得按真实的 R 随机决定
    fn simulate(truth: &[f64; 19], cards: u64, days: i64) -> Vec<History> {
        let params = Params {
            w: *truth,
            retention: 0.9,
        };
        let mut out = Vec::new();
        for c in 0..cards {
            let mut h = Vec::new();
            let mut state: Option<SrsState> = None;
            let mut at = T0 + (c as i64 % 30) * DAY;
            let mut k = 0u64;
            while at < T0 + days * DAY {
                k += 1;
                let u = unit_random(c * 10_000 + k);
                let rating = match state {
                    None => [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy]
                        [(u * 4.0) as usize],
                    Some(s) => {
                        let elapsed = (at - s.last_review) as f64 / DAY as f64;
                        // 同一天的学习步骤里一般记得
                        let r = if elapsed < 1.0 {
                            0.95
                        } else {
                            retrievability(elapsed, s.stability)
                        };
                        if u >= r {
                            Rating::Again
                        } else if u < r * 0.1 {
                            Rating::Easy
                        } else if u > r * 0.85 {
                            Rating::Hard
                        } else {
                            Rating::Good
                        }
                    }
                };
                h.push((at, rating));
                let (next, due_in) =
                    schedule_fuzzed(&params, state.as_ref(), rating, at, c * 7 + k);
                state = Some(next);
                at += due_in;
            }
            out.push(h);
        }
        out
    }

    #[test]
    fn when_to_optimize() {
        assert!(!should_optimize(399, None));
        assert!(should_optimize(400, None));
        assert!(!should_optimize(499, Some(400)));
        assert!(should_optimize(500, Some(400)));
        assert!(!should_optimize(1199, Some(1000)));
        assert!(should_optimize(1200, Some(1000)));
        // 删了单词记录变少了：不重新优化
        assert!(!should_optimize(800, Some(1000)));
    }

    #[test]
    fn not_enough_reviews() {
        let h = simulate(&DEFAULT_W, 5, 60);
        let have = eligible_reviews(&h);
        assert!(have < MIN_REVIEWS);
        assert_eq!(optimize(&h), Err(OptimizeError::NotEnough { have }));
        assert!(
            OptimizeError::NotEnough { have: 12 }
                .to_string()
                .contains("现在有 12 次")
        );
    }

    #[test]
    fn eligible_counts_only_reviews_a_day_apart() {
        let h = vec![vec![
            (T0, Rating::Good),
            (T0 + 600, Rating::Good),
            (T0 + DAY, Rating::Good),
            (T0 + 3 * DAY, Rating::Again),
        ]];
        // T0+600 → T0+DAY 不到一天（差 600 秒），只有最后一次算
        assert_eq!(eligible_reviews(&h), 1);
        assert!(total_loss(&h, &DEFAULT_W) > 0.0);
    }

    #[test]
    fn learns_a_different_memory() {
        // 这个人记得比默认参数假设的差很多：初始稳定性小、遗忘后恢复得慢
        let mut truth = DEFAULT_W;
        for x in &mut truth[0..4] {
            *x *= 0.3;
        }
        truth[8] = 1.0;
        truth[11] = 1.2;
        let h = simulate(&truth, 300, 150);
        assert!(
            eligible_reviews(&h) >= MIN_REVIEWS,
            "{}",
            eligible_reviews(&h)
        );

        let res = optimize(&h).unwrap();
        assert!(res.improved);
        assert!(res.loss_after < res.loss_before - 0.01, "{res:?}");
        let w: [f64; 19] = res.weights.clone().try_into().unwrap();
        // 优化后的参数在允许范围里，初始稳定性递增，并且往真实的方向走了
        for (x, (lo, hi)) in w.iter().zip(W_BOUNDS) {
            assert!((lo..=hi).contains(x));
        }
        assert!(w[0] <= w[1] && w[1] <= w[2] && w[2] <= w[3]);
        assert!(w[2] < DEFAULT_W[2], "{w:?}");
        // 真实参数的损失是理论上能做到的，优化结果应该离它不远
        let truth_loss = total_loss(&h, &truth) / res.reviews as f64;
        assert!(
            res.loss_after < truth_loss + 0.02,
            "{} {truth_loss}",
            res.loss_after
        );
    }

    #[test]
    fn default_like_memory_stays_close_to_default() {
        let h = simulate(&DEFAULT_W, 300, 150);
        let res = optimize(&h).unwrap();
        assert!(res.loss_after <= res.loss_before);
        assert!((res.loss_before - res.loss_after) < 0.02, "{res:?}");
    }
}
