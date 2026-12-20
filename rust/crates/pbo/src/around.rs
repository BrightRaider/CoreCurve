//! What happens around a whole Auto: the restore point before it, which loads the next proof takes, and at its end the result that
//! is kept, the values for the logon, the message to a phone and switching the computer off (ADR-0018). The window and `pbo auto`
//! both come here.

use std::time::Duration;

use pbo_os::{system, RestorePoint};
use serde_json::{json, Value};

use crate::store::{self, Store};

/// Windows makes one restore point a day and ignores the wish for another.
const RESTORE_POINT_EVERY: i64 = 24 * 3600;
/// How long the person has to call the switching off back.
pub const SHUTDOWN_SECONDS: u32 = 120;

// ── Before ────────────────────────────────────────────────────────────

/// Makes a restore point of Windows, unless there was one in the last day or the person does not want any: a core that fails can
/// spoil whatever is being written at that moment, and then this is the difference between starting again and installing Windows
/// again. It takes up to a few minutes and never keeps a run from starting.
pub fn restore_point(store: &Store, mut say: impl FnMut(&str)) {
    if store.load_window().restore_point == Some(false) {
        return;
    }
    let mark = store.root.join("restore_point.txt");
    let last: i64 = std::fs::read_to_string(&mark)
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    if store::now_unix() - last < RESTORE_POINT_EVERY {
        return;
    }
    say("Making a restore point of Windows first; this can take a few minutes.");
    let made = pbo_os::restore_point("CoreCurve", Duration::from_secs(240));
    // Asked once a day, also when it did not work: Auto has several steps, and each of them comes past here.
    let _ = store::atomic_write(&mark, store::now_unix().to_string().as_bytes());
    say(&match made {
        RestorePoint::Made => "The restore point was made.".to_string(),
        RestorePoint::Off => "No restore point: system protection is off in Windows (\"Create a restore point\" in the start menu turns it on). Going on without one.".to_string(),
        RestorePoint::Failed(code) => {
            format!("No restore point could be made (Windows error {code}). Going on without one.")
        }
    });
}

/// Which round of loads the next proof takes: another one every time, across restarts, so that in the end all of them were seen.
pub fn next_proof_round(store: &Store) -> u32 {
    let file = store.root.join("proof_round.txt");
    let round: u32 = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    let _ = store::atomic_write(&file, round.wrapping_add(1).to_string().as_bytes());
    round
}

// ── After ─────────────────────────────────────────────────────────────

/// How an Auto ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Result {
    pub cpu: String,
    pub values: Vec<i32>,
    /// The cores the proof was about, in order: Auto can be given some of them, and says nothing about the others.
    pub cores: Vec<usize>,
    /// The rounds of the proof those cores passed with these values; 0 when they are not proven.
    pub rounds: u32,
    /// Local time, for people.
    pub at: String,
}

pub fn now_text() -> String {
    let t = pbo_os::local_time();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}

/// Keeps the result: the live values are gone after a restart, and this is how they are found again.
pub fn keep(store: &Store, r: &Result) {
    let r = &with_earlier(read(store), r);
    let doc = json!({
        "CpuName": r.cpu,
        "Values": r.values,
        "Cores": r.cores,
        "ProofRounds": r.rounds,
        "At": r.at,
    });
    let text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    let _ = store::atomic_write(&store.root.join("auto_result.json"), text.as_bytes());
}

/// A result together with what an earlier one had proven: a core that was not part of this Auto and still holds the value it was
/// proven with stays proven.
fn with_earlier(earlier: Option<Result>, r: &Result) -> Result {
    let mut r = r.clone();
    let Some(e) = earlier.filter(|e| e.cpu == r.cpu && e.rounds > 0 && r.rounds > 0) else {
        return r;
    };
    let still: Vec<usize> = e
        .cores
        .iter()
        .copied()
        .filter(|c| !r.cores.contains(c))
        .filter(|c| r.values.get(*c).is_some() && r.values.get(*c) == e.values.get(*c))
        .collect();
    if !still.is_empty() {
        r.rounds = r.rounds.min(e.rounds);
        r.cores.extend(still);
        r.cores.sort_unstable();
    }
    r
}

/// The last proven result, if it was of this processor and fits it.
pub fn kept(store: &Store, cpu: &str, cores: usize, deepest: i32) -> Option<Result> {
    let r = read(store)?;
    let fits = r.cpu.trim().eq_ignore_ascii_case(cpu.trim())
        && r.values.len() == cores
        && r.values.iter().all(|v| (deepest..=0).contains(v));
    (fits && r.rounds > 0).then_some(r)
}

