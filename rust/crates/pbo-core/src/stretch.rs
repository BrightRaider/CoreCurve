//! Throughput-based clock-stretching evaluation, before/after comparison, and log-line codec.
//!
//! On Zen 4 and Zen 5, an overly deep negative Curve Optimizer offset does not always crash:
//! the core may report high clocks while delivering noticeably fewer instructions per second.
//! Comparing a deterministic pinned single-core micro-benchmark at the starting value against the
//! tuned value catches silent performance loss and produces an easy-to-read before/after summary.

use std::collections::BTreeMap;

/// Default relative throughput drop (%) that flags likely clock stretching.
pub const DEFAULT_DROP_THRESHOLD_PCT: f64 = 5.0;

/// Verdict of comparing tuned throughput against baseline throughput on the same core.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Normal,
    Stretching { drop_pct: f64 },
}

/// One core's measured baseline and tuned throughput.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchRecord {
    pub baseline_ops: f64,
    pub tuned_ops: f64,
    pub delta_pct: f64,
    pub stretching: bool,
}

/// Aggregate throughput summary across all measured cores.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub cores_measured: usize,
    pub avg_delta_pct: f64,
    pub stretching_cores: Vec<usize>,
}

/// Percentage change from `baseline` to `tuned`, e.g. `+2.5` or `-6.0`.
pub fn delta_pct(baseline: f64, tuned: f64) -> Option<f64> {
    if baseline > 0.0 && tuned > 0.0 && baseline.is_finite() && tuned.is_finite() {
        Some((tuned - baseline) / baseline * 100.0)
    } else {
        None
    }
}

/// Judges whether `tuned_ops` indicates clock stretching compared to `baseline_ops`.
pub fn evaluate(baseline_ops: f64, tuned_ops: f64, threshold_pct: f64) -> Verdict {
    match delta_pct(baseline_ops, tuned_ops) {
        Some(delta) if delta <= -threshold_pct.abs() => Verdict::Stretching { drop_pct: -delta },
        _ => Verdict::Normal,
    }
}

/// Summarizes all measured core comparisons.
pub fn summarize(records: &BTreeMap<usize, BenchRecord>) -> Option<Summary> {
    if records.is_empty() {
        return None;
    }
    let sum: f64 = records.values().map(|r| r.delta_pct).sum();
    let stretching_cores = records
        .iter()
        .filter(|(_, r)| r.stretching)
        .map(|(core, _)| *core)
        .collect();
    Some(Summary {
        cores_measured: records.len(),
        avg_delta_pct: sum / records.len() as f64,
        stretching_cores,
    })
}

const MARKER: &str = "throughput vs start:";

/// Formats a structured log line understood by [`read_line`].
pub fn line(core: usize, baseline_ops: f64, tuned_ops: f64, verdict: Verdict) -> String {
    let delta = delta_pct(baseline_ops, tuned_ops).unwrap_or(0.0);
    let tag = match verdict {
        Verdict::Normal => "ok",
        Verdict::Stretching { .. } => "STRETCHING",
    };
    format!(
        "core {core:2}: {MARKER} {delta:+.1} % ({baseline_ops:.0} -> {tuned_ops:.0} ops/s) [{tag}]"
    )
}

/// Parses a line emitted by [`line`] back into `(core, BenchRecord)`.
pub fn read_line(text: &str) -> Option<(usize, BenchRecord)> {
    let (head, rest) = text.split_once(MARKER)?;
    let core = head
        .rsplit_once("core")?
        .1
        .trim()
        .trim_end_matches(':')
        .parse()
        .ok()?;
    let (pct_str, after_pct) = rest.trim().split_once(" % (")?;
    let delta_pct: f64 = pct_str.trim().parse().ok()?;
    let (nums, tag_part) = after_pct.split_once(" ops/s)")?;
    let (base_str, tuned_str) = nums.split_once(" -> ")?;
    let baseline_ops: f64 = base_str.trim().parse().ok()?;
    let tuned_ops: f64 = tuned_str.trim().parse().ok()?;
    let stretching = tag_part.contains("STRETCHING");
    Some((
        core,
        BenchRecord {
            baseline_ops,
            tuned_ops,
            delta_pct,
            stretching,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_normal_gain_and_clock_stretching_drop() {
        assert_eq!(
            evaluate(1_000_000.0, 1_025_000.0, DEFAULT_DROP_THRESHOLD_PCT),
            Verdict::Normal
        );
        assert_eq!(
            evaluate(1_000_000.0, 960_000.0, DEFAULT_DROP_THRESHOLD_PCT),
            Verdict::Normal
        );
        match evaluate(1_000_000.0, 930_000.0, DEFAULT_DROP_THRESHOLD_PCT) {
            Verdict::Stretching { drop_pct } => assert!((drop_pct - 7.0).abs() < 0.01),
            other => panic!("expected stretching, got {other:?}"),
        }
        assert_eq!(delta_pct(0.0, 100.0), None);
    }

    #[test]
    fn line_round_trips_and_summarizes() {
        let ok_line = line(0, 1_000_000.0, 1_030_000.0, Verdict::Normal);
        let bad_line = line(
            4,
            1_000_000.0,
            920_000.0,
            Verdict::Stretching { drop_pct: 8.0 },
        );
        let (c0, r0) = read_line(&format!("12:00:00 [1] {ok_line}")).unwrap();
        let (c4, r4) = read_line(&bad_line).unwrap();
        assert_eq!(c0, 0);
        assert!(!r0.stretching);
        assert!((r0.delta_pct - 3.0).abs() < 0.01);
        assert_eq!(c4, 4);
        assert!(r4.stretching);
        assert!((r4.delta_pct + 8.0).abs() < 0.01);

        let mut map = BTreeMap::new();
        map.insert(c0, r0);
        map.insert(c4, r4);
        let s = summarize(&map).unwrap();
        assert_eq!(s.cores_measured, 2);
        assert_eq!(s.stretching_cores, vec![4]);
        assert!((s.avg_delta_pct + 2.5).abs() < 0.01);
    }
}
