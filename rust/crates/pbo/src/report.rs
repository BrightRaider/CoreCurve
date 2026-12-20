//! `pbo report`: one file to attach to an issue or to read back later.
//!
//! What anyone who helps with a problem asks for, gathered into `pbo-report.txt` next to the program: the version, what the
//! processor holds, what the program remembers about each core, the machine checks Windows has logged, how Auto was
//! started, the end of the newest log, and the file `pbo diag` wrote if there is one. It runs the program itself for the
//! parts that have a command of their own, so the report says what those commands say.

use std::path::Path;

fn run_self(exe: &Path, args: &[&str]) -> String {
    match std::process::Command::new(exe).args(args).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            let err = String::from_utf8_lossy(&out.stderr);
            if !err.trim().is_empty() {
                text.push_str(&err);
            }
            text
        }
        Err(e) => format!("(could not run: {e})\n"),
    }
}

fn section(report: &mut String, title: &str, body: &str) {
    report.push_str(&format!("\n===== {title} =====\n"));
    let body = body.trim_end();
    report.push_str(if body.is_empty() { "(nothing)" } else { body });
    report.push('\n');
}

/// The last `lines` lines of the newest daily log, without the readings (they are every few seconds and drown the rest).
pub(crate) fn log_tail(logs: &Path, lines: usize) -> String {
    let mut files: Vec<_> = std::fs::read_dir(logs)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("pbo_"))
        })
        .collect();
    files.sort();
    let Some(newest) = files.last() else {
        return String::new();
    };
    let text = std::fs::read_to_string(newest).unwrap_or_default();
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| !l.contains(" telemetry "))
        .collect();
    let skip = kept.len().saturating_sub(lines);
    format!(
        "{}\n{}",
        newest.file_name().unwrap_or_default().to_string_lossy(),
        kept[skip..].join("\n")
    )
}

/// Redacts Discord/webhook tokens and local Windows user profile paths before sharing `pbo-report.txt`.
pub(crate) fn redact_text(text: &str) -> String {
    let mut out = Vec::new();
    let mut redact_next = false;
    for line in text.lines() {
        let mut clean = if redact_next {
            redact_next = false;
            "[redacted]".to_string()
        } else {
            line.to_string()
        };
        if clean.trim() == "--webhook" {
            redact_next = true;
        }
        clean = redact_webhook_urls(&clean);
        clean = redact_user_paths(&clean);
        out.push(clean);
    }
    out.join("\n")
}

fn redact_window_json(text: &str) -> String {
    if let Ok(mut doc) =
        serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
    {
        if let Some(obj) = doc.as_object_mut() {
            if obj.get("webhook").is_some_and(|v| !v.is_null()) {
                obj.insert(
                    "webhook".into(),
                    serde_json::Value::String("[redacted]".into()),
                );
            }
        }
        if let Ok(pretty) = serde_json::to_string_pretty(&doc) {
            return redact_user_paths(&pretty);
        }
    }
    redact_text(text)
}

fn redact_webhook_urls(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    for needle in ["/api/webhooks/", "/webhooks/"] {
        if let Some(pos) = lower.find(needle) {
            let prefix_end = pos + needle.len();
            let rest = &line[prefix_end..];
            let token_len = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ')' | ']'))
                .unwrap_or(rest.len());
            return format!(
                "{}[redacted]{}",
                &line[..prefix_end],
                &line[prefix_end + token_len..]
            );
        }
    }
    line.to_string()
}

fn redact_user_paths(line: &str) -> String {
    let mut result = line.to_string();
    let mut search_from = 0usize;
    while search_from < result.len() {
        let lower = result[search_from..].to_ascii_lowercase();
        let Some(rel) = lower.find("\\users\\") else {
            break;
        };
        let name_start = search_from + rel + "\\users\\".len();
        let rest = &result[name_start..];
        let name_len = rest
            .find(['\\', '/', '"', '\'', ' ', '\t', ',', ')'])
            .unwrap_or(rest.len());
        if name_len == 0 {
            search_from = name_start;
            continue;
        }
        result.replace_range(name_start..name_start + name_len, "[user]");
        search_from = name_start + "[user]".len();
    }
    result
}

