# CoreCurve 1.0.0

**A simpler, safer fresh start — formerly known as PboStudio.**

## What's new (the short version)

- **New name: CoreCurve (`corecurve.exe`).** Same idea, cleaner start. Coming from PboStudio? Run `corecurve import` to bring over your saved history and values.
- **Catches hidden slowdowns.** Some Zen 4/5 undervolts look stable even while the CPU silently slows down (*clock stretching*). CoreCurve now checks real speed before and after tuning and shows the result right on the finish screen and in the saved report.
- **Checks idle & wake-up stability.** Crashes often happen when a core wakes up from rest, not just at full load. CoreCurve now includes a dedicated idle/wake-up check before locking values and during proof runs.
- **New *Express* quick check.** Want a fast first pass without committing to several hours? Pick **Express** right next to *Fast*, *Balanced*, and *Thorough* (marked clearly as a screening pass — confirm afterwards with *Fast* or *Balanced*).
- **Easier to read & use.** Straight 16-core layout, equal-scale bars, combined status pills, clearer recovery prompt after a crash, proper singular/plural wording in German & English, and a **Save as a page** button in the BIOS list.
- **Safer out of the box.** Updated dependencies, stricter read-only defaults for the background helper, and clearer first-start guidance.

## How to start

1. Download **`corecurve.exe`** from the assets below and place it in its own folder.
2. Open it and accept the Windows administrator prompt.
3. Click **Set everything up**, then **Start**.

> **Good to know:** Finding a core's limit can cause a crash or reboot — save open work first. Nothing is written to your BIOS automatically. `corecurve.exe` is not code-signed yet, so SmartScreen may warn; compare its SHA-256 against `SHA256SUMS.txt`. Zen 4 / Zen 5 families run a mandatory self-test before writing any value.

---

<details>
<summary><b>Technical details &amp; full change summary</b></summary>

### Highlights in 1.0.0
- **Fresh cut & rebrand:** `version = "1.0.0"`, binary `corecurve.exe`, tag prefix `corecurve-v*`, data folder `%ProgramData%\CoreCurve`, logon task `CoreCurveResume`, mutexes `CoreCurve_Run` / `CoreCurve_Agent`, updater URL pointed at the `CoreCurve` releases API, CI release workflow (`corecurve-v*`, co-located docs, never `--clobber`).
- **Throughput clock-stretching detection (`pbo-core::stretch`, `pbo-os::bench`):** pinned deterministic micro-benchmark (median of 3 runs) before vs. after tuning; flags ≥ 5 % drops in logs, GUI results, and `result.html`.
- **Explicit idle/wake-up integrity check (`pbo_os::bench::idle_wake_check`):** 12 pause/wake checksum cycles during `tune` lock and proof `run` passes.
- **`Express` intensity (`Intensity::Express`):** 1 min/test screening mode in the 2×2 intensity selector (`express` / `fast` / `normal` / `thorough`).
- **Includes prior unreleased `1.4.0` hardening & refactor:**
  - Per-CCD preferred-core headroom on dual-CCD CPUs, AVX-512F 6th proof leg, custom `yc_tests` / `yc_memory_mb` persisted across Auto resume, enforced self-test inside `Machine::set_margin`.
  - Split monolithic `commands.rs` into `crates/pbo/src/commands/{mod,options,run,tune,ops,plan_cmd}.rs`.
  - GUI layout overhaul (fixed depth-bar scale, 16-core alignment, unified crash-recovery card, BIOS export actions, `text.rs` DE/EN singular/plural fixes).
  - Security fixes: `pbo helper` read-only by default (`--token` CSPRNG or `--allow-control`), atomic crash markers, pipe hardening (`FILE_FLAG_FIRST_PIPE_INSTANCE`, client cap, 64 KiB rejection, `TOKEN_USER` alignment), report redaction, download redirect allowlist + private temp dir, webhook stdin + private-IP blocking.
  - Resolved all 5 RustSec vulnerabilities + 1 unsound warning in `Cargo.lock` (`cargo audit` exits `0`; only transitive `egui` `ttf-parser` / `owned_ttf_parser` notices remain).

### Bundled files
- `corecurve.exe` — Windows x64 single binary (GUI + CLI)
- `SHA256SUMS.txt` — SHA-256 checksum for `corecurve.exe`
- `guide.md` / `anleitung.md` — English & German user guides
- `CHANGELOG.md` — complete technical changelog
- `LICENSE` / `THIRD-PARTY.txt` — GPL-3.0 and embedded dependency licenses

Full technical history: [`docs/rust/CHANGELOG.md`](CHANGELOG.md).

</details>
