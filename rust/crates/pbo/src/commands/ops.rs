//! `pbo resume`, `pbo knowledge`, `pbo set`, `pbo apply`, `pbo autostart`, `pbo save`, and `pbo import`.

use pbo_core::knowledge::{self, Knowledge};
use pbo_os as os;

use crate::store::{self, Store};

use super::{
    open_machine, parse, report_interrupted, restore_proven, start_session_with, write_path_ok,
    ALREADY_TESTING,
};

/// What runs at logon: after a crash, every core is put back to what it was proven to hold, and the person is told
/// what happened. It does not start a test by itself; that is a decision the person makes.
pub fn resume(args: &[String]) -> i32 {
    // A continuation that is counting down is stopped with a file; nothing else is done.
    if args.iter().any(|a| a == "--cancel") {
        return crate::autorun::cancel_continuation();
    }
    let o = match parse(args) {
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
    if o.continue_auto {
        // At logon this is a console nobody opened: it goes at once, and the window the person sees is PboStudio.
        pbo_os::hide_own_console();
    }
    let store = Store::beside_program();
    let mut session = match start_session_with(&machine, &store, &o, None, false) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let had_state = session.store.read_run_state().is_some();
    let own = report_interrupted(&mut session, false);
    if let Err(e) = write_path_ok(&machine) {
        session.say(&format!("not restoring values: {e}"));
        return 1;
    }
    let known = knowledge::cores_with_known_bad(&session.knowledge);
    session.say(&format!(
        "{known} core(s) have a value on record that failed."
    ));
    if had_state {
        // A run was cut off: what it left is not to be trusted, the proven values are.
        restore_proven(&mut session, o.guardband, own.as_deref());
        session.store.clear_run_state();
        if o.continue_auto {
            // The proven values are back; Auto carries on by itself after a countdown that can be cancelled.
            drop(session);
            drop(machine);
            crate::autorun::continue_after_crash(o.wait);
        }
        0
    } else if session.store.load_saved_profile().is_some() {
        drop(session);
        drop(machine);
        apply()
    } else {
        0
    }
}

/// `pbo knowledge`: what the program remembers about each core.
pub fn show_knowledge() -> i32 {
    let store = Store::beside_program();
    let (k, bios) = store.load_knowledge();
    if k.is_empty() {
        println!("Nothing is remembered yet.");
        return 0;
    }
    println!(
        "BIOS version it was gathered under: {}",
        if bios.is_empty() {
            "not recorded"
        } else {
            &bios
        }
    );
    print_knowledge(&k);
    0
}

fn print_knowledge(k: &Knowledge) {
    for (core, v) in k {
        println!(
            "core {core:2}: best that held {:>4}   worst that failed {:>4}",
            v.best_passed.map_or("-".into(), |n| n.to_string()),
            v.worst_failed.map_or("-".into(), |n| n.to_string()),
        );
    }
}

/// `pbo set CORE VALUE`: one value, through the checked write path, and what the processor holds afterwards.
pub fn set(args: &[String]) -> i32 {
    let (Some(core), Some(value)) = (
        args.first().and_then(|a| a.parse::<usize>().ok()),
        args.get(1).and_then(|a| a.parse::<i32>().ok()),
    ) else {
        eprintln!("usage: pbo set CORE VALUE   (for example: pbo set 4 -28)");
        return 2;
    };
    let Some(_lock) = os::RunLock::acquire() else {
        eprintln!("{ALREADY_TESTING}");
        return 1;
    };
    let machine = match open_machine() {
        Ok(m) => m,
        Err(c) => return c,
    };
    if core >= machine.cores {
        eprintln!(
            "core {core} does not exist: this processor has {} cores",
            machine.cores
        );
        return 2;
    }
    if let Err(e) = write_path_ok(&machine) {
        eprintln!("{e}");
        return 1;
    }
    match machine.set_margin(core, value) {
        Ok(held) if held == value => {
            println!("core {core}: now {held}");
            0
        }
        Ok(held) => {
            println!("core {core}: asked for {value}, the processor keeps {held}");
            1
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `pbo apply`: writes the saved profile (`runs/co_saved.json`) to the processor, core by core with read-back. This
/// is what runs at logon when a profile is to be applied; it refuses a profile saved for another processor.
pub fn apply() -> i32 {
    let store = Store::beside_program();
    let Some((cpu, margins)) = store.load_saved_profile() else {
        eprintln!("There is no saved profile (runs/co_saved.json).");
        return 1;
    };
    let Some(_lock) = os::RunLock::acquire() else {
        eprintln!("{ALREADY_TESTING}");
        return 1;
    };
    let machine = match open_machine() {
        Ok(m) => m,
        Err(c) => return c,
    };
    // What is safe to write is decided by the same check the vectors pin: another processor gets nothing, a core that
    // does not exist or a value out of range is left out with its reason.
    let (deepest, shallowest) = machine.allowed_range();
    let checked = pbo_core::profile::check(
        &cpu,
        &margins,
        &machine.brand,
        machine.cores as i32,
        deepest,
        shallowest,
    );
    for problem in &checked.problems {
        eprintln!("{problem}");
    }
    if checked.wrong_processor {
        eprintln!("Not applied.");
        return 1;
    }
    if checked.margins.is_empty() {
        eprintln!("Nothing in the saved profile can be written here.");
        return 1;
    }
    if let Err(e) = write_path_ok(&machine) {
        eprintln!("{e}");
        return 1;
    }
    let mut bad = checked.problems.len();
    for (core, value) in &checked.margins {
        let core = *core as usize;
        match machine.set_margin(core, *value) {
            Ok(held) if held == *value => println!("core {core:2}: {held}"),
            Ok(held) => {
                bad += 1;
                println!("core {core:2}: asked for {value}, the processor keeps {held}");
            }
            Err(e) => {
                bad += 1;
                println!("core {core:2}: {e}");
            }
        }
    }
    // A crash later on is judged by what the cores held then.
    crate::daily::keep_values(&store, &machine.read_margins().unwrap_or_default());
    if bad == 0 {
        0
    } else {
        1
    }
}

pub const TASK_NAME: &str = "CoreCurveResume";

/// The task scheduler, by its full path in the system folder and with a limit on the wait.
fn schtasks(args: &[&str]) -> Option<os::system::Output> {
    os::system::run("schtasks.exe", args, std::time::Duration::from_secs(30))
}

/// Whether a program without rights could not replace the file `exe`: it lies in one of the folders Windows keeps for
/// administrators. Anywhere else (the desktop, the downloads, a folder of one's own) it usually could.
fn is_protected(exe: &std::path::Path, folders: &[std::path::PathBuf]) -> bool {
    let lower = |p: &std::path::Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
    let exe = lower(exe);
    folders.iter().any(|f| {
        let folder = format!("{}\\", lower(f).trim_end_matches("\\"));
        folder.len() > 1 && exe.starts_with(&folder)
    })
}

pub(crate) fn in_protected_folder() -> bool {
    let folders: Vec<std::path::PathBuf> = [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "SystemRoot",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(Into::into)
    .collect();
    std::env::current_exe().is_ok_and(|exe| is_protected(&exe, &folders))
}

/// `pbo autostart on|off|status`: the task that runs `pbo resume` at logon, with the rights the processor registers
/// need. It runs at logon and never at system start, which would be a surprise (ux.md, question 6).
pub fn autostart(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("status") | None => {
            let exists = schtasks(&["/Query", "/TN", TASK_NAME]).is_some_and(|o| o.success);
            println!(
                "{}",
                if exists {
                    "The logon task is installed."
                } else {
                    "The logon task is not installed."
                }
            );
            0
        }
        Some("on") => {
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let continues = args.get(1).is_some_and(|a| a == "--continue");
            let run = if continues {
                format!("\"{exe}\" resume --continue")
            } else {
                format!("\"{exe}\" resume")
            };
            let out = schtasks(&[
                "/Create", "/TN", TASK_NAME, "/TR", &run, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F",
            ]);
            match out {
                Some(o) if o.success => {
                    println!("Installed: at logon the program puts the proven values back after a crash, and otherwise applies the saved profile.");
                    println!("The task \"{TASK_NAME}\" starts this file with full rights: {exe}");
                    if !in_protected_folder() {
                        println!(
                            r"Warning: programs without administrator rights may be able to replace that file, and would get those rights at the next logon. A folder under C:\Program Files prevents that."
                        );
                    }
                    if continues {
                        println!("After a crash it also carries Auto on by itself: the window opens and counts a minute down, in which it can be stopped (or with `pbo resume --cancel`), at most {} times in a row.", crate::autorun::MAX_RESUMES_IN_A_ROW);
                    }
                    0
                }
                _ => {
                    eprintln!("The task could not be created. Run the program as administrator.");
                    1
                }
            }
        }
        Some("off") => match schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]) {
            Some(o) if o.success => {
                println!("Removed.");
                0
            }
            _ => {
                eprintln!("The task could not be removed (it may not exist, or the program is not elevated).");
                1
            }
        },
        Some(other) => {
            eprintln!("usage: pbo autostart on|off|status (not '{other}')");
            2
        }
    }
}

/// `pbo save`: keeps the values the cores hold now as the profile `pbo resume` applies at logon.
pub fn save() -> i32 {
    let machine = match open_machine() {
        Ok(m) => m,
        Err(c) => return c,
    };
    let margins = match machine.read_margins() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let t = os::local_time();
    let at = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    );
    match Store::beside_program().save_profile(&machine.brand, &margins, &at) {
        Ok(()) => {
            let list: Vec<String> = margins.iter().map(|m| m.to_string()).collect();
            println!("Saved: {}", list.join(" "));
            0
        }
        Err(e) => {
            eprintln!("could not save: {e}");
            1
        }
    }
}

/// `pbo import [FOLDER]`: takes over what a 1.x install has kept (memory, saved profile, settings, logs) without
/// overwriting anything. With no folder it looks in the program's own folder and its parent.
pub fn import(args: &[String]) -> i32 {
    let store = Store::beside_program();
    let candidates: Vec<std::path::PathBuf> = match args.first() {
        Some(p) => vec![std::path::PathBuf::from(p)],
        None => {
            let here = store::program_dir();
            vec![
                here.clone(),
                here.parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or(here),
            ]
        }
    };
    let mut any = false;
    for from in candidates {
        match store.import_from(&from) {
            Ok(done) if !done.is_empty() => {
                any = true;
                println!("From {}:", from.display());
                for d in done {
                    match d {
                        store::Imported::Copied(n) => println!("  taken over: {n}"),
                        store::Imported::Kept(n) => println!("  kept as it is here: {n}"),
                    }
                }
            }
            Ok(_) => {}
            Err(e) => eprintln!("{}: {e}", from.display()),
        }
    }
    if !any {
        println!(
            r"Nothing to take over was found. Give the folder of the 1.x program: pbo import C:\path\to\PboStudio"
        );
    }
    0
}

#[cfg(test)]
mod folder_tests {
    use super::is_protected;
    use std::path::{Path, PathBuf};

    #[test]
    fn only_the_folders_of_windows_keep_a_file_from_being_replaced() {
        let folders = [
            PathBuf::from(r"C:\Program Files"),
            PathBuf::from(r"C:\Windows\"),
        ];
        let check = |exe: &str| is_protected(Path::new(exe), &folders);
        assert!(check(r"c:\program files\PboStudio\pbo.exe"));
        assert!(check(r"C:\Windows\pbo.exe"));
        assert!(!check(r"C:\Users\me\Desktop\pbo.exe"));
        // A folder that only begins with the same letters is another folder.
        assert!(!check(r"C:\Program Files Mine\pbo.exe"));
    }
}