fn read(store: &Store) -> Option<Result> {
    let text = std::fs::read_to_string(store.root.join("auto_result.json")).ok()?;
    let doc: Value = serde_json::from_str(&text).ok()?;
    let values: Vec<i32> = doc["Values"]
        .as_array()?
        .iter()
        .filter_map(|v| v.as_i64().map(|v| v as i32))
        .collect();
    let cores = match doc["Cores"].as_array() {
        Some(list) => list
            .iter()
            .filter_map(|c| c.as_u64().map(|c| c as usize))
            .collect(),
        None => (0..values.len()).collect(),
    };
    Some(Result {
        cpu: doc["CpuName"].as_str()?.to_string(),
        values,
        cores,
        rounds: doc["ProofRounds"].as_u64()? as u32,
        at: doc["At"].as_str()?.to_string(),
    })
}

/// Sends a message to a web address of the person's own (a Discord webhook, or anything that takes the same), in the background.
/// Only https, only when there is an address. A program that is about to end waits for what this gives back.
pub fn message(address: Option<&str>, text: &str) -> Option<std::thread::JoinHandle<()>> {
    let address = address.map(str::trim).filter(|a| is_web_address(a))?;
    let (address, body) = (address.to_string(), json!({ "content": text }).to_string());
    Some(std::thread::spawn(move || {
        post(&address, &body, "=https");
    }))
}

/// Hands the text over with Windows' own curl; `proto` is what it may speak. Returns whether the other side took it.
fn post(address: &str, body: &str, proto: &str) -> bool {
    // JSON body travels over stdin so webhook URLs/messages are not exposed in process command lines.
    system::run_with_stdin(
        "curl.exe",
        &[
            "--silent",
            "--fail",
            "--proto",
            proto,
            "--tlsv1.2",
            "--max-time",
            "15",
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "--",
            address,
        ],
        body.as_bytes(),
        Duration::from_secs(20),
    )
    .is_some_and(|o| o.success)
}

/// What is kept and changed when Auto has proven the values: the result, and the values for every start of Windows when they are
/// set there, for the cores that were proven and no others. Returns whether those were changed.
pub fn proven(store: &Store, r: &Result) -> bool {
    keep(store, r);
    let Some((cpu, saved)) = store.load_saved_profile() else {
        return false;
    };
    let values: Vec<i32> = r
        .values
        .iter()
        .enumerate()
        .map(|(core, value)| match saved.get(&(core as i32)) {
            Some(old) if cpu == r.cpu && !r.cores.contains(&core) => *old,
            _ => *value,
        })
        .collect();
    store.save_profile(&r.cpu, &values, &r.at).is_ok()
}

/// The text of a message about the end of Auto.
pub fn end_message(r: &Result, proven: bool) -> String {
    let who = pbo_app::text::who(pbo_app::text::Lang::En, &r.cores, r.values.len());
    let values: Vec<String> = r.values.iter().map(|v| v.to_string()).collect();
    format!(
        "CoreCurve, {}: {} Values: {}",
        r.cpu.trim(),
        match (proven, r.rounds) {
            (true, 0 | 1) => format!("Auto is done, {who} held under every load."),
            (true, n) => format!("{who} held in {n} rounds of the proof."),
            (false, _) => "Auto ended early, the values are not proven.".to_string(),
        },
        values.join(" ")
    )
}

/// Something that can be posted to: https, a non-local host, and no character that would end an argument.
pub fn is_web_address(text: &str) -> bool {
    text.strip_prefix("https://").is_some_and(|rest| {
        let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or("");
        let host_port = authority.rsplit('@').next().unwrap_or("");
        let host = host_port
            .strip_prefix('[')
            .and_then(|s| s.split(']').next())
            .unwrap_or_else(|| host_port.split(':').next().unwrap_or(""))
            .to_ascii_lowercase();
        let blocked = host.is_empty()
            || !host.contains('.')
            || host == "localhost"
            || host.ends_with(".localhost")
            || host.starts_with("127.")
            || host.starts_with("169.254.")
            || host.starts_with("10.")
            || host.starts_with("0.")
            || host.starts_with("192.168.")
            || is_rfc1918_172(&host);
        !blocked
            && rest
                .chars()
                .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '<' | '>' | '\\' | '`'))
    })
}

fn is_rfc1918_172(host: &str) -> bool {
    host.strip_prefix("172.")
        .and_then(|r| r.split('.').next())
        .and_then(|s| s.parse::<u8>().ok())
        .is_some_and(|o| (16..=31).contains(&o))
}

/// Switches the computer off in two minutes. Windows says so and it can be called back.
pub fn shut_down() -> bool {
    system::run(
        "shutdown.exe",
        &[
            "/s",
            "/t",
            &SHUTDOWN_SECONDS.to_string(),
            "/c",
            "CoreCurve: Auto has ended.",
        ],
        Duration::from_secs(15),
    )
    .is_some_and(|o| o.success)
}

