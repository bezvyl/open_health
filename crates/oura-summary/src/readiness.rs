//! Readiness and rest-need — two scores you can argue with.
//!
//! Like [`crate::sleep_score`], these are built from *published* physiology, not fitted
//! against a vendor's black box, and every threshold is meant to trace to a source.
//! They are wellness signals over a handful of noisy nightly numbers, not a diagnosis.
//!
//! ## What the evidence actually supports
//!
//! The honest state of the literature (see the project notes for the full read):
//!
//! * The **inputs** are sound. Reviews of commercial "readiness" scores find they almost
//!   all lean on the same four things — HRV, resting HR, physical activity and sleep —
//!   and those are the signals with real recovery literature behind them. The **composite
//!   formulas**, by contrast, have little independent validation, so we keep ours simple,
//!   transparent and componentised rather than pretending to a proprietary magic number.
//! * **Nocturnal HRV** is the single best-validated thing an Oura-class ring measures
//!   (agreement with ECG, CCC ≈ 0.97–0.99), which is why it carries weight here while
//!   *daytime* HRV — gappy and weakly validated — does not feed these two scores.
//! * Recovery is judged **against your own baseline**, not a population range: the
//!   between-person spread of HRV and RHR dwarfs the night-to-night change that means
//!   something (Plews et al., *Sports Med* 2013; Buchheit, *Front Physiol* 2014).
//! * **Rest-need is a multi-day signal, not today's.** A single low night is noise; a
//!   *run* of suppressed HRV with a rising resting HR is the autonomic fingerprint of
//!   accumulating fatigue / functional overreaching (Plews et al. 2013; Stanley et al.,
//!   *Sports Med* 2013; Bellenger et al., *Sports Med* 2016). Sleep debt is the other
//!   half, from the same NSF duration science the sleep score already uses.
//!
//! ## Sources
//!
//! * **Plews DJ, et al. "Training adaptation and heart rate variability in elite
//!   endurance athletes." Sports Med 2013;43(9):773–781.** Personal baselines, weekly
//!   averaging, and HRV suppression as an overreaching marker.
//! * **Buchheit M. "Monitoring training status with HR measures." Front Physiol
//!   2014;5:73.** HRV/RHR respond to acute and chronic load; interpret vs the individual.
//! * **Stanley J, et al. "Cardiac parasympathetic reactivation following exercise."
//!   Sports Med 2013;43(12):1259–1277.** Time course of parasympathetic recovery.
//! * **Bellenger CR, et al. "Monitoring athletic training status through autonomic HR
//!   regulation: a systematic review and meta-analysis." Sports Med 2016;46(10):
//!   1461–1486.** Direction of HRV change with functional vs non-functional overreaching.
//! * Sleep duration/debt bands: **Hirshkowitz 2015** (NSF duration), as in `sleep_score`.
//!
//! The curves below are deliberately gentle piecewise lines, not cliffs: the science
//! supports *direction and relative magnitude*, not sharp individual cut-offs.

use crate::sleep_score::curve;
use serde_json::{json, Value};

/// A night's HRV must sit at least this fraction below the personal baseline to count as
/// a "strained" night for the rest-need streak. ~10% is a common stand-in for a
/// meaningful (greater-than-trivial) day-to-day HRV change in the HRV-guided-training
/// literature; below it, night-to-night wobble dominates.
pub const STRAINED_HRV_FRACTION: f64 = 0.90;

/// Everything these two scores can use. All optional: a component with no input drops
/// out of the weighting and the rest renormalise (same contract as `sleep_score`), so a
/// sparse night still scores on what it has instead of being punished for what the ring
/// missed.
#[derive(Default, Clone, Copy)]
pub struct ScoreInput {
    /// Tonight's published-norms sleep score (0–100), if the night could be staged.
    pub sleep_score: Option<f64>,
    /// Tonight's mean nocturnal HRV (ms) and its z vs the wearer's own baseline.
    pub hrv_ms: Option<f64>,
    pub hrv_z: Option<f64>,
    /// Tonight's lowest resting HR (bpm) and its z vs the wearer's own baseline.
    pub rhr: Option<f64>,
    pub rhr_z: Option<f64>,
    /// Tonight's skin temperature as a deviation (°C) from the wearer's own baseline.
    pub temp_dev_c: Option<f64>,
    /// Cumulative sleep debt in minutes (positive = in debt).
    pub sleep_debt_min: Option<f64>,
    /// How many consecutive most-recent nights ran HRV at least
    /// [`STRAINED_HRV_FRACTION`] below baseline.
    pub strained_nights: Option<u32>,
}

struct Component {
    key: &'static str,
    score: f64,
    weight: f64,
    detail: Value,
}

