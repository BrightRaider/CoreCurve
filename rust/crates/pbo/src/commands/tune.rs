//! `pbo tune`: searches each core's Curve Optimizer limit with read-back verification and rollback guards.

use std::collections::BTreeMap;

use pbo_core::knowledge;
use pbo_core::search::{self, Rig, TestResult};
use pbo_core::tuner;
use pbo_os as os;

use crate::machine::Machine;
use crate::session::{Event, Outcome, Session};
use crate::store::Store;

use super::{
    chosen_cores, headroom, open_for_run, order_seed, parse, problem, put_back, record,
    report_interrupted, rest_between, start_session, Options,
};

/// Before anything is written on a processor family nobody has checked, the write path proves itself: each core's own
/// value is written back and read.
pub(super) fn write_path_ok(machine: &Machine) -> Result<(), String> {
    if !pbo_core::families::needs_selftest(&machine.family) {
        return Ok(());
    }
    println!(
        "{} has not been checked on hardware; testing the write path first (it changes nothing)...",
        machine.family.name
    );
    for core in 0..machine.cores {
        match machine.selftest(core) {
            Ok((a, b)) if a == b => {}
            Ok((a, b)) => return Err(format!("core {core}: wrote {a}, read back {b}: the write path does not work on this processor")),
            Err(e) => return Err(e),
        }
    }
    println!("The write path works.");
    Ok(())
}

/// Puts a core's value back unless the tuning of that core finished.
struct Safe<'m> {
    machine: &'m Machine,
    core: usize,
    value: i32,
    armed: bool,
}

impl Drop for Safe<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.machine.set_margin(self.core, self.value);
        }
    }
}

/// The search's view of the real world: the processor, the engine and the memory.
struct TuneRig<'s, 'a> {
    session: &'s mut Session<'a>,
    machine: &'a Machine,
    parking: &'s crate::parking::Parking<'a>,
    seconds: u64,
    /// What the last test said, for `record`.
    last: Option<Outcome>,
}

impl Rig for TuneRig<'_, '_> {
    fn set(&mut self, core: usize, margin: i32) -> Result<i32, String> {
        self.machine.set_margin(core, margin)
    }

    fn test(&mut self, core: usize, margin: i32) -> TestResult {
        self.session.held = self.parking.during(core, margin);
        let outcome = self.session.test_core(core, margin, self.seconds);
        let result = match &outcome {
            Outcome::Passed { .. } => TestResult::Pass,
            Outcome::Failed(_) | Outcome::FailedByWhea(_) => TestResult::Fail,
            Outcome::Inconclusive(_) => TestResult::Inconclusive,
            Outcome::Cancelled => TestResult::Cancelled,
        };
        self.last = Some(outcome);
        result
    }

    fn record(&mut self, core: usize, margin: i32, _result: TestResult) {
        if let Some(outcome) = self.last.take() {
            record(self.session, core, margin, &outcome);
        }
        self.session.save_knowledge();
    }

    fn refused(&mut self, core: usize, margin: i32) {
        knowledge::record_failure(&mut self.session.knowledge, core as u32, margin);
        self.session.save_knowledge();
    }

    fn knowledge(&self, core: usize) -> pbo_core::knowledge::CoreKnowledge {
        self.session
            .knowledge
            .get(&(core as u32))
            .copied()
            .unwrap_or_default()
    }

    fn say(&mut self, text: &str) {
        self.session.say(text);
    }

    fn cancelled(&self) -> bool {
        os::cancelled()
    }
}

pub fn tune(args: &[String]) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    os::handle_ctrl_c();
    tune_with(&o, None)
}