pub fn call_shutdown_back() -> bool {
    system::run("shutdown.exe", &["/a"], Duration::from_secs(15)).is_some_and(|o| o.success)
}

/// Plain-text UEFI cheat sheet showing Sign, Magnitude, and recommended extra safety note.
pub fn bios_cheatsheet_text(r: &Result) -> String {
    let mut lines = vec![format!("CoreCurve BIOS Cheat Sheet ({})", r.cpu.trim())];
    for (core, &value) in r.values.iter().enumerate() {
        let (sign, mag) = if value < 0 {
            ("Negative", -value)
        } else {
            ("Positive", value)
        };
        lines.push(format!(
            "Core {core:2}: Sign={sign:<8} Magnitude={mag:2}  ({value:+})"
        ));
    }
    lines.push("Tip: For extra daily headroom consider reducing each magnitude by 2.".into());
    lines.join("\n")
}

/// The result as a page of its own, to keep or to show.
pub fn page(
    r: &Result,
    learned: &pbo_core::knowledge::Knowledge,
    version: &str,
    bench_summary: Option<&pbo_core::stretch::Summary>,
) -> String {
    let safe = |t: &str| {
        t.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let rows: String = r
        .values
        .iter()
        .enumerate()
        .map(|(core, value)| {
            let k = learned.get(&(core as u32)).copied().unwrap_or_default();
            let n = |v: Option<i32>| v.map_or("–".to_string(), |v| v.to_string());
            let conf = match pbo_app::ports::core_confidence(
                k.best_passed,
                if r.cores.contains(&core) { r.rounds } else { 0 },
            ) {
                pbo_app::ports::Confidence::Proven => "Proven",
                pbo_app::ports::Confidence::Searched => "Searched",
                pbo_app::ports::Confidence::Preliminary => "Preliminary",
                pbo_app::ports::Confidence::Untested => "Untested",
            };
            format!(
                "<tr><td>Core {core}</td><td class=v>{value}</td><td>{}</td><td>{}</td><td>{conf}</td></tr>\n",
                n(k.best_passed),
                n(k.worst_failed)
            )
        })
        .collect();
    let who = pbo_app::text::who(pbo_app::text::Lang::En, &r.cores, r.values.len());
    let state = match r.rounds {
        0 => "Not proven".to_string(),
        1 => format!("Proof passed by {who}"),
        n => format!("Proof passed {n} times by {who}"),
    };
    let cheatsheet = safe(&bios_cheatsheet_text(r));
    let bench_html = bench_summary.map_or(String::new(), |s| {
        format!(
            "<p>{}</p>",
            safe(&pbo_app::text::throughput_summary(
                pbo_app::text::Lang::En,
                s
            ))
        )
    });
    format!(
        "<!doctype html><html lang=en><meta charset=utf-8><title>CoreCurve: {cpu}</title>\
<style>body{{font:16px/1.5 'Segoe UI',sans-serif;max-width:680px;margin:40px auto;padding:0 16px;color:#1b1d22}}\
h1{{font-size:24px;margin:0}}p{{color:#5f6672}}table{{border-collapse:collapse;width:100%;margin:24px 0}}\
th,td{{text-align:left;padding:8px 12px;border-bottom:1px solid #d9dee6}}th{{font-size:13px;color:#5f6672}}\
.v{{font-weight:700;color:#b36f00}}pre{{background:#f1f3f6;padding:12px;border-radius:8px;overflow:auto}}</style>\
<h1>{cpu}</h1><p>{state} · {at} · CoreCurve {version}</p>{bench_html}\
<table><tr><th>Core<th>Curve Optimizer<th>Deepest that held<th>Failed at<th>Confidence</tr>\n{rows}</table>\
<p>For the BIOS: Curve Optimizer, Per Core, Sign Negative, Magnitude the number without the minus (for extra daily margin consider reducing magnitude by 2). A test that passes proves that the \
cores held in that test.</p><details><summary>UEFI cheat sheet</summary><pre>{cheatsheet}</pre></details></html>",
        cpu = safe(&r.cpu),
        at = safe(&r.at),
        version = safe(version)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(tag: &str) -> Store {
        let root = std::env::temp_dir().join(format!("pbo-around-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Store { root }
    }

    #[test]
    fn every_proof_takes_the_next_round_of_loads() {
        let s = store("round");
        assert_eq!(
            [
                next_proof_round(&s),
                next_proof_round(&s),
                next_proof_round(&s)
            ],
            [0, 1, 2]
        );
        let _ = std::fs::remove_dir_all(&s.root);
    }

    #[test]
    fn a_result_is_found_again_for_the_same_processor_only() {
        let s = store("result");
        let mut r = Result {
            cpu: "Ryzen X".into(),
            values: vec![-20, -25],
            cores: vec![0, 1],
            rounds: 2,
            at: "2026-12-17 14:00".into(),
        };
        keep(&s, &r);
        assert_eq!(kept(&s, " ryzen x ", 2, -30), Some(r.clone()));
        assert_eq!(kept(&s, "Ryzen Y", 2, -30), None);
        assert_eq!(kept(&s, "Ryzen X", 8, -30), None);
        assert_eq!(kept(&s, "Ryzen X", 2, -22), None);
        // What was not proven is nothing to go back to.
        r.rounds = 0;
        keep(&s, &r);
        assert_eq!(kept(&s, "Ryzen X", 2, -30), None);
        let _ = std::fs::remove_dir_all(&s.root);
    }

    #[test]
    fn a_result_of_some_cores_claims_nothing_about_the_others() {
        let s = store("some");
        let of = |values: &[i32], cores: &[usize], rounds| Result {
            cpu: "Ryzen X".into(),
            values: values.to_vec(),
            cores: cores.to_vec(),
            rounds,
            at: "now".into(),
        };
        let now = || kept(&s, "Ryzen X", 3, -30).unwrap();
        assert!(end_message(&of(&[-20, -25, -27], &[2], 1), true).contains("core 2 held"));
        proven(&s, &of(&[-20, -25, -27], &[0, 1, 2], 3));
        // Core 2 again, while core 1 was changed by hand: that one is no longer proven, core 0 still is.
        proven(&s, &of(&[-20, -30, -22], &[2], 1));
        assert_eq!((now().cores, now().rounds), (vec![0, 2], 1));
        // The values of every start: only those of the proven cores are taken over.
        s.save_profile("Ryzen X", &[-10, -11, -12], "then").unwrap();
        assert!(proven(&s, &of(&[-20, -30, -22], &[2], 1)));
        let (_, saved) = s.load_saved_profile().unwrap();
        assert_eq!(saved.into_values().collect::<Vec<_>>(), vec![-10, -11, -22]);
        let _ = std::fs::remove_dir_all(&s.root);
    }

    #[test]
    fn a_message_arrives_whole() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/hook", listener.local_addr().unwrap());
        let receiver = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut got = Vec::new();
            let mut part = [0u8; 4096];
            while !String::from_utf8_lossy(&got).contains("}") {
                match s.read(&mut part) {
                    Ok(n) if n > 0 => got.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
            s.write_all(
                b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
            String::from_utf8_lossy(&got).into_owned()
        });
        let r = Result {
            cpu: "Ryzen \"X\" & 100 % größer".into(),
            values: vec![-20, 0],
            cores: vec![0, 1],
            rounds: 1,
            at: "now".into(),
        };
        let text = end_message(&r, true);
        assert!(post(
            &address,
            &json!({ "content": text }).to_string(),
            "=http"
        ));
        let got = receiver.join().unwrap();
        assert!(got.starts_with("POST /hook"), "{got}");
        let body = got.split("\r\n\r\n").nth(1).unwrap();
        let read: Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"));
        assert_eq!(read["content"].as_str(), Some(text.as_str()));
    }

    /// Really tells Windows to go off, and calls it back at once.
    #[test]
    #[ignore]
    fn the_shutdown_is_asked_for_and_called_back() {
        let asked = shut_down();
        let back = call_shutdown_back();
        // Once more, whatever was said: this must not stay.
        let nothing_left = !call_shutdown_back();
        assert!(
            asked && back && nothing_left,
            "{asked} {back} {nothing_left}"
        );
    }

    #[test]
    fn only_a_safe_web_address_is_posted_to() {
        assert!(is_web_address("https://discord.com/api/webhooks/1/a-b_c"));
        for bad in [
            "http://discord.com/x",
            "https://",
            "https://localhost/x",
            "https://a.b/\" --output x",
            "https://a.b/ c",
            "",
        ] {
            assert!(!is_web_address(bad), "{bad}");
        }
    }

    #[test]
    fn the_page_shows_the_values_and_nothing_can_break_out_of_it() {
        let r = Result {
            cpu: "<b>Ryzen</b>".into(),
            values: vec![-20, -25],
            cores: vec![0, 1],
            rounds: 3,
            at: "now".into(),
        };
        let p = page(&r, &Default::default(), "1.0.0", None);
        assert!(p.contains("CoreCurve 1.0.0"));
        assert!(p.contains("&lt;b&gt;Ryzen") && !p.contains("<b>Ryzen"));
        assert!(
            p.contains("Proof passed 3 times by every core") && p.contains("<td class=v>-25</td>")
        );
    }
}