/// Combine weighted components, renormalising for whatever was missing, into the same
/// JSON shape `sleep_score` emits so one card can render any of the three scores.
fn combine(components: Vec<Component>, basis: &str) -> Value {
    if components.is_empty() {
        return Value::Null;
    }
    let total_weight: f64 = components.iter().map(|c| c.weight).sum();
    let score: f64 = components.iter().map(|c| c.score * c.weight).sum::<f64>() / total_weight;
    json!({
        "score": score.round(),
        "components": components
            .iter()
            .map(|c| json!({
                "key": c.key,
                "score": c.score.round(),
                "weight": ((c.weight / total_weight) * 100.0).round() / 100.0,
                "detail": c.detail,
            }))
            .collect::<Vec<_>>(),
        "basis": basis,
    })
}

/// **Readiness** — how recovered you are *this morning*. High is good.
///
/// A weighted blend of last night's sleep, standing sleep debt, and three nocturnal
/// autonomic signals read against your own baseline (HRV up = good, resting HR up = bad,
/// a temperature swing in either direction = unsettled).
pub fn readiness(input: &ScoreInput) -> Value {
    let mut components = Vec::new();

    // ── last night's sleep (the biggest single input to feeling ready) ───────────
    if let Some(s) = input.sleep_score {
        components.push(Component {
            key: "sleep",
            score: s.clamp(0.0, 100.0),
            weight: 0.35,
            detail: json!({ "sleep_score": s.round(), "source": "published-norms sleep score" }),
        });
    }

    // ── standing sleep debt (NSF duration science, via sleep_debt) ───────────────
    if let Some(debt) = input.sleep_debt_min {
        components.push(Component {
            key: "sleep_debt",
            // 0 h debt is ideal; ~9 h (540 min) of accumulated debt is "high".
            score: curve(debt, &[(0.0, 100.0), (180.0, 85.0), (360.0, 60.0), (540.0, 35.0), (720.0, 10.0)]),
            weight: 0.15,
            detail: json!({ "debt_min": debt.round(), "source": "Hirshkowitz 2015 (NSF duration)" }),
        });
    }

    // ── nocturnal HRV vs your own baseline (above baseline = recovered) ──────────
    if let Some(z) = input.hrv_z {
        components.push(Component {
            key: "hrv",
            score: curve(z, &[(-3.0, 10.0), (-2.0, 35.0), (-1.0, 70.0), (0.0, 90.0), (1.5, 100.0)]),
            weight: 0.25,
            detail: json!({
                "hrv_ms": input.hrv_ms.map(|v| v.round()),
                "z": (z * 10.0).round() / 10.0,
                "note": "vs your own baseline, not a population range",
                "source": "Plews 2013 / Buchheit 2014",
            }),
        });
    }

    // ── resting HR vs your own baseline (elevated = strain / something brewing) ───
    if let Some(z) = input.rhr_z {
        components.push(Component {
            key: "rhr",
            score: curve(z, &[(-2.0, 100.0), (0.0, 90.0), (1.0, 70.0), (2.0, 40.0), (3.5, 10.0)]),
            weight: 0.15,
            detail: json!({
                "rhr": input.rhr.map(|v| v.round()),
                "z": (z * 10.0).round() / 10.0,
                "source": "Buchheit 2014",
            }),
        });
    }

    // ── skin-temperature deviation (either direction is unsettled) ───────────────
    if let Some(dev) = input.temp_dev_c {
        components.push(Component {
            key: "temp",
            score: curve(dev.abs(), &[(0.0, 100.0), (0.3, 95.0), (0.6, 75.0), (1.0, 45.0), (1.5, 20.0)]),
            weight: 0.10,
            detail: json!({ "deviation_c": (dev * 100.0).round() / 100.0, "source": "temperature deviation" }),
        });
    }

    combine(components, "published physiology (NSF 2015, Plews 2013, Buchheit 2014)")
}

