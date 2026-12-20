//! `pbo run` and crash-recovery helpers shared with `tune` and `resume`.

use pbo_core::campaign;
use pbo_core::interrupted;
use pbo_core::knowledge;
use pbo_core::tuner;
use pbo_os as os;

use crate::machine::Machine;
use crate::session::{Event, Outcome, Session};
use crate::store::{self, Store};

use super::{chosen_cores, open_for_run, parse, problem, start_session, write_path_ok, Options};

/// Tests the cores at the values they hold. Changes nothing on the processor.
pub fn run(args: &[String]) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    os::handle_ctrl_c();
    run_with(&o, None)
}

/// [`run`] for a caller that already has its options, with an optional channel the progress is sent to.
pub fn run_with(o: &Options, events: Option<std::sync::mpsc::Sender<Event>>) -> i32 {
    let machine = match open_for_run(&events) {
        Ok(m) => m,
        Err(c) => return c,
    };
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
    let isolate = o.isolate.unwrap_or(false);
    if isolate {
        if let Err(e) = write_path_ok(&machine) {
            problem(&events, &e);
            return 1;
        }
        if o.restore_point {
            crate::around::restore_point(&store, |line| session.say(line));
        }
    }
    let mut parking = crate::parking::Parking::new(&machine, session.baseline.clone(), isolate);

    session.say(&format!(
        "Testing cores {:?} at the values they hold, {} each, with {}. {}",
        cores,
        if o.seconds == 0 {
            "one run through the work list".to_string()
        } else {
            format!("{} s", o.seconds)
        },
        session.engine_kind().name(),
        if isolate {
            "The other cores are at 0 meanwhile and get their values back."
        } else {
            "Nothing is changed on the processor."
        }
    ));
    let mut failed = 0;
    let mut cancelled = false;
    let mut stopped = false;
    let mut policy = pbo_core::onerror::ErrorPolicy::new(o.on_error);
    let mut tested_one = false;
    for round in 1..=o.rounds.max(1) {
        if o.rounds > 1 {
            session.say(&format!("round {round} of {}", o.rounds));
        }
        let in_order = policy.remaining(&pbo_core::order::arrange(o.order, &cores, order_seed()));
        if o.order != pbo_core::order::CoreOrder::Sequential {
            session.say(&format!("order of the cores: {in_order:?}"));
        }
        for core in &in_order {
            // With pairs a core comes round many times in one round: one that has failed is not asked again.
            if policy.skips(*core) {
                continue;
            }
            if tested_one {
                rest_between(&mut session, o.pause);
            }
            tested_one = true;
            let core = *core;
            let held = if isolate {
                // The core itself may have been parked while another was tested.
                let parked = parking.only(core);
                if parked > 0 {
                    session.say(&format!(
                        "core {core}: aborting test because {parked} other core(s) could not be parked at 0"
                    ));
                    failed += 1;
                    policy.failed(core);
                    if policy.stop_requested() {
                        stopped = true;
                        break;
                    }
                    continue;
                }
                match parking.value(core) {
                    Some(own) => machine.set_margin(core, own),
                    None => machine.read_margin(core),
                }
            } else {
                machine.read_margin(core)
            };
            let held = match held {
                Ok(m) => m,
                Err(e) => {
                    session.say(&format!("core {core}: cannot read its value ({e})"));
                    failed += 1;
                    continue;
                }
            };
            session.held = parking.during(core, held);
            let mut outcome = session.test_core(core, held, o.seconds);
            if matches!(outcome, Outcome::Passed { .. })
                && !isolate
                && o.then.len() >= 4
                && !os::cancelled()
            {
                let logical = core * machine.threads_per_core;
                if let Err(why) = os::bench::idle_wake_check(
                    logical,
                    12,
                    std::time::Duration::from_millis(350),
                    os::cancelled,
                ) {
                    outcome = Outcome::Failed(format!("idle/wake-up check failed: {why}"));
                }
            }
            if !record(&mut session, core, held, &outcome) {
                failed += 1;
            }
            // Kept at once: a crash later in a long run must not take what was learned before it.
            session.save_knowledge();
            if matches!(outcome, Outcome::Failed(_) | Outcome::FailedByWhea(_)) {
                policy.failed(core);
                if o.notify {
                    os::sound(os::Sound::Error);
                }
                if policy.stop_requested() {
                    session.say("stopping at the first error, as asked");
                    stopped = true;
                    break;
                }
            }
            if outcome == Outcome::Cancelled {
                cancelled = true;
                break;
            }
        }
        if cancelled || stopped {
            break;
        }
    }
    // The values are back before the file that would say how to put them back is gone.
    drop(parking);
    session.store.clear_run_state();
    session.save_knowledge();
    if o.notify && !cancelled && !stopped {
        os::sound(os::Sound::Done);
    }
    let _ = session.log.important(if cancelled {
        "run ended: cancelled"
    } else if failed == 0 {
        "run ended: all cores passed"
    } else {
        "run ended: failures"
    });
    if failed == 0 {
        0
    } else {
        1
    }
}

