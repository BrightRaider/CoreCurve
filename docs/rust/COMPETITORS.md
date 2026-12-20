# Competitor & Ecosystem Watchlist (CoreCurve)

Baseline captured on **2026-12-20** alongside **CoreCurve 1.0.0**. Purpose: track real user-relevant innovations, new AMD Ryzen generations / SMU tables, and driver or anti-cheat shifts without chasing bloat.

## Projects to Watch

| Project | Source / Upstream | Focus | Current Baseline (2026-12-20) | What to Check on Each Review |
| --- | --- | --- | --- | --- |
| **CoreCycler** | `sp00n/corecycler` | Script-based stability tester (Win/Ryzen/Intel) | `v0.11.0.3` (Feb 2026), Prime95/y-cruncher/Aida64/Linpack, INI config | New stress modes, Prime95/y-cruncher versions, Zen 4/5/6 presets, WHEA handling |
| **Undervolty** | `NessDan/Undervolty` | AM5 CO/PBO2 auto-tuner (MIT) | Zen 4/5 + X3D, ops/s clock-stretching check, lock-screen crash resume, LAN web status | Recovery UX, clock-stretching heuristics, Curve Shaper support |
| **CoTuner** | `lahudra/CoTuner` | Rust CO tuner for Zen 4 (MIT) | PawnIO, Prime95/y-cruncher, idle/wake-up stability, crash resume | Zen 4/5 mailbox findings, idle-stability methods, PawnIO handling |
| **RCOAT** | Overclock.net community | Zen 5 / X3D auto-tuner & frequency aligner | y-cruncher + `ryzen-smu-cli`, per-core clock alignment | Zen 5 frequency alignment ideas, SMU register insights |
| **CurveSmith** | GitHub (verify slug on next check) | Ryzen CO utility | Newly spotted in 2026-12 search | Scope, license, unique UX or safety features |
| **Project Hydra (HYDRA 2.0)** | Closed source / Patreon (1usmus) | Enthusiast suite (CO, Hybrid OC, eCLK, GPU/RAM diag, SQ AGENT) | Paid Patreon roadmap, broad & complex UI | Market positioning (CoreCurve stays free, open source, single-purpose, no tinker bloat) and Curve Shaper trends |
| **ZenStates-Core** | `irusanov/ZenStates-Core` | Upstream SMU / PM table reference (GPL-3.0) | Reference for Vermeer, Raphael, Granite Ridge | New PM table versions, Zen 5 X3D / Zen 6 / APU mailbox IDs, Curve Shaper |
| **PawnIO / Modules** | `namazso/PawnIO.Modules` (`pawnio.eu`) | Signed kernel driver (LGPL-2.1) | Current installer pinned by SHA-256 | New releases, SHA-256 updates, Defender/HVCI/anti-cheat notes |

## What CoreCurve 1.0.0 Already Covers
- Live Windows per-core tuning with automatic crash recovery and loop cap (`MAX_RESUMES_IN_A_ROW = 3`).
- Deterministic throughput clock-stretching detection + before/after summary (`pbo-core::stretch`).
- Explicit idle/wake-up integrity check (`pbo_os::bench::idle_wake_check`).
- Honest `Express` quick-check mode alongside `Fast`, `Balanced`, and `Thorough`.
- Dual-CCD per-CCD preferred-core headroom, AVX-512F 6th proof leg, BIOS cheat sheet / HTML export, EN/DE GUI & CLI.
- Read-only helper by default (`--token` / `--allow-control`), RustSec-clean `Cargo.lock`.

## High-Value Ideas Worth Revisiting (Anti-Bloat)
1. **Verify Zen 4 / Zen 5 PM tables & mailboxes** from real community `corecurve diag --raw` reports (highest real-world impact).
2. **Code signing (SignPath Foundation)** to eliminate Windows SmartScreen warnings.
3. **AMD Curve Shaper (Zen 5)** — evaluate read-only / tuning support once upstream register definitions and hardware evidence exist.
4. **Motherboard BIOS cheat sheet paths** (ASUS / MSI / Gigabyte / ASRock menu paths inside the BIOS dialog / HTML export).
5. **Explicitly skip:** RAM/FCLK tuning, fan curves, RGB, and heavy in-game overlays.
