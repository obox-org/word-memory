//! FSRS-5 (Free Spaced Repetition Scheduler v5) scientific memory curve engine.
//!
//! Reference model:
//! - Retrievability: R(t, S) = (1 + FACTOR * t / S)^DECAY, where DECAY = -0.5, FACTOR = 19/81
//! - Ratings: 1 = Again (忘记), 2 = Hard (困难), 3 = Good (记得), 4 = Easy (简单)
//! - Desired retention: 90%

use serde::{Deserialize, Serialize};

const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, // w0..w3: initial stability S0(G)
    7.1949, 0.5345, 1.4604, 0.0046,    // w4..w7: difficulty D0 & mean reversion
    1.54575, 0.1192, 1.01925,          // w8..w10: recall stability growth
    1.9395, 0.11, 0.29605, 2.2698,     // w11..w14: post-lapse forget stability
    0.2315, 2.9898,                    // w15: hard penalty, w16: easy bonus
    0.51655, 0.6621,                   // w17..w18: same-day short-term stability
];

const DECAY: f64 = -0.5;
const FACTOR: f64 = 19.0 / 81.0;
const TARGET_RETENTION: f64 = 0.90;
const MAX_INTERVAL_DAYS: f64 = 36500.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsrsState {
    pub state: String, // "new" | "learning" | "review" | "relearning"
    pub stability: f64,
    pub difficulty: f64,
    pub reps: i64,
    pub lapses: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsrsOutcome {
    pub state: String,
    pub stability: f64,
    pub difficulty: f64,
    pub reps: i64,
    pub lapses: i64,
    pub scheduled_days: f64,
    pub interval_seconds: i64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RatingPreview {
    pub rating: i32,
    pub label: String,
    pub scheduled_days: f64,
    pub interval_seconds: i64,
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() {
        lo
    } else if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn init_stability(rating: i32) -> f64 {
    let idx = (rating.clamp(1, 4) - 1) as usize;
    W[idx].max(0.1)
}

fn init_difficulty(rating: i32) -> f64 {
    let g = rating.clamp(1, 4) as f64;
    let d = W[4] - (W[5] * (g - 1.0)).exp() + 1.0;
    clamp(d, 1.0, 10.0)
}

pub fn retrievability(elapsed_days: f64, stability: f64) -> f64 {
    if stability <= 0.0 {
        return 0.0;
    }
    let t = elapsed_days.max(0.0);
    (1.0 + FACTOR * t / stability).powf(DECAY).clamp(0.0, 1.0)
}

fn next_difficulty(d: f64, rating: i32) -> f64 {
    let g = rating.clamp(1, 4) as f64;
    let delta_d = -W[6] * (g - 3.0);
    // Linear damping toward bounds
    let d_next = d + delta_d * (10.0 - d) / 9.0;
    let d0_easy = init_difficulty(4);
    let mean_reverted = W[7] * d0_easy + (1.0 - W[7]) * d_next;
    clamp(mean_reverted, 1.0, 10.0)
}

fn short_term_stability(s: f64, rating: i32) -> f64 {
    let g = rating.clamp(1, 4) as f64;
    (s * (W[17] * (g - 3.0 + W[18])).exp()).max(0.1)
}

fn next_recall_stability(d: f64, s: f64, r: f64, rating: i32) -> f64 {
    let hard_penalty = if rating == 2 { W[15] } else { 1.0 };
    let easy_bonus = if rating == 4 { W[16] } else { 1.0 };
    let inc = W[8].exp()
        * (11.0 - d)
        * s.powf(-W[9])
        * ((W[10] * (1.0 - r)).exp() - 1.0)
        * hard_penalty
        * easy_bonus;
    (s * (1.0 + inc.max(0.0))).max(0.1)
}

fn next_forget_stability(d: f64, s: f64, r: f64) -> f64 {
    let raw = W[11]
        * d.powf(-W[12])
        * ((s + 1.0).powf(W[13]) - 1.0)
        * (W[14] * (1.0 - r)).exp();
    raw.min(s).max(0.1)
}

fn interval_from_stability(stability: f64) -> f64 {
    let factor_ret = TARGET_RETENTION.powf(1.0 / DECAY) - 1.0;
    let days = (stability / FACTOR) * factor_ret;
    clamp(days.round().max(1.0), 1.0, MAX_INTERVAL_DAYS)
}

pub fn format_interval_zh(seconds: i64) -> String {
    if seconds < 60 {
        return "即将".to_string();
    }
    let minutes = (seconds as f64 / 60.0).round() as i64;
    if minutes < 60 {
        return format!("{minutes}分钟");
    }
    let hours = (seconds as f64 / 3600.0).round() as i64;
    if hours < 24 {
        return format!("{hours}小时");
    }
    let days = (seconds as f64 / 86400.0).round() as i64;
    if days < 30 {
        return format!("{days}天");
    }
    if days < 365 {
        let months = (days as f64 / 30.0).round() as i64;
        return format!("{months}个月");
    }
    let years = (days as f64 / 365.0 * 10.0).round() / 10.0;
    format!("{years:.1}年")
}

/// Schedule next memory state using FSRS-5.
/// `rating`: 1 = Again, 2 = Hard, 3 = Good, 4 = Easy.
pub fn schedule(current: &FsrsState, rating: i32, elapsed_days: f64) -> FsrsOutcome {
    let rating = rating.clamp(1, 4);
    let is_new = current.state == "new" || current.reps <= 0 || current.stability <= 0.0;

    let (new_state, new_s, new_d, new_reps, new_lapses, interval_seconds, scheduled_days) =
        if is_new {
            let s0 = init_stability(rating);
            let d0 = init_difficulty(rating);
            match rating {
                1 => (
                    "learning".to_string(),
                    s0,
                    d0,
                    1,
                    current.lapses + 1,
                    10 * 60, // 10 minutes
                    10.0 / 1440.0,
                ),
                2 => (
                    "learning".to_string(),
                    s0,
                    d0,
                    1,
                    current.lapses,
                    6 * 3600, // 6 hours
                    0.25,
                ),
                3 => {
                    let days = interval_from_stability(s0);
                    (
                        "review".to_string(),
                        s0,
                        d0,
                        1,
                        current.lapses,
                        (days * 86400.0) as i64,
                        days,
                    )
                }
                _ => {
                    let days = interval_from_stability(s0).max(4.0);
                    (
                        "review".to_string(),
                        s0,
                        d0,
                        1,
                        current.lapses,
                        (days * 86400.0) as i64,
                        days,
                    )
                }
            }
        } else {
            let r = retrievability(elapsed_days, current.stability);
            let d_next = next_difficulty(current.difficulty, rating);
            let s_next = if rating == 1 {
                next_forget_stability(current.difficulty, current.stability, r)
            } else if elapsed_days < 1.0 {
                short_term_stability(current.stability, rating)
            } else {
                next_recall_stability(current.difficulty, current.stability, r, rating)
            };

            match rating {
                1 => (
                    "relearning".to_string(),
                    s_next,
                    d_next,
                    current.reps + 1,
                    current.lapses + 1,
                    10 * 60,
                    10.0 / 1440.0,
                ),
                2 => {
                    let mut days = interval_from_stability(s_next);
                    if current.state == "learning" || current.state == "relearning" {
                        days = days.min(1.0);
                    }
                    (
                        "review".to_string(),
                        s_next,
                        d_next,
                        current.reps + 1,
                        current.lapses,
                        (days * 86400.0) as i64,
                        days,
                    )
                }
                3 => {
                    let days = interval_from_stability(s_next);
                    (
                        "review".to_string(),
                        s_next,
                        d_next,
                        current.reps + 1,
                        current.lapses,
                        (days * 86400.0) as i64,
                        days,
                    )
                }
                _ => {
                    let good_days = interval_from_stability(
                        next_recall_stability(current.difficulty, current.stability, r, 3),
                    );
                    let days = interval_from_stability(s_next).max(good_days + 1.0);
                    (
                        "review".to_string(),
                        s_next,
                        d_next,
                        current.reps + 1,
                        current.lapses,
                        (days * 86400.0) as i64,
                        days,
                    )
                }
            }
        };

    FsrsOutcome {
        state: new_state,
        stability: (new_s * 1000.0).round() / 1000.0,
        difficulty: (new_d * 1000.0).round() / 1000.0,
        reps: new_reps,
        lapses: new_lapses,
        scheduled_days,
        interval_seconds,
        label: format_interval_zh(interval_seconds),
    }
}

pub fn preview_all_ratings(current: &FsrsState, elapsed_days: f64) -> Vec<RatingPreview> {
    (1..=4)
        .map(|rating| {
            let out = schedule(current, rating, elapsed_days);
            RatingPreview {
                rating,
                label: out.label,
                scheduled_days: out.scheduled_days,
                interval_seconds: out.interval_seconds,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fsrs_new_card_progression() {
        let initial = FsrsState {
            state: "new".to_string(),
            stability: 0.0,
            difficulty: 5.0,
            reps: 0,
            lapses: 0,
        };
        let previews = preview_all_ratings(&initial, 0.0);
        assert_eq!(previews.len(), 4);
        assert!(previews[0].interval_seconds < previews[1].interval_seconds);
        assert!(previews[1].interval_seconds < previews[2].interval_seconds);
        assert!(previews[2].interval_seconds < previews[3].interval_seconds);

        let after_good = schedule(&initial, 3, 0.0);
        assert_eq!(after_good.state, "review");
        assert!(after_good.scheduled_days >= 1.0);

        let second_state = FsrsState {
            state: after_good.state.clone(),
            stability: after_good.stability,
            difficulty: after_good.difficulty,
            reps: after_good.reps,
            lapses: after_good.lapses,
        };
        let after_review = schedule(&second_state, 3, after_good.scheduled_days);
        assert!(after_review.stability > after_good.stability);
        assert!(after_review.scheduled_days > after_good.scheduled_days);

        let after_lapse = schedule(&second_state, 1, after_good.scheduled_days);
        assert_eq!(after_lapse.state, "relearning");
        assert_eq!(after_lapse.lapses, 1);
        assert!(after_lapse.stability <= second_state.stability);
    }
}