/// Rest between two cores, so that the next one starts cool (`--pause N`). It ends at once when the run is cancelled.
pub(super) fn rest_between(session: &mut Session, seconds: u64) {
    if seconds == 0 {
        return;
    }
    session.say(&format!("resting {seconds} s before the next core"));
    for _ in 0..seconds {
        if os::cancelled() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Something different every time, for a shuffle of the cores.
pub(super) fn order_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

/// Says what happened to a core and puts it into the memory. Returns whether the core passed.
pub(super) fn record(session: &mut Session, core: usize, margin: i32, outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Passed { cycles } => {
            session.say(&format!(
                "core {core:2}: held at {margin} ({cycles} full sweeps)"
            ));
            knowledge::record_pass(&mut session.knowledge, core as u32, margin);
            true
        }
        Outcome::Failed(why) | Outcome::FailedByWhea(why) => {
            session.say(&format!("core {core:2}: FAILED at {margin}: {why}"));
            knowledge::record_failure(&mut session.knowledge, core as u32, margin);
            false
        }
        Outcome::Inconclusive(why) => {
            session.say(&format!(
                "core {core:2}: not tested at {margin}: {why}. Nothing is remembered about this value."
            ));
            false
        }
        Outcome::Cancelled => {
            session.say(&format!("core {core:2}: cancelled"));
            true
        }
    }
}

/// If the last run did not end: a crash when the computer started again since, a closed window otherwise. A crash is
/// written into the memory against the value that was running; a closed window is not (invariant I9). Gives back what each core was
/// holding for itself when the program was only closed, and nothing after a restart.
pub(super) fn report_interrupted(session: &mut Session, clear_state: bool) -> Option<Vec<i32>> {
    let state = session.store.read_run_state()?;
    let written = session.store.run_state_written();
    let started = store::now_unix() - (os::uptime_ms() / 1000) as i64;
    let in_order = || {
        let Some(ts) = written else {
            return false;
        };
        let since = pbo_core::whea::iso_from_epoch(ts);
        let unexpected = crate::eventlog::unexpected_shutdowns(&since);
        interrupted::shut_down_in_order(
            crate::eventlog::first_orderly_shutdown(&since).as_deref(),
            unexpected.first().map(|e| e.time.as_str()),
        )
    };
    match interrupted::system_restarted(written, started) {
        Some(true) if in_order() => {
            session.say(&format!(
                "The last run (started {}) did not end: Windows was shut down or restarted in the middle of it, and not by a crash. Nothing is held against core {}.",
                state.started_utc, state.core
            ));
        }
        Some(true) => {
            session.say(&format!(
                "The last run (started {}) did not end and the computer has restarted since, while core {} was tested at {}.",
                state.started_utc, state.core, state.margin
            ));
            // Windows writes the fatal checks of one crash together, one for each processor that reported: all of
            // them are said, with the core each names, and whether the core that was under test is among them.
            let crash = if let Some(ts) = written {
                let began = pbo_core::whea::iso_from_epoch(ts);
                let mut c = pbo_core::whea::crashes(&crate::eventlog::fatal(50), 120)
                    .pop()
                    .unwrap_or_default();
                // One from before this test has nothing to do with it.
                c.retain(|e| e.time > began);
                c
            } else {
                session.say("state.json timestamp could not be read; skipping WHEA correlation to avoid matching older events.");
                Vec::new()
            };
            let named: Vec<usize> = {
                let names = session.names();
                crash.iter().filter_map(|e| names.core_of(e)).collect()
            };
            let blamed = interrupted::blame_for_crash(
                state.core as usize,
                state.margin,
                &state.held,
                &named,
            );
            for (core, value) in &blamed {
                knowledge::record_failure(&mut session.knowledge, *core as u32, *value);
            }
            session.save_knowledge();
            if let Some(first) = crash.first() {
                crate::daily::dealt_with(session.store, &crash[crash.len() - 1].time);
                let names = session.names();
                let named: Vec<String> = crash.iter().map(|e| names.describe(e)).collect();
                let among = crash
                    .iter()
                    .any(|e| names.core_of(e) == Some(state.core as usize));
                let known = crash.iter().any(|e| names.core_of(e).is_some());
                session.say(&format!(
                    "Windows logged {} fatal machine check(s) at {}: {}.{}",
                    crash.len(),
                    first.time,
                    named.join(", "),
                    match (known, among) {
                        (_, true) => format!(" Core {} is among them.", state.core),
                        (true, false) => format!(" Core {} is not among them.", state.core),
                        (false, _) => String::new(),
                    }
                ));
            }
            for (core, value) in &blamed {
                session.say(&format!("core {core:2}: {value} is remembered as failed."));
            }
        }
        Some(false) => {
            session.say(&format!(
                "The last run (started {}) did not end, but the computer did not restart: the program was closed. Nothing is held against core {}.",
                state.started_utc, state.core
            ));
        }
        None => {}
    }
    if clear_state {
        session.store.clear_run_state();
    }
    if interrupted::system_restarted(written, started) != Some(false) {
        return None;
    }
    // What is still on a core from that run goes; a value that somebody has set since then stays.
    let now = session.machine.read_margins().unwrap_or_default();
    Some(interrupted::own_values(&now, &state.held, &state.baseline))
}

/// A new run starts after one that was only closed: what that one left on the cores is not what they are to hold.
pub(super) fn put_back(session: &mut Session, guardband: i32, own: &[i32]) {
    let now = session.machine.read_margins().unwrap_or_default();
    if now != own {
        session.say("The values of that run are still on the cores; each gets its own back first.");
        restore_proven(session, guardband, Some(own));
    }
    session.baseline = session.machine.read_margins().unwrap_or(now);
}

/// The headroom every core keeps on this processor: the search, the campaign, the estimate and the way back after a crash all
/// ask here.
pub(crate) fn headroom(machine: &Machine, guardband: i32) -> tuner::Headroom {
    let preferred = machine.preferred_cores();
    tuner::Headroom::new(guardband, preferred.into_iter().map(|c| c as u32))
}

/// After a run that was cut off: every core gets back what it is to hold before anything else happens. The core that crashed is
/// taken back above its failure, with headroom. `own` is what each core held for itself, when the program was only closed.
pub(super) fn restore_proven(session: &mut Session, guardband: i32, own: Option<&[i32]>) {
    let (_, shallowest) = session.machine.allowed_range();
    let chip_limit = session.machine.allowed_range().0;
    let headroom = headroom(session.machine, guardband);
    for core in 0..session.machine.cores {
        let guardband = headroom.of(core as u32);
        let target = campaign::value_to_put_back(
            session.knowledge.get(&(core as u32)),
            own.and_then(|o| o.get(core).copied()),
            own.is_none(),
            chip_limit,
            guardband,
        );
        if let Some(t) = target {
            let t = t.min(shallowest);
            match session.machine.set_margin(core, t) {
                Ok(held) if held == t => session.say(&format!("core {core:2}: put back to {t}")),
                Ok(held) => session.say(&format!("core {core:2}: asked for {t}, holds {held}")),
                Err(e) => session.say(&format!("core {core:2}: could not put back {t}: {e}")),
            }
        }
    }
}