pub fn run(_args: &[String]) -> i32 {
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("cannot find this program");
        return 1;
    };
    let dir = crate::store::program_dir();
    let data_dir = crate::store::data_root();
    let runs = data_dir.join("runs");
    let mut report = String::from(
        "CoreCurve report. Look through it before you attach it: it names your processor, BIOS version and what the program logged (webhooks and user paths are redacted).\n",
    );
    section(
        &mut report,
        "version",
        &redact_text(&run_self(&exe, &["version"])),
    );
    section(
        &mut report,
        "status",
        &redact_text(&run_self(&exe, &["status"])),
    );
    section(
        &mut report,
        "what the program remembers",
        &redact_text(&run_self(&exe, &["knowledge"])),
    );
    section(
        &mut report,
        "machine checks Windows logged, 90 days",
        &redact_text(&run_self(&exe, &["whea", "--days", "90"])),
    );
    for name in ["auto_last.txt", "auto_resume.txt", "window.json"] {
        if let Ok(text) = std::fs::read_to_string(runs.join(name)) {
            let body = if name == "window.json" {
                redact_window_json(&text)
            } else {
                redact_text(&text)
            };
            section(&mut report, name, &body);
        }
    }
    section(
        &mut report,
        "the newest log (readings left out)",
        &redact_text(&log_tail(&runs.join("logs"), 300)),
    );
    let diag_path = [data_dir.join("pbo-diag.txt"), dir.join("pbo-diag.txt")]
        .into_iter()
        .find(|p| p.is_file());
    if let Some(dp) = diag_path {
        if let Ok(diag) = std::fs::read_to_string(dp) {
            let head: Vec<&str> = diag.lines().take(250).collect();
            section(
                &mut report,
                "pbo-diag.txt (the first 250 lines)",
                &redact_text(&head.join("\n")),
            );
        }
    }
    let path = data_dir.join("pbo-report.txt");
    match crate::store::atomic_write(&path, report.as_bytes()) {
        Ok(()) => {
            println!("Written: {}", path.display());
            0
        }
        Err(e) => {
            eprintln!("could not write {}: {e}", path.display());
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_webhooks_and_user_paths() {
        let auto =
            "--intensity\nfast\n--webhook\nhttps://example.invalid/hook/secret123\n--cores\n0,1";
        let clean_auto = redact_text(auto);
        assert!(clean_auto.contains("--webhook\n[redacted]"), "{clean_auto}");
        assert!(!clean_auto.contains("secret123"), "{clean_auto}");

        let win = r#"{"dark":true,"webhook":"https://discord.com/api/webhooks/123/TOKEN"}"#;
        let clean_win = redact_window_json(win);
        assert!(clean_win.contains("[redacted]"), "{clean_win}");
        assert!(!clean_win.contains("TOKEN"), "{clean_win}");

        let path_line = r"error in C:\Users\Alice\Desktop\pbo and C:\Users\Bob\runs\pbo.log";
        let clean_path = redact_text(path_line);
        assert_eq!(
            clean_path,
            r"error in C:\Users\[user]\Desktop\pbo and C:\Users\[user]\runs\pbo.log"
        );
    }

    #[test]
    fn the_tail_of_the_newest_log_leaves_the_readings_out() {
        let dir = std::env::temp_dir().join(format!("pbo-report-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pbo_2026-11-05.log"), "old day\n").unwrap();
        std::fs::write(
            dir.join("pbo_2026-11-06.log"),
            "first\n12:00:00 [1] telemetry core 0: temp 60.0C\nsecond\n12:00:05 [1] telemetry core 0: temp 61.0C\nthird\n",
        )
        .unwrap();
        let tail = log_tail(&dir, 2);
        assert!(tail.starts_with("pbo_2026-11-06.log"), "{tail}");
        assert!(tail.contains("second") && tail.contains("third"), "{tail}");
        assert!(
            !tail.contains("first") && !tail.contains("telemetry"),
            "{tail}"
        );
        // No logs at all is an empty section, not an error.
        let empty = std::env::temp_dir().join(format!("pbo-report-none-{}", std::process::id()));
        assert_eq!(log_tail(&empty, 10), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_section_with_nothing_in_it_says_so() {
        let mut report = String::new();
        section(&mut report, "knowledge", "  \n");
        assert!(report.contains("===== knowledge ====="));
        assert!(report.contains("(nothing)"));
    }
}