pub fn tune_with(o: &Options, events: Option<std::sync::mpsc::Sender<Event>>) -> i32 {
    let machine = match open_for_run(&events) {
        Ok(m) => m,
        Err(c) => return c,
    };
    if !machine.family.curve_optimizer {
        problem(
            &events,
            &format!(
                "{} has no Curve Optimizer: there is nothing to tune.",
                machine.family.name
            ),
        );
        return 1;
    }
    if let Err(e) = write_path_ok(&machine) {
        problem(&events, &e);
        return 1;
    }
    let store = Store::beside_program();
    let cores = match chosen_cores(&machine, &o.cores) {
        Ok(c) => c,
        Err(e) => {
            problem(&events, &e);
            return 2;
        }
    };
    let mut session = match start_session(&machine, &store, o, events.clone()) {
        Ok(s) => s,
        Err(e) => {
            problem(&events, &e);
            return 1;
        }
    };
    let own = report_interrupted(&mut session, true);
    if let Some(own) = &own {
        put_back(&mut session, o.guardband, own);
    }

    if o.restore_point {
        crate::around::restore_point(&store, |line| session.say(line));
    }

    let (deepest, shallowest) = machine.allowed_range();
    let model_limit = machine.family.start_depth;
    let held_now = machine.read_margins().unwrap_or_default();
    let isolate = o.isolate.unwrap_or(true);
    let mut parking = crate::parking::Parking::new(&machine, held_now.clone(), isolate);
    if isolate {
        session.say("While a core is searched the others are at 0, so that an error can only be its own; they get their values back.");
    }
    let preferred = machine.preferred_cores();
    let headroom = headroom(&machine, o.guardband);
    if !preferred.is_empty() {
        let list: Vec<String> = preferred.iter().map(|c| c.to_string()).collect();
        session.say(&format!(
            "Preferred cores per CPPC: {} (they keep {} extra step(s) of headroom).",
            list.join(", "),
            tuner::PREFERRED_CORE_EXTRA_GUARDBAND
        ));
    }
    session.say(&format!(
        "Tuning cores {:?}: {} s per test, steps of {}, headroom {} step(s), range {deepest} to {shallowest}.",
        cores,
        o.seconds,
        tuner::step_size(o.mode),
        o.guardband
    ));

    let mut failed = 0;
    let mut results: BTreeMap<usize, i32> = BTreeMap::new();
    let mut benchmarks: BTreeMap<usize, pbo_core::stretch::BenchRecord> = BTreeMap::new();
    let mut tested_one = false;
    let mut cores = pbo_core::order::arrange(o.order, &cores, order_seed());
    // A search visits a core once: pairs hand the load around, and searching a core again finds what is known.
    let mut seen = std::collections::BTreeSet::new();
    cores.retain(|c| seen.insert(*c));
    if o.order != pbo_core::order::CoreOrder::Sequential {
        session.say(&format!("order of the cores: {cores:?}"));
    }
    for core in cores {
        if tested_one {
            rest_between(&mut session, o.pause);
        }
        tested_one = true;
        let own = parking
            .value(core)
            .unwrap_or_else(|| machine.read_margin(core).unwrap_or(0));
        let logical = core * machine.threads_per_core;
        let baseline_ops = if !os::cancelled() {
            os::bench::measure_core_ops(logical, std::time::Duration::from_millis(120))
        } else {
            None
        };
        let parked = parking.only(core);
        if parked > 0 {
            session.say(&format!(
                "core {core:2}: aborting search because {parked} other core(s) could not be parked at 0"
            ));
            failed += 1;
            continue;
        }
        let proven = session
            .knowledge
            .get(&(core as u32))
            .copied()
            .unwrap_or_default();
        let gb = headroom.of(core as u32);
        let mut safe = Safe {
            machine: &machine,
            core,
            value: proven
                .best_passed
                .map_or(held_now.get(core).copied().unwrap_or(0), |p| {
                    tuner::apply_guardband(p, gb)
                }),
            armed: true,
        };
        let params = search::Params {
            model_limit,
            held_before: held_now.clone(),
            deepest,
            shallowest,
            mode: o.mode,
            guardband: gb,
            suggested_start: o.start.map(|n| -(n as i32)).unwrap_or_else(|| {
                pbo_core::families::suggested_start(&machine.family, machine.x3d)
            }),
            held_now: own,
        };
        let found = {
            let mut rig = TuneRig {
                session: &mut session,
                machine: &machine,
                parking: &parking,
                seconds: o.seconds,
                last: None,
            };
            search::search_core(&mut rig, core, &params)
        };
        let locked_at = match found {
            search::Search::Locked(v) => Some(v),
            search::Search::Unfinished(_) => None,
        };

        match locked_at {
            Some(value) => match machine.set_margin(core, value) {
                Ok(held) if held == value => {
                    if let Err(why) = os::bench::idle_wake_check(
                        logical,
                        12,
                        std::time::Duration::from_millis(350),
                        os::cancelled,
                    ) {
                        session.say(&format!(
                            "core {core:2}: FAILED idle/wake-up check at {value}: {why}"
                        ));
                        knowledge::record_failure(&mut session.knowledge, core as u32, value);
                        failed += 1;
                    } else {
                        session.say(&format!("core {core:2}: locked at {value}"));
                        if let (Some(base_ops), false) = (baseline_ops, os::cancelled()) {
                            if let Some(tuned_ops) = os::bench::measure_core_ops(
                                logical,
                                std::time::Duration::from_millis(120),
                            ) {
                                let verdict = pbo_core::stretch::evaluate(
                                    base_ops,
                                    tuned_ops,
                                    pbo_core::stretch::DEFAULT_DROP_THRESHOLD_PCT,
                                );
                                let delta = pbo_core::stretch::delta_pct(base_ops, tuned_ops)
                                    .unwrap_or(0.0);
                                let line =
                                    pbo_core::stretch::line(core, base_ops, tuned_ops, verdict);
                                session.say(&line);
                                if let pbo_core::stretch::Verdict::Stretching { drop_pct } = verdict
                                {
                                    session.say(&format!(
                                        "warning: core {core} shows {drop_pct:.1} % lower deterministic throughput at {value}; consider raising this core by 2-3 counts"
                                    ));
                                }
                                benchmarks.insert(
                                    core,
                                    pbo_core::stretch::BenchRecord {
                                        baseline_ops: base_ops,
                                        tuned_ops,
                                        delta_pct: delta,
                                        stretching: matches!(
                                            verdict,
                                            pbo_core::stretch::Verdict::Stretching { .. }
                                        ),
                                    },
                                );
                            }
                        }
                        results.insert(core, value);
                        parking.settle(core, value);
                        if let Some(own) = session.baseline.get_mut(core) {
                            *own = value;
                        }
                        safe.armed = false;
                    }
                }
                Ok(held) => {
                    session.say(&format!(
                        "core {core:2}: wanted {value} but the processor holds {held}"
                    ));
                    failed += 1;
                }
                Err(e) => {
                    session.say(&format!("core {core:2}: could not set {value}: {e}"));
                    failed += 1;
                }
            },
            None => {
                failed += 1;
                session.say(&format!(
                    "core {core:2}: not finished; put back to {}",
                    safe.value
                ));
                if os::cancelled() {
                    parking.settle(core, safe.value);
                    drop(safe);
                    break;
                }
            }
        }
        if safe.armed {
            parking.settle(core, safe.value);
        }
    }
    drop(parking);
    session.store.clear_run_state();
    session.save_knowledge();
    let list: Vec<String> = results.iter().map(|(c, v)| format!("{c}:{v}")).collect();
    session.say(&format!(
        "Result: {}",
        if list.is_empty() {
            "nothing locked".into()
        } else {
            list.join(" ")
        }
    ));
    if let Some(summary) = pbo_core::stretch::summarize(&benchmarks) {
        session.say(&format!(
            "Summary throughput vs start: {:+.1} % avg across {} core(s){}",
            summary.avg_delta_pct,
            summary.cores_measured,
            if summary.stretching_cores.is_empty() {
                String::new()
            } else {
                let s: Vec<String> = summary
                    .stretching_cores
                    .iter()
                    .map(usize::to_string)
                    .collect();
                format!(" (stretching flagged on core(s) {})", s.join(", "))
            }
        ));
    }
    let _ = session.log.important("tune ended");
    if o.notify && !os::cancelled() {
        os::sound(os::Sound::Done);
    }
    if failed == 0 {
        0
    } else {
        1
    }
}
