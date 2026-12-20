//! Command-line options for `run`, `tune`, `resume`, `auto`, and `estimate`, plus conversion from [`pbo_app::plan::Plan`].

use pbo_core::tuner::{self, Mode};

use crate::stress::EngineKind;

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub seconds: u64,
    pub cores: Option<Vec<usize>>,
    pub engine: EngineKind,
    pub smt: bool,
    pub guardband: i32,
    /// Where the search of a core that holds nothing begins, in counts below zero; none: the family's suggestion.
    pub start: Option<u32>,
    pub mode: Mode,
    pub fft: Option<pbo_core::engine::FftPreset>,
    pub prime_mode: pbo_core::engine::Prime95Mode,
    /// Further steps per core after the first.
    pub then: Vec<pbo_app::plan::Step>,
    /// How many times a test of the held values goes round the cores.
    pub rounds: u32,
    /// The order the cores are tested in.
    pub order: pbo_core::order::CoreOrder,
    /// What a test of the held values does when a core fails.
    pub on_error: pbo_core::onerror::OnError,
    /// A sound at an error and at the end of the run.
    pub notify: bool,
    /// Which algorithms y-cruncher runs.
    pub yc_set: pbo_core::engine::YcSet,
    /// How the load is interrupted so the core has to boost back up.
    pub transient: pbo_core::transient::Transient,
    /// Seconds of rest between two cores, for them to cool down.
    pub pause: u64,
    /// After a crash, carry on with Auto by itself (`pbo resume --continue`).
    pub continue_auto: bool,
    /// The countdown before that, in seconds.
    pub wait: u64,
    /// y-cruncher's algorithms of one's own, by their tags; none: the set that was chosen.
    pub yc_tests: Option<Vec<String>>,
    /// The memory y-cruncher's stress test gets for each logical processor, in MiB; none: 64.
    pub yc_memory_mb: Option<u32>,
    /// The other cores at 0 while one is tested; none: a search does it and a test does not.
    pub isolate: Option<bool>,
    /// A restore point of Windows before values are changed.
    pub restore_point: bool,
}

impl Options {
    /// What a plan means for the commands: the window, the helper and `pbo plan run` all start from this one place, so
    /// what is shown is what runs.
    pub fn from_plan(plan: &pbo_app::plan::Plan) -> Options {
        Options {
            seconds: u64::from(plan.seconds_per_test),
            cores: if plan.cores.is_empty() {
                None
            } else {
                Some(plan.cores.clone())
            },
            engine: match plan.engine {
                pbo_app::plan::Engine::Prime95 => EngineKind::Prime95,
                pbo_app::plan::Engine::YCruncher => EngineKind::YCruncher,
            },
            smt: plan.smt,
            guardband: plan.guardband,
            start: (plan.start > 0).then_some(plan.start),
            mode: plan.search.mode().unwrap_or(Mode::Coarse),
            fft: Some(plan.fft),
            prime_mode: plan.mode,
            then: plan.then.clone(),
            rounds: plan.rounds,
            order: plan.order,
            transient: plan.transient,
            on_error: plan.on_error,
            notify: plan.notify,
            yc_set: plan.yc_set,
            pause: plan.pause.into(),
            continue_auto: false,
            wait: crate::autorun::DEFAULT_COUNTDOWN_SECONDS,
            yc_tests: plan.yc_tests.clone(),
            yc_memory_mb: plan.yc_memory_mb,
            isolate: (plan.isolate != (plan.search != pbo_app::plan::Search::Off))
                .then_some(plan.isolate),
            restore_point: true,
        }
    }
}

pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        seconds: 60,
        cores: None,
        engine: EngineKind::Prime95,
        smt: false,
        guardband: tuner::DEFAULT_GUARDBAND,
        start: None,
        mode: Mode::Coarse,
        fft: None,
        prime_mode: pbo_core::engine::Prime95Mode::Avx2,
        then: Vec::new(),
        rounds: 1,
        order: pbo_core::order::CoreOrder::default(),
        transient: pbo_core::transient::Transient::default(),
        on_error: pbo_core::onerror::OnError::default(),
        notify: true,
        yc_set: pbo_core::engine::YcSet::default(),
        pause: 0,
        continue_auto: false,
        wait: crate::autorun::DEFAULT_COUNTDOWN_SECONDS,
        yc_tests: None,
        yc_memory_mb: None,
        isolate: None,
        restore_point: true,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--seconds" => {
                let text = value("--seconds")?;
                o.seconds = if text.eq_ignore_ascii_case("auto") {
                    0
                } else {
                    text.parse()
                        .map_err(|_| "--seconds takes a number of seconds, or auto")?
                };
            }
            "--on-error" => {
                let text = value("--on-error")?;
                o.on_error = pbo_core::onerror::OnError::from_id(text).ok_or(format!(
                    "--on-error takes continue, skip or stop, not '{text}'"
                ))?;
            }
            "--quiet" => o.notify = false,
            "--yc-set" => {
                let text = value("--yc-set")?;
                o.yc_set = pbo_core::engine::YcSet::from_id(text).ok_or(format!(
                    "--yc-set takes curve-optimizer or fast-discovery, not '{text}'"
                ))?;
            }
            "--cores" => {
                let list = value("--cores")?;
                o.cores = Some(
                    list.split(',')
                        .map(|c| {
                            c.trim()
                                .parse::<usize>()
                                .map_err(|_| format!("'{c}' is not a core number"))
                        })
                        .collect::<Result<_, _>>()?,
                );
            }
            "--engine" => {
                let n = value("--engine")?;
                o.engine = EngineKind::from_name(n)
                    .ok_or(format!("unknown engine '{n}' (prime95 or ycruncher)"))?;
            }
            "--smt" => o.smt = true,
            "--start" => {
                let n: u32 = value("--start")?
                    .parse()
                    .ok()
                    .filter(|n| (1..=30).contains(n))
                    .ok_or("--start takes a number from 1 to 30")?;
                o.start = Some(n);
            }
            "--pause" => {
                o.pause = value("--pause")?
                    .parse()
                    .ok()
                    .filter(|n| *n <= 3600)
                    .ok_or("--pause takes a number of seconds, up to 3600")?;
            }
            "--no-restore-point" => o.restore_point = false,
            "--isolate" => o.isolate = Some(true),
            "--together" => o.isolate = Some(false),
            "--continue" => o.continue_auto = true,
            "--wait" => {
                o.wait = value("--wait")?
                    .parse()
                    .ok()
                    .filter(|n| *n <= 3600)
                    .ok_or("--wait takes a number of seconds, up to 3600")?;
            }
            "--yc-tests" => {
                let list = value("--yc-tests")?;
                let mut tags = Vec::new();
                for part in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    tags.push(
                        pbo_core::engine::ycruncher_tag(part)
                            .ok_or(format!(
                                "'{part}' is not a y-cruncher stress test (one of: {})",
                                pbo_core::engine::YCRUNCHER_TAGS.join(", ")
                            ))?
                            .to_string(),
                    );
                }
                if tags.is_empty() {
                    return Err("--yc-tests needs at least one test".into());
                }
                o.yc_tests = Some(tags);
            }
            "--yc-memory" => {
                o.yc_memory_mb = Some(
                    value("--yc-memory")?
                        .parse()
                        .ok()
                        .filter(|n| (16..=4096).contains(n))
                        .ok_or("--yc-memory takes MiB for each logical processor, 16 to 4096")?,
                );
            }
            "--guardband" => {
                o.guardband = value("--guardband")?
                    .parse()
                    .ok()
                    .filter(|n| (0..=10).contains(n))
                    .ok_or("--guardband takes a number from 0 to 10")?
            }
            "--fine" => o.mode = Mode::Fine,
            "--step" => {
                let n: u32 = value("--step")?
                    .parse()
                    .ok()
                    .filter(|n| (1..=tuner::MAX_STEP as u32).contains(n))
                    .ok_or(format!(
                        "--step takes a number from 1 to {}",
                        tuner::MAX_STEP
                    ))?;
                o.mode = pbo_app::plan::Search::stepping(n)
                    .mode()
                    .unwrap_or(Mode::Coarse);
            }
            "--order" => {
                let name = value("--order")?;
                o.order = pbo_core::order::CoreOrder::from_id(name).ok_or(format!(
                    "--order takes sequential, alternate, random or pairs, not '{name}'"
                ))?;
            }
            "--transient" => {
                let text = value("--transient")?;
                o.transient = pbo_core::transient::Transient::from_text(text).ok_or(format!(
                    "--transient takes off, bursts, game, periodic or periodic:EVERY:PAUSE, not '{text}'"
                ))?;
            }
            "--rounds" => {
                o.rounds = value("--rounds")?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=50).contains(n))
                    .ok_or("--rounds takes a number from 1 to 50")?;
            }
            "--then" => {
                let list = value("--then")?;
                for part in list.split('+').filter(|p| !p.is_empty()) {
                    o.then.push(
                        pbo_app::plan::Step::from_text(part)
                            .ok_or(format!("'{part}' is not a step (engine:mode:fft)"))?,
                    );
                }
            }
            "--mode" => {
                o.prime_mode = match value("--mode")?.to_ascii_lowercase().as_str() {
                    "sse" => pbo_core::engine::Prime95Mode::Sse,
                    "avx" => pbo_core::engine::Prime95Mode::Avx,
                    "avx2" => pbo_core::engine::Prime95Mode::Avx2,
                    "avx512" => pbo_core::engine::Prime95Mode::Avx512,
                    other => {
                        return Err(format!("unknown mode '{other}' (sse, avx, avx2 or avx512)"))
                    }
                }
            }
            "--fft" => {
                let n = value("--fft")?;
                o.fft = Some(
                    pbo_core::engine::FftPreset::from_name(n)
                        .ok_or(format!("unknown FFT preset '{n}'"))?,
                );
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(o)
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    use pbo_app::plan::{Engine, Plan, Search};

    fn plans() -> Vec<Plan> {
        let base = Plan::recommended();
        vec![
            base.clone(),
            Plan {
                cores: vec![2, 5],
                ..base.clone()
            },
            Plan {
                engine: Engine::YCruncher,
                search: Search::Off,
                seconds_per_test: 30,
                ..base.clone()
            },
            Plan {
                search: Search::Fine,
                guardband: 5,
                smt: true,
                ..base.clone()
            },
            Plan {
                cores: vec![0],
                engine: Engine::YCruncher,
                search: Search::Coarse,
                guardband: 0,
                ..base.clone()
            },
            Plan {
                seconds_per_test: 3600,
                search: Search::Off,
                smt: true,
                cores: vec![7, 1, 3],
                ..base.clone()
            },
            // What to do at an error, no sound, a range of one's own, the other set, an auto time.
            Plan {
                on_error: pbo_core::onerror::OnError::Stop,
                notify: false,
                yc_set: pbo_core::engine::YcSet::FastDiscovery,
                fft: pbo_core::engine::FftPreset::Custom(36, 248),
                seconds_per_test: 0,
                order: pbo_core::order::CoreOrder::Pairs,
                ..base.clone()
            },
            // The order and the interruptions of the load.
            Plan {
                order: pbo_core::order::CoreOrder::Alternate,
                transient: pbo_core::transient::Transient::Bursts,
                ..base.clone()
            },
            Plan {
                order: pbo_core::order::CoreOrder::Random,
                transient: pbo_core::transient::Transient::Periodic {
                    every_s: 5,
                    pause_s: 1,
                },
                ..base.clone()
            },
            Plan {
                isolate: false,
                transient: pbo_core::transient::Transient::Off,
                ..base.clone()
            },
            // A ready-made list: two steps and three rounds.
            Plan {
                search: Search::Off,
                seconds_per_test: 360,
                rounds: 3,
                then: vec![pbo_app::plan::Step {
                    engine: Engine::YCruncher,
                    mode: pbo_core::engine::Prime95Mode::Avx2,
                    fft: pbo_core::engine::FftPreset::Smallest,
                    light: true,
                    game: true,
                }],
                isolate: true,
                pause: 15,
                yc_tests: Some(vec!["N63".into(), "VT3".into()]),
                yc_memory_mb: Some(128),
                ..base
            },
        ]
    }

    /// What the window shows is what the command line runs: the command line that a plan prints, read back by the
    /// command line's own parser, means exactly what the plan means (ux.md, rule 1: what is shown runs).
    #[test]
    fn the_printed_command_line_means_what_the_plan_means() {
        for plan in plans() {
            let line = plan.command_line();
            let tokens: Vec<String> = line.split(' ').map(str::to_string).collect();
            assert_eq!(tokens[0], "pbo");
            // The verb says whether the processor is written to.
            assert_eq!(tokens[1] == "tune", plan.search != Search::Off, "{line}");
            let parsed = parse(&tokens[2..]).unwrap_or_else(|e| panic!("{line}: {e}"));
            let meant = Options::from_plan(&plan);
            // `--fine` and the mode only matter for a search; a plan without one carries the default.
            let same = Options {
                mode: if plan.search == Search::Off {
                    parsed.mode
                } else {
                    meant.mode
                },
                ..meant.clone()
            };
            // No --fft means the default range, which the plan carries explicitly.
            let norm = |mut o: Options| {
                o.fft = o.fft.or(Some(pbo_core::engine::FftPreset::Smallest));
                o
            };
            assert_eq!(norm(parsed), norm(same), "{line}");
        }
    }

    #[test]
    fn a_plan_file_means_the_same_as_the_plan_it_was_written_from() {
        for plan in plans() {
            let back = Plan::from_toml(&plan.to_toml()).unwrap();
            assert_eq!(Options::from_plan(&back), Options::from_plan(&plan));
            assert_eq!(back.command_line(), plan.command_line());
        }
    }
}

