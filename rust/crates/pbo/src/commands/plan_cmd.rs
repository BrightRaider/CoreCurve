//! `pbo plan` and `pbo estimate`.

use std::collections::BTreeMap;

use pbo_core::campaign;
use pbo_core::tuner;
use pbo_os as os;

use crate::store::Store;

use super::{chosen_cores, headroom, open_machine, parse, run_with, tune_with, Options};

fn read_plan(path: &str) -> Result<pbo_app::plan::Plan, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    pbo_app::plan::Plan::from_toml(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{path}: {e}"))
}

/// `pbo plan new FILE | show FILE | command FILE | run FILE`: the plan as a file.
pub fn plan(args: &[String]) -> i32 {
    let usage = || {
        eprintln!("usage: pbo plan new FILE      write the recommended plan to a file to edit");
        eprintln!("       pbo plan show FILE     read a plan file and say what it means");
        eprintln!("       pbo plan command FILE  the command line that does the same");
        eprintln!("       pbo plan run FILE      do what the plan says (a search if it has one)");
        2
    };
    let (Some(sub), Some(path)) = (args.first(), args.get(1)) else {
        return usage();
    };
    match sub.as_str() {
        "new" => {
            if std::path::Path::new(path).exists() {
                eprintln!("{path} exists; it is not overwritten.");
                return 1;
            }
            match std::fs::write(path, pbo_app::plan::Plan::recommended().to_toml()) {
                Ok(()) => {
                    println!("Wrote {path}");
                    0
                }
                Err(e) => {
                    eprintln!("{path}: {e}");
                    1
                }
            }
        }
        "show" | "command" | "run" => {
            let plan = match read_plan(path) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            };
            match sub.as_str() {
                "show" => {
                    for (k, v) in plan.to_pairs() {
                        println!("{k:10} {v}");
                    }
                    println!(
                        "{} part(s) differ from the recommendation",
                        plan.adjusted_parts()
                    );
                    0
                }
                "command" => {
                    println!("{}", plan.command_line());
                    0
                }
                _ => {
                    os::handle_ctrl_c();
                    let o = Options::from_plan(&plan);
                    if plan.search == pbo_app::plan::Search::Off {
                        run_with(&o, None)
                    } else {
                        tune_with(&o, None)
                    }
                }
            }
        }
        _ => usage(),
    }
}

/// `pbo estimate`: how long the campaign still has to run from what this machine holds now, phase by phase. The
/// numbers are calculated from what each core holds and what it may reach, never guessed in prose.
pub fn estimate_cmd(args: &[String]) -> i32 {
    // `--intensity fast|normal|thorough` is the window's own choice; the rest is the usual options.
    let mut intensity = pbo_core::auto::RECOMMENDED_INTENSITY;
    let mut rest: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--intensity" {
            match it
                .next()
                .and_then(|v| pbo_core::auto::Intensity::from_id(v))
            {
                Some(i) => intensity = i,
                None => {
                    eprintln!("--intensity takes express, fast, normal or thorough");
                    return 2;
                }
            }
        } else {
            rest.push(a.clone());
        }
    }
    let o = match parse(&rest) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let machine = match open_machine() {
        Ok(m) => m,
        Err(c) => return c,
    };
    let store = Store::beside_program();
    let (knowledge, _) = store.load_knowledge();
    let held_now = machine.read_margins().unwrap_or_default();
    let held: BTreeMap<u32, i32> = held_now
        .iter()
        .enumerate()
        .map(|(c, v)| (c as u32, *v))
        .collect();
    let chip_limit = pbo_core::depth::effective(machine.family.start_depth, None, &held_now, None);
    let cores: Vec<u32> = match chosen_cores(&machine, &o.cores) {
        Ok(c) => c.into_iter().map(|c| c as u32).collect(),
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    // From the phase the campaign is on, the one the window's Auto would start: what is already proven is not counted.
    let headroom = headroom(&machine, o.guardband);
    // The steps the window starts from, unless the command line named its own.
    let mode = if rest.iter().any(|a| a == "--fine" || a == "--step") {
        o.mode
    } else {
        intensity.preselected_mode()
    };
    let next = campaign::recommend(
        &cores,
        &held,
        &knowledge,
        chip_limit,
        true,
        true,
        &headroom,
        tuner::step_size(mode),
    );
    let e = pbo_core::auto::estimate_with(
        intensity,
        mode,
        &cores,
        &held,
        &knowledge,
        chip_limit,
        &headroom,
        next.stage.phase_number().max(1),
        o.start
            .map(|n| -(n as i32))
            .unwrap_or_else(|| pbo_core::families::suggested_start(&machine.family, machine.x3d)),
    );
    for (phase, minutes) in &e.per_phase {
        println!(
            "phase {phase}: {}  ({})",
            pbo_core::duration::hours((minutes * 60.0) as i64),
            pbo_core::campaign::profile_name_for_phase(*phase)
        );
    }
    println!(
        "total:   {}  at most, for {} core(s), {}",
        pbo_core::duration::hours((e.total_minutes * 60.0) as i64),
        cores.len(),
        intensity.id()
    );
    0
}
