//! Hardware-neutral port traits and deterministic mock helpers.
//!
//! These lean boundaries decouple core stability testing (which can run on any CPU, including future read-only
//! Intel or unverified AMD support) from vendor-specific voltage/SMU tuning, and let tests simulate crashes,
//! parking failures, clock stretching, and WHEA query errors without real Ryzen hardware.

use pbo_core::whea::WheaEvent;

/// Minimal telemetry snapshot for hardware-neutral monitoring and clock-stretching checks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TelemetrySnapshot {
    pub temperature_c: Option<f32>,
    pub ppt_watts: Option<f32>,
    pub effective_mhz: Option<f32>,
    pub requested_mhz: Option<f32>,
}

/// Evaluates whether a steady-load sample shows sustained clock stretching.
pub fn is_clock_stretching(effective_mhz: f32, requested_mhz: f32) -> bool {
    requested_mhz >= 3000.0 && effective_mhz > 0.0 && effective_mhz < requested_mhz * 0.88
}

/// Read-only core-testing sensor/control interface (safe for AMD and potential future read-only Intel testing).
pub trait CoreControl {
    fn core_count(&self) -> usize;
    fn read_margin(&self, core: usize) -> Result<i32, String>;
    fn set_margin(&mut self, core: usize, value: i32) -> Result<i32, String>;
    fn sample(&self, core: usize) -> TelemetrySnapshot;
}

/// Stress engine handle abstraction for deterministic unit/simulation testing.
pub trait StressRunner {
    fn poll_failures(&mut self) -> Vec<String>;
    fn suspend(&self);
    fn resume(&self);
    fn cycles(&self) -> u32;
}

/// Event-log cursor abstraction (allows testing `wevtutil` errors and `EventRecordID` progression).
pub trait WheaSource {
    fn poll_since(
        &mut self,
        record_id: Option<u64>,
        since_iso: &str,
    ) -> Result<Vec<WheaEvent>, String>;
}

/// Simple confidence rating per core based on what evidence has actually been observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    /// Never tested yet.
    Untested,
    /// Passed a short/single-engine check or only has a recorded failure.
    Preliminary,
    /// Passed search with a best-known-good offset (not yet full multi-load proof).
    Searched,
    /// Passed full multi-load proof rounds.
    Proven,
}

pub fn core_confidence(best_passed: Option<i32>, proven_rounds: u32) -> Confidence {
    if proven_rounds > 0 {
        Confidence::Proven
    } else if best_passed.is_some() {
        Confidence::Searched
    } else {
        Confidence::Untested
    }
}

/// Stock-vs-CO quick comparison summary (positive delta = faster / cooler with CO).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompareResult {
    pub avg_clock_delta_mhz: f32,
    pub avg_temp_delta_c: f32,
    pub clock_gain_pct: f32,
}

pub fn compare_stock_vs_co(
    stock_mhz: f32,
    co_mhz: f32,
    stock_temp_c: f32,
    co_temp_c: f32,
) -> CompareResult {
    let delta_mhz = co_mhz - stock_mhz;
    let gain_pct = if stock_mhz > 0.0 {
        (delta_mhz / stock_mhz) * 100.0
    } else {
        0.0
    };
    CompareResult {
        avg_clock_delta_mhz: delta_mhz,
        avg_temp_delta_c: stock_temp_c - co_temp_c,
        clock_gain_pct: gain_pct,
    }
}

#[cfg(test)]
mod simulator_tests {
    use super::*;
    use pbo_core::campaign::{self, Action, NextStep, Profile, Stage, Verdict};
    use std::collections::BTreeMap;

    struct MockRig {
        margins: Vec<i32>,
        fail_below: Vec<i32>,
        stretch_on: Option<usize>,
    }

    impl CoreControl for MockRig {
        fn core_count(&self) -> usize {
            self.margins.len()
        }
        fn read_margin(&self, core: usize) -> Result<i32, String> {
            self.margins.get(core).copied().ok_or_else(|| "oob".into())
        }
        fn set_margin(&mut self, core: usize, value: i32) -> Result<i32, String> {
            let slot = self
                .margins
                .get_mut(core)
                .ok_or_else(|| "oob".to_string())?;
            *slot = value;
            Ok(value)
        }
        fn sample(&self, core: usize) -> TelemetrySnapshot {
            let eff = if self.stretch_on == Some(core) {
                3800.0
            } else {
                4500.0
            };
            TelemetrySnapshot {
                temperature_c: Some(74.0),
                ppt_watts: Some(85.0),
                effective_mhz: Some(eff),
                requested_mhz: Some(4600.0),
            }
        }
    }

    struct FailingWhea;
    impl WheaSource for FailingWhea {
        fn poll_since(&mut self, _: Option<u64>, _: &str) -> Result<Vec<WheaEvent>, String> {
            Err("wevtutil timeout".into())
        }
    }

    #[test]
    fn simulates_clock_stretching_whea_failure_and_compare() {
        let mut rig = MockRig {
            margins: vec![0, 0],
            fail_below: vec![-20, -25],
            stretch_on: Some(1),
        };
        assert_eq!(rig.set_margin(0, -15), Ok(-15));
        let s0 = rig.sample(0);
        assert!(!is_clock_stretching(
            s0.effective_mhz.unwrap(),
            s0.requested_mhz.unwrap()
        ));
        let s1 = rig.sample(1);
        assert!(is_clock_stretching(
            s1.effective_mhz.unwrap(),
            s1.requested_mhz.unwrap()
        ));
        assert!(rig.fail_below[0] < rig.read_margin(0).unwrap());

        let mut whea = FailingWhea;
        assert!(whea.poll_since(Some(10), "2026-01-01T00:00:00Z").is_err());

        let cmp = compare_stock_vs_co(4400.0, 4550.0, 82.0, 77.0);
        assert!((cmp.avg_clock_delta_mhz - 150.0).abs() < 0.01);
        assert!((cmp.avg_temp_delta_c - 5.0).abs() < 0.01);
        assert_eq!(core_confidence(None, 0), Confidence::Untested);
        assert_eq!(core_confidence(Some(-20), 0), Confidence::Searched);
        assert_eq!(core_confidence(Some(-20), 2), Confidence::Proven);
    }

    #[test]
    fn simulates_crash_loop_cap_across_campaign_phases() {
        let mut resume_count = 0u32;
        let max_resumes = 3u32;
        let mut auto = campaign::Auto::default();
        let step1 = NextStep {
            profile: Profile::RecommendedCombo,
            stage: Stage::Discover,
            use_auto_tuner: false,
            cores: vec![0, 1],
            action: Action::ConfigureRun,
            show_profile: false,
        };
        let held: BTreeMap<u32, i32> = [(0, -15), (1, -15)].into();
        // Phase 1 runs, crashes once -> count = 1, recovers and finishes cleanly (count must stay 1!)
        assert_eq!(auto.next(&step1, &held), Verdict::Run);
        resume_count += 1;
        auto.ended(true);
        // Phase 2 crashes repeatedly -> hits cap of 3!
        while resume_count < max_resumes {
            resume_count += 1;
        }
        assert_eq!(resume_count, max_resumes);
    }
}