#[cfg(test)]
mod option_tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_rest_between_cores_is_a_number_of_seconds_up_to_an_hour() {
        assert_eq!(parse(&args(&["--pause", "20"])).unwrap().pause, 20);
        assert_eq!(parse(&args(&[])).unwrap().pause, 0);
        assert!(parse(&args(&["--pause", "3601"])).is_err());
        assert!(parse(&args(&["--pause", "soon"])).is_err());
        assert!(parse(&args(&["--pause"])).is_err());
    }

    #[test]
    fn y_cruncher_tests_are_checked_against_its_tags_and_spelled_as_it_wants() {
        let o = parse(&args(&["--yc-tests", "sftv4, vt3,N63"])).unwrap();
        assert_eq!(
            o.yc_tests,
            Some(vec![
                "SFTv4".to_string(),
                "VT3".to_string(),
                "N63".to_string()
            ])
        );
        assert!(parse(&args(&["--yc-tests", "SFTv4,nonsense"])).is_err());
        assert!(parse(&args(&["--yc-tests", ","])).is_err());
        assert_eq!(parse(&args(&[])).unwrap().yc_tests, None);
    }

    #[test]
    fn y_cruncher_memory_has_a_sensible_range() {
        assert_eq!(
            parse(&args(&["--yc-memory", "128"])).unwrap().yc_memory_mb,
            Some(128)
        );
        assert!(parse(&args(&["--yc-memory", "8"])).is_err());
        assert!(parse(&args(&["--yc-memory", "100000"])).is_err());
    }

    #[test]
    fn carrying_on_after_a_crash_has_a_countdown_of_a_minute_unless_told_otherwise() {
        let o = parse(&args(&["--continue"])).unwrap();
        assert!(o.continue_auto);
        assert_eq!(o.wait, crate::autorun::DEFAULT_COUNTDOWN_SECONDS);
        assert_eq!(parse(&args(&["--wait", "5"])).unwrap().wait, 5);
        assert!(!parse(&args(&[])).unwrap().continue_auto);
        assert!(parse(&args(&["--wait", "7200"])).is_err());
    }

    #[test]
    fn the_start_is_a_depth_from_one_to_thirty() {
        assert_eq!(parse(&args(&["--start", "20"])).unwrap().start, Some(20));
        assert!(parse(&args(&["--start", "0"])).is_err());
        assert!(parse(&args(&["--start", "31"])).is_err());
    }
}
