# CoreCurve

*(formerly PboStudio)*

**Tune your AMD Ryzen CPU for lower temperatures, quieter fans, and better boost — without guessing or rebooting after every try.**

CoreCurve finds the best Curve Optimizer value for each core, checks that it stays fast and stable, and hands you a clean list to type into your BIOS.

One portable file (`corecurve.exe`, ~6 MB). No complex setup, no config files, no spreadsheets.

## Start in 3 easy steps

1. Download **`corecurve.exe`** from the **[latest release](../../releases/latest)** and put it in its own folder.
2. Open it and accept the Windows administrator prompt *(needed to talk to your CPU)*.
3. Click **Set everything up**, then click **Start**.

**[English Guide](docs/rust/guide.md)** · **[Deutsche Anleitung](docs/rust/anleitung.md)** · **[Release Notes](docs/rust/RELEASE_NOTES.md)**

> **Heads up before you start:** Tuning finds a core's limit by going slightly past it, so a freeze or restart can happen — save open work first. Nothing is written to your BIOS automatically; values reset after a reboot until you enter them in your BIOS or turn on *Apply at logon*.

## Why CoreCurve?

| Benefit | What it means for you |
|---|---|
| **One-click setup & start** | Downloads the required driver and test tools automatically and checks every file. |
| **No reboot loop** | Tests cores live in Windows instead of restarting into BIOS for every single step. |
| **Catches hidden slowdowns** | Measures real speed before and after tuning so a "stable" core that quietly slows down gets flagged. |
| **Tests real-life loads** | Checks idle, wake-up, light bursts, and game-like load changes — not just full-blast heat. |
| **Blames the right core** | Isolates each core while searching and reads Windows crash logs so bad values are skipped next time. |
| **Recovers safely after a crash** | Continues automatically after a reboot (with a safety cap so it never loops endlessly). |
| **Clear BIOS list at the end** | Shows every finished value side by side — copy it or save it as a simple HTML page. |
| **Works at your pace** | Start with **Express** for a quick check, then confirm with **Fast**, **Balanced**, or **Thorough**. |
| **English & German, light & dark** | Built for beginners first, with optional advanced controls tucked out of the way. |

## What you need

- **Windows 10 or 11** (64-bit)
- **AMD Ryzen** with Curve Optimizer (**Zen 3, Zen 4, or Zen 5** desktop, including X3D)

---

<details>
<summary><b>Supported CPU families &amp; verification status</b></summary>

| Family | Status |
|---|---|
| Zen 3 desktop (Ryzen 5000) | Developed and checked on a Ryzen 7 5800X3D |
| Zen 4 desktop (Raphael) | Unchecked in code (mandatory self-test); in tester use (real failures caught on Ryzen 9 7950X3D) |
| Zen 5 desktop (Granite Ridge) | Unchecked in code (mandatory self-test) |
| APUs / HEDT / Server (Cezanne, Rembrandt, Phoenix, Milan, Chagall, Strix, etc.) | Read-only until mailbox IDs and fuse maps are verified on hardware |

On unverified families, CoreCurve runs a mandatory read-back self-test on each core before changing any value.

</details>

<details>
<summary><b>Driver, SmartScreen &amp; anti-cheat details</b></summary>

- **Not code-signed yet:** Windows SmartScreen or Defender may show a warning. Every release includes `SHA256SUMS.txt`; run `corecurve verify` or `corecurve version` to check your download.
- **Hardware driver:** CoreCurve uses [PawnIO](https://pawnio.eu/) (signed, open source, LGPL-2.1 modules). It loads on demand and stays loaded until the next restart.
- **Anti-cheat:** Not systematically audited across all anti-cheat vendors. No compatibility guarantee is made; see [safety and compatibility](rust/README.md).
- **Privacy &amp; reports:** To report a Zen 4 / Zen 5 result or bug, run `corecurve report` (or `corecurve diag --anon`) and attach the file to an [issue](../../issues). Webhook tokens and Windows user profile paths are redacted automatically.
- **Helper security:** The elevated helper (`corecurve helper`) runs **read-only by default**; mutating commands require `--token <token>` or `--allow-control`.

</details>

<details>
<summary><b>Build from source, CLI &amp; MCP agents</b></summary>

```bash
git clone https://github.com/BrightRaider/CoreCurve
cd CoreCurve/rust
cargo build --release
```

- **Single binary, two faces:** Running `corecurve.exe` without arguments opens the GUI; passing a subcommand runs the CLI (`diag`, `status`, `selftest`, `run`, `tune`, `auto`, `plan`, `helper`, `report`, `import`, `mcp`, `licenses`, and more).
- **AI / MCP agents:** `corecurve mcp` exposes read-only tools by default. Write/control actions require manually flipping the **AGENT** switch inside the window (reset to off on every start).
- **Architecture &amp; docs:** Full command reference in [`rust/README.md`](rust/README.md), design decisions in [`docs/rust/adr`](docs/rust/adr/README.md) (German), full technical changelog in [`docs/rust/CHANGELOG.md`](docs/rust/CHANGELOG.md).

</details>

<details>
<summary><b>Previous version (PboStudio C# 1.1.3)</b></summary>

CoreCurve began as the .NET app **PboStudio**. **1.1.3** is the final C# release and receives no further updates; existing profiles and learned values can be imported with `corecurve import`. The legacy source remains in `src/`, alongside its [manual](docs/USER_MANUAL.md), [Handbuch](docs/BENUTZER_HANDBUCH.md), and [changelog](CHANGELOG.md).

</details>

<details>
<summary><b>License &amp; third-party credits</b></summary>

Licensed under **GPL-3.0**. Builds on register addresses and message numbers from [ZenStates-Core](https://github.com/irusanov/ZenStates-Core) (GPL-3.0) and unchanged [PawnIO](https://github.com/namazso/PawnIO.Modules) modules (LGPL-2.1). Full embedded licenses are in [`rust/THIRD-PARTY.txt`](rust/THIRD-PARTY.txt) and via `corecurve licenses`.

[Prime95](https://www.mersenne.org/) and [y-cruncher](http://www.numberworld.org/y-cruncher/) belong to their respective authors and are downloaded from their official sites with SHA-256 verification.

</details>
