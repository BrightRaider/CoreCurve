//! The window's side of the pipe to the helper (ADR-0014, mode B): the window runs without rights, the helper has them.
//!
//! The window never touches the processor in this mode. It asks the helper for the held values and for readings, starts
//! and stops runs through it, and turns what the helper reports about a run into the same events a run in its own process
//! would send, so the rest of the window does not know which mode it is in.

use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pbo_app::plan::Plan;
use pbo_app::wire::{escape, parse_flat, parse_string_array};

use crate::machine::Sample;
use crate::session::Event;

/// The pipe name the window uses for its own helper.
pub const WINDOW_PIPE: &str = "window";

#[derive(Clone)]
pub struct Link {
    pub pipe: String,
    pub token: Option<String>,
}

/// What the helper says about the processor and the run.
#[derive(Debug, Clone, Default)]
pub struct Remote {
    pub cpu: String,
    pub family: String,
    pub verified: bool,
    pub cores: usize,
    pub margins: Vec<i32>,
    pub deepest: i32,
    pub shallowest: i32,
    /// Where the search begins for a core that holds nothing yet.
    pub suggested_start: i32,
    /// The best and the second best core; none without a ranking, or from a helper that does not say.
    pub best: Option<usize>,
    pub second: Option<usize>,
    pub running: bool,
    pub core: Option<u32>,
    pub margin: Option<i32>,
    pub seconds: Option<u64>,
    pub finished: Option<i32>,
}

fn get<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

impl Link {
    pub fn new(pipe: &str) -> Link {
        Link {
            pipe: pipe.to_string(),
            token: None,
        }
    }

    pub fn new_with_token(pipe: &str, token: Option<String>) -> Link {
        Link {
            pipe: pipe.to_string(),
            token,
        }
    }

    fn token_field(&self) -> String {
        match &self.token {
            Some(t) if !t.is_empty() => format!(",\"token\":\"{}\"", escape(t)),
            _ => String::new(),
        }
    }

    pub fn call(&self, message: &str) -> Result<String, String> {
        pbo_os::pipe::call(&self.pipe, message)
    }

    fn call_flat(&self, message: &str) -> Result<Vec<(String, String)>, String> {
        let answer = self.call(message)?;
        let pairs = parse_flat(&answer)?;
        if get(&pairs, "ok") == Some("true") {
            Ok(pairs)
        } else {
            Err(get(&pairs, "error")
                .unwrap_or("the helper refused")
                .to_string())
        }
    }

    pub fn status(&self) -> Result<Remote, String> {
        let p = self.call_flat("{\"type\":\"status\"}")?;
        let num = |k: &str| get(&p, k).and_then(|v| v.parse::<i64>().ok());
        Ok(Remote {
            cpu: get(&p, "cpu").unwrap_or("").to_string(),
            family: get(&p, "family").unwrap_or("").to_string(),
            verified: get(&p, "verified") == Some("true"),
            cores: num("cores").unwrap_or(0) as usize,
            margins: get(&p, "margins")
                .unwrap_or("")
                .split(',')
                .filter_map(|m| m.trim().parse().ok())
                .collect(),
            deepest: num("deepest").unwrap_or(-30) as i32,
            shallowest: num("shallowest").unwrap_or(0) as i32,
            suggested_start: num("start").unwrap_or(0) as i32,
            best: num("best").and_then(|c| usize::try_from(c).ok()),
            second: num("second").and_then(|c| usize::try_from(c).ok()),
            running: get(&p, "running") == Some("true"),
            core: num("core").filter(|c| *c >= 0).map(|c| c as u32),
            margin: num("margin").map(|m| m as i32),
            seconds: num("seconds").map(|s| s as u64),
            finished: num("finished").map(|c| c as i32),
        })
    }

    pub fn sample(&self) -> Result<Sample, String> {
        let p = self.call_flat("{\"type\":\"sample\"}")?;
        let f = |k: &str| get(&p, k).and_then(|v| v.parse::<f32>().ok());
        Ok(Sample {
            temperature: f("temp"),
            ppt_watts: f("ppt"),
            tdc_amps: f("tdc"),
            edc_amps: f("edc"),
            temp_limit: f("temp_limit"),
            ppt_limit: f("ppt_limit"),
            tdc_limit: f("tdc_limit"),
            edc_limit: f("edc_limit"),
            clock_mhz: f("clock"),
            core_clocks: get(&p, "clocks")
                .unwrap_or("")
                .split(',')
                .map(|c| c.trim().parse::<f32>().ok())
                .collect(),
            core_requested_clocks: Vec::new(),
            core_volts: f("vcore").map(f64::from),
            core_vids: Vec::new(),
        })
    }

