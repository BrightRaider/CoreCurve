//! `pbo run`, `pbo tune`, `pbo resume`: the commands that test cores.
//!
//! `run` writes nothing to the processor: it tests the cores at the values they hold. `tune` searches each core's
//! value and is the only command that moves values, always through [`Machine::set_margin`] and its read-back, and it
//! puts the values back if it is cancelled. `resume` is what runs at logon after a crash.

use pbo_os as os;

use crate::dailylog::{self, DailyLog};
use crate::machine::Machine;
use crate::session::{self, Event, Session};
use crate::store::Store;
use crate::stress::EngineKind;

mod ops;
mod options;
mod plan_cmd;
mod run;
mod tune;

pub(crate) use ops::in_protected_folder;
pub use ops::{apply, autostart, import, resume, save, set, show_knowledge, TASK_NAME};
pub(crate) use options::parse;
pub use options::Options;
pub use plan_cmd::{estimate_cmd, plan};
pub(crate) use run::headroom;
use run::{order_seed, put_back, record, report_interrupted, rest_between, restore_proven};
pub use run::{run, run_with};
use tune::write_path_ok;
pub use tune::{tune, tune_with};

/// Why something could not be done, for whoever asked: the console, and the window or the helper, which have none.
pub(super) fn problem(events: &Option<std::sync::mpsc::Sender<Event>>, text: &str) {
    eprintln!("{text}");
    if let Some(tx) = events {
        let _ = tx.send(Event::Line(text.to_string()));
    }
}

/// A run for someone who watches it through a channel (the window, the helper): a search or a test, and at the end
/// `Event::Finished`, whatever happens. A fault in the program itself ends the run and says so; without this the thread was
/// simply gone and the window showed a run that never ended.
pub fn work(o: &Options, tune: bool, tx: std::sync::mpsc::Sender<Event>) {
    let code = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if tune {
            tune_with(o, Some(tx.clone()))
        } else {
            run_with(o, Some(tx.clone()))
        }
    }))
    .unwrap_or_else(|_| {
        // Dropping what the run held has stopped the engine and put the value back.
        problem(
            &Some(tx.clone()),
            "The run ended because of a fault in the program. The test program was stopped and the value put back; please report this with `pbo report`.",
        );
        1
    });
    let _ = tx.send(Event::Finished(code));
}

/// Opens the processor, for a run that may be watched.
pub(super) fn open_for_run(
    events: &Option<std::sync::mpsc::Sender<Event>>,
) -> Result<Machine, i32> {
    Machine::open().map_err(|e| {
        problem(events, &e);
        1
    })
}

pub(crate) fn open_machine() -> Result<Machine, i32> {
    Machine::open().map_err(|e| {
        eprintln!("{e}");
        1
    })
}

pub(crate) fn chosen_cores(
    machine: &Machine,
    requested: &Option<Vec<usize>>,
) -> Result<Vec<usize>, String> {
    match requested {
        None => Ok((0..machine.cores).collect()),
        Some(list) => {
            if let Some(bad) = list.iter().find(|c| **c >= machine.cores) {
                Err(format!(
                    "core {bad} does not exist: this processor has {} cores (0 to {})",
                    machine.cores,
                    machine.cores - 1
                ))
            } else {
                Ok(list.clone())
            }
        }
    }
}

pub(super) fn start_session<'a>(
    machine: &'a Machine,
    store: &'a Store,
    o: &Options,
    events: Option<std::sync::mpsc::Sender<Event>>,
) -> Result<Session<'a>, String> {
    start_session_with(machine, store, o, events, true)
}

/// What is said when another CoreCurve is at work on the processor.
pub(crate) const ALREADY_TESTING: &str =
    "another CoreCurve is testing or changing values right now; wait for it, or stop it there";

/// A session; `needs_engine` false for what tests nothing (`pbo resume`): putting the proven values back after a crash must
/// not depend on a test program being where it was.
pub(super) fn start_session_with<'a>(
    machine: &'a Machine,
    store: &'a Store,
    o: &Options,
    events: Option<std::sync::mpsc::Sender<Event>>,
    needs_engine: bool,
) -> Result<Session<'a>, String> {
    // One at a time: a second run, in another window or from the logon task, would change the values under the first.
    let lock = os::RunLock::acquire().ok_or(ALREADY_TESTING)?;
    let mut setup = match session::default_setup(machine, o.engine) {
        Ok(s) => s,
        Err(_) if !needs_engine => session::no_engine_setup(),
        Err(e) => return Err(e),
    };
    if let Some(fft) = o.fft {
        setup.fft = fft;
    }
    setup.mode = o.prime_mode;
    setup.yc_set = o.yc_set;
    setup.yc_tests = o.yc_tests.clone();
    setup.yc_memory_mb = o.yc_memory_mb;
    let mut extra = Vec::new();
    for step in o.then.iter().filter(|_| needs_engine) {
        let kind = match step.engine {
            pbo_app::plan::Engine::Prime95 => EngineKind::Prime95,
            pbo_app::plan::Engine::YCruncher => EngineKind::YCruncher,
        };
        let mut leg = session::default_setup(machine, kind)?;
        leg.mode = step.mode;
        leg.fft = step.fft;
        leg.yc_set = o.yc_set;
        leg.yc_tests = o.yc_tests.clone();
        leg.yc_memory_mb = o.yc_memory_mb;
        if step.light {
            leg.exe = crate::stress::find_ycruncher_light(&leg.exe);
        }
        leg.transient = step.game.then_some(pbo_core::transient::Transient::Game);
        extra.push(leg);
    }
    let run_id = dailylog::new_run_id();
    let bios = os::bios_version().unwrap_or_default();
    let set_aside = store.set_aside_if_changed(&bios, &machine.brand);
    let margins = machine.read_margins().unwrap_or_default();
    let header = Session::header(machine, &bios, &margins);
    let log = DailyLog::open(
        store.logs_dir(),
        &run_id,
        dailylog::DEFAULT_BOUNDARY_HOUR,
        &header,
    )
    .map_err(|e| format!("log: {e}"))?;
    println!("Log: {}", log.path.display());
    let mut s = Session::new(machine, store, log, setup, run_id, o.smt);
    s.lock = Some(lock);
    s.extra_legs = extra;
    s.transient = o.transient;
    s.bios = bios;
    s.events = events;
    if let Some((old, new)) = set_aside {
        s.say(&format!(
            "The BIOS or the processor changed since the values were learned ({old}, now {new}): what was learned is set aside (kept in runs\\core_knowledge.bios-*.json) and the cores are measured again."
        ));
    }
    Ok(s)
}