/// **Rest-need** — how much your body is asking you to back off. High means *rest more*.
///
/// Deliberately a multi-day, slow signal, not the inverse of this morning's readiness:
/// it rises with accumulated sleep debt, with a *run* of nights of suppressed HRV, and
/// with an elevated resting HR — the autonomic signature of accumulating fatigue.
pub fn rest_need(input: &ScoreInput) -> Value {
    let mut components = Vec::new();

    // ── accumulated sleep debt ───────────────────────────────────────────────────
    if let Some(debt) = input.sleep_debt_min {
        components.push(Component {
            key: "sleep_debt",
            score: curve(debt, &[(0.0, 0.0), (180.0, 25.0), (360.0, 55.0), (540.0, 80.0), (720.0, 100.0)]),
            weight: 0.40,
            detail: json!({ "debt_min": debt.round(), "source": "Hirshkowitz 2015 (NSF duration)" }),
        });
    }

    // ── a RUN of suppressed-HRV nights (the overreaching fingerprint) ────────────
    if let Some(nights) = input.strained_nights {
        components.push(Component {
            key: "hrv_suppression",
            score: curve(
                nights as f64,
                &[(0.0, 0.0), (1.0, 20.0), (2.0, 50.0), (3.0, 75.0), (5.0, 100.0)],
            ),
            weight: 0.35,
            detail: json!({
                "consecutive_nights": nights,
                "threshold": format!("HRV ≥{}% below baseline", ((1.0 - STRAINED_HRV_FRACTION) * 100.0).round()),
                "source": "Plews 2013 / Bellenger 2016",
            }),
        });
    }

    // ── elevated resting HR tonight ──────────────────────────────────────────────
    if let Some(z) = input.rhr_z {
        components.push(Component {
            key: "rhr",
            score: curve(z, &[(-1.0, 0.0), (0.0, 10.0), (1.0, 50.0), (2.0, 80.0), (3.5, 100.0)]),
            weight: 0.25,
            detail: json!({
                "rhr": input.rhr.map(|v| v.round()),
                "z": (z * 10.0).round() / 10.0,
                "source": "Buchheit 2014",
            }),
        });
    }

    combine(components, "published physiology (NSF 2015, Plews 2013, Bellenger 2016)")
}

/// Both scores in one object, for the top-level summary's `scores` block.
pub fn build_scores(input: &ScoreInput) -> Value {
    json!({
        "readiness": readiness(input),
        "rest_need": rest_need(input),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recovered() -> ScoreInput {
        ScoreInput {
            sleep_score: Some(90.0),
            hrv_ms: Some(65.0),
            hrv_z: Some(0.8),
            rhr: Some(48.0),
            rhr_z: Some(-0.5),
            temp_dev_c: Some(0.1),
            sleep_debt_min: Some(30.0),
            strained_nights: Some(0),
        }
    }

    #[test]
    fn a_recovered_morning_scores_high_and_asks_for_little_rest() {
        let r = readiness(&recovered());
        let n = rest_need(&recovered());
        assert!(r["score"].as_f64().unwrap() >= 85.0, "{r}");
        assert!(n["score"].as_f64().unwrap() <= 20.0, "{n}");
    }

    #[test]
    fn a_strained_week_lowers_readiness_and_raises_rest_need() {
        let strained = ScoreInput {
            sleep_score: Some(55.0),
            hrv_ms: Some(38.0),
            hrv_z: Some(-2.2),
            rhr: Some(58.0),
            rhr_z: Some(2.0),
            temp_dev_c: Some(0.4),
            sleep_debt_min: Some(500.0),
            strained_nights: Some(4),
        };
        let r = readiness(&strained);
        let n = rest_need(&strained);
        assert!(r["score"].as_f64().unwrap() <= 50.0, "{r}");
        assert!(n["score"].as_f64().unwrap() >= 70.0, "{n}");
    }

    /// Rest-need is a multi-day signal: one ordinary dip should not spike it the way a
    /// sustained run does. Same sleep debt, only the HRV-suppression streak differs.
    #[test]
    fn rest_need_tracks_the_streak_not_a_single_dip() {
        let base = ScoreInput { sleep_debt_min: Some(120.0), rhr_z: Some(0.0), ..Default::default() };
        let one = rest_need(&ScoreInput { strained_nights: Some(1), ..base });
        let many = rest_need(&ScoreInput { strained_nights: Some(4), ..base });
        assert!(
            many["score"].as_f64().unwrap() > one["score"].as_f64().unwrap() + 15.0,
            "one {one} vs many {many}"
        );
    }

    /// Missing inputs must renormalise, not score zero: a model-free night with no
    /// hypnogram (no sleep score) still yields a readiness from HRV/RHR alone.
    #[test]
    fn missing_components_renormalise() {
        let partial = ScoreInput {
            sleep_score: None,
            temp_dev_c: None,
            sleep_debt_min: None,
            strained_nights: None,
            ..recovered()
        };
        let r = readiness(&partial);
        assert!(r["score"].as_f64().unwrap() >= 85.0, "{r}");
        let weights: f64 = r["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["weight"].as_f64().unwrap())
            .sum();
        assert!((weights - 1.0).abs() < 0.02, "weights must renormalise: {weights}");
    }

    #[test]
    fn nothing_in_nothing_out() {
        assert!(readiness(&ScoreInput::default()).is_null());
        assert!(rest_need(&ScoreInput::default()).is_null());
    }
}