    pub fn start(&self, plan: &Plan) -> Result<(), String> {
        let mut message = String::from("{\"type\":\"start\"");
        message.push_str(&self.token_field());
        for (k, v) in plan.to_pairs() {
            message.push_str(&format!(",\"{k}\":\"{}\"", escape(&v)));
        }
        message.push('}');
        self.call_flat(&message).map(|_| ())
    }

    /// Asks the helper to put every core back to what it was proven to hold.
    pub fn resume(&self) -> bool {
        self.call_flat(&format!("{{\"type\":\"resume\"{}}}", self.token_field()))
            .is_ok()
    }

    /// Writes one core's value through the helper and returns what the processor holds afterwards.
    pub fn set(&self, core: usize, value: i32) -> Result<i32, String> {
        let p = self.call_flat(&format!(
            "{{\"type\":\"set\",\"core\":\"{core}\",\"value\":\"{value}\"{}}}",
            self.token_field()
        ))?;
        get(&p, "held")
            .and_then(|h| h.parse().ok())
            .ok_or_else(|| "the helper did not say what the core holds".to_string())
    }

    pub fn stop(&self) {
        let _ = self.call(&format!("{{\"type\":\"stop\"{}}}", self.token_field()));
    }

    pub fn shutdown(&self) {
        let _ = self.call(&format!("{{\"type\":\"shutdown\"{}}}", self.token_field()));
    }

    fn events_since(&self, since: u64) -> (Vec<String>, Option<i32>, u64) {
        let Ok(answer) = self.call(&format!("{{\"type\":\"events\",\"since\":\"{since}\"}}"))
        else {
            return (Vec::new(), None, since);
        };
        if let Ok(doc) = serde_json::from_str::<serde_json::Value>(&answer) {
            let lines: Vec<String> = doc["lines"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let finished = doc["finished"].as_i64().map(|v| v as i32);
            let next = doc["next"].as_u64().unwrap_or(since + lines.len() as u64);
            return (lines, finished, next);
        }
        let lines = parse_string_array(&answer, "lines");
        let next = since + lines.len() as u64;
        (lines, None, next)
    }

    /// Watches the helper's run and sends what it sees as events, until the run is over. Does not stop the run when it
    /// is told to go away (`quit`): a window that closes mid-run leaves the run going.
    pub fn bridge(
        &self,
        tx: Sender<Event>,
        quit: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> JoinHandle<()> {
        let link = self.clone();
        std::thread::spawn(move || {
            let mut last: Option<(u32, i32)> = None;
            let mut next_sample = Instant::now();
            let mut status_errors = 0u32;
            let mut cursor = 0u64;
            loop {
                if quit.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(400));
                let (lines, _, next) = link.events_since(cursor);
                cursor = next;
                for l in lines {
                    let _ = tx.send(Event::Line(l));
                }
                let status = match link.status() {
                    Ok(s) => {
                        status_errors = 0;
                        s
                    }
                    Err(_) => {
                        status_errors += 1;
                        if status_errors >= 3 {
                            let _ = tx.send(Event::Finished(1));
                            return;
                        }
                        continue;
                    }
                };
                if let (Some(core), Some(margin)) = (status.core, status.margin) {
                    if last != Some((core, margin)) {
                        last = Some((core, margin));
                        let _ = tx.send(Event::Progress {
                            core: core as usize,
                            margin,
                            seconds: status.seconds.unwrap_or(0),
                        });
                    }
                }
                if Instant::now() >= next_sample {
                    next_sample = Instant::now() + Duration::from_secs(2);
                    if let Ok(s) = link.sample() {
                        let _ = tx.send(Event::Sample(s));
                    }
                }
                if !status.running {
                    // Drain remaining lines written in the final moments (bounded in case of large backlog).
                    for _ in 0..8 {
                        let prev = cursor;
                        let (lines, _, next) = link.events_since(cursor);
                        cursor = next;
                        for l in lines {
                            let _ = tx.send(Event::Line(l));
                        }
                        if next == prev {
                            break;
                        }
                    }
                    let _ = tx.send(Event::Finished(status.finished.unwrap_or(0)));
                    return;
                }
            }
        })
    }
}
