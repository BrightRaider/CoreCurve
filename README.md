<div align="center">

# CoreCurve

<sub><i>formerly PboStudio</i></sub>

**Cooler. Quieter. Faster — without guessing or rebooting after every try.**

CoreCurve finds the best Curve Optimizer value for every core of your AMD Ryzen CPU, checks that it stays fast and stable, and hands you a clean list to enter in your BIOS.

<p>
  <img src="https://img.shields.io/badge/CoreCurve-1.0.1-F5A623?style=for-the-badge&labelColor=1A1D24" alt="CoreCurve 1.0.1" />
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-F5A623?style=for-the-badge&labelColor=1A1D24" alt="Windows 10 or 11 64-bit" />
  <img src="https://img.shields.io/badge/AMD%20Ryzen-Zen%203%20%7C%204%20%7C%205-F5A623?style=for-the-badge&labelColor=1A1D24" alt="AMD Ryzen Zen 3, 4, 5" />
  <img src="https://img.shields.io/badge/EN%20%7C%20DE-6%20MB%20Portable-2F855A?style=for-the-badge&labelColor=1A1D24" alt="English and German, ~6 MB portable" />
  <img src="https://img.shields.io/badge/License-GPL--3.0-8A94A6?style=for-the-badge&labelColor=1A1D24" alt="GPL-3.0" />
</p>

<h3>
  <a href="../../releases/latest">Download <code>corecurve.exe</code></a>
  &nbsp;·&nbsp;
  <a href="docs/rust/guide.md">English Guide</a>
  &nbsp;·&nbsp;
  <a href="docs/rust/anleitung.md">Deutsche Anleitung</a>
  &nbsp;·&nbsp;
  <a href="docs/rust/RELEASE_NOTES.md">Release Notes</a>
</h3>

<br />

<img src="docs/assets/corecurve-ready-en.jpg" alt="CoreCurve main window showing per-core Curve Optimizer bars, live telemetry gauges, and Express/Fast/Balanced/Thorough modes" width="100%" />

<sub><i>Simulated preview with dark theme. One portable file (~6 MB) — no config files, no spreadsheets.</i></sub>

</div>

<br />

## Start in 3 easy steps

| 1 · Download | 2 · One-click setup | 3 · Press Start |
| :--- | :--- | :--- |
| Grab **`corecurve.exe`** from the [latest release](../../releases/latest) and drop it in its own folder. | Open it and click **Set everything up**. CoreCurve fetches the driver and test tools automatically. | Pick **Express** or **Fast**, press **Start**, and come back to a clear BIOS list. |

> [!IMPORTANT]
> **Heads up before you start:** Finding a CPU's real limit means stepping slightly past it, so a freeze or restart is expected — save open work first. Nothing is written to your BIOS automatically; values reset after a reboot until you enter them in your BIOS or turn on *On every Windows start*.

<br />

## Why you'll love CoreCurve

| | Benefit | Why it matters |
| :---: | :--- | :--- |
| **No reboots** | **Live tuning in Windows** | Tests every core without restarting into BIOS over and over again. |
| **Real speed** | **Catches hidden slowdowns** | Compares real throughput before and after tuning so silent *clock stretching* gets flagged. |
| **Real loads** | **Idle, wake-up & gaming bursts** | Checks sleep-to-boost wake-ups and light load swings — not just full-blast heat. |
| **Accurate** | **Blames the right core** | Isolates each core while searching and reads Windows crash logs so bad values stay blocked. |
| **Resilient** | **Safe crash recovery** | Picks up automatically after a restart, with a safety cap so it never loops endlessly. |
| **Clear end** | **Ready-to-use BIOS list** | Copy your final numbers or save them as a clean HTML page in one click. |
| **Flexible** | **Express to Overnight** | Screen quickly with **Express**, then verify with **Fast**, **Balanced**, or **Thorough**. |
| **Clean UI** | **Made for everyone** | Dark & light themes, English & German, with advanced controls tucked safely away. |

<br />

## See it in action

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/assets/corecurve-autodone-en.jpg" alt="CoreCurve finish screen showing throughput gain, core chips, and Enter in the BIOS button" width="100%" /><br />
      <b>Clear finish screen &amp; BIOS button</b><br />
      <sub>Shows throughput change, cooling hints, and one-click BIOS export.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/assets/corecurve-many-en.jpg" alt="CoreCurve 16-core Ryzen 9 7950X layout with per-CCD preferred cores" width="100%" /><br />
      <b>Scales cleanly to 16-core dual-CCD CPUs</b><br />
      <sub>Keeps extra safety headroom on the best cores of <i>each</i> CCD.</sub>
    </td>
  </tr>
</table>

<br />

## Requirements

- **Windows 10 or 11** (64-bit)
- **AMD Ryzen** with Curve Optimizer (**Zen 3, Zen 4, or Zen 5** desktop, including X3D)

---

## Technical details

<details>
<summary><b>Supported CPU families &amp; verification status</b></summary>

<br />

| Family | Status |
| :--- | :--- |
| Zen 3 desktop (Ryzen 5000) | Developed and checked on a Ryzen 7 5800X3D |
| Zen 4 desktop (Raphael) | Unchecked in code (mandatory self-test); in tester use (real failures caught on Ryzen 9 7950X3D) |
| Zen 5 desktop (Granite Ridge) | Unchecked in code (mandatory self-test) |
| APUs / HEDT / Server (Cezanne, Rembrandt, Phoenix, Milan, Chagall, Strix, etc.) | Read-only until mailbox IDs and fuse maps are verified on hardware |

On unverified families, CoreCurve runs a mandatory read-back self-test on each core before changing any value.

</details>

<details>
<summary><b>Driver, SmartScreen &amp; anti-cheat details</b></summary>

<br />

- **Not code-signed yet:** Windows SmartScreen or Defender may show a warning. Every release includes `SHA256SUMS.txt`; run `corecurve verify` or `corecurve version` to check your download.
- **Hardware driver:** CoreCurve uses [PawnIO](https://pawnio.eu/) (signed, open source, LGPL-2.1 modules). It loads on demand and stays loaded until the next restart.
- **Anti-cheat:** Not systematically audited across all anti-cheat vendors. No compatibility guarantee is made; see [safety and compatibility](rust/README.md).
- **Privacy &amp; reports:** To report a Zen 4 / Zen 5 result or bug, run `corecurve report` (or `corecurve diag --anon`) and attach the file to an [issue](../../issues). Webhook tokens and Windows user profile paths are redacted automatically.
- **Helper security:** The elevated helper (`corecurve helper`) runs **read-only by default**; mutating commands require `--token <token>` or `--allow-control`.

</details>

<details>
<summary><b>Build from source, CLI &amp; MCP agents</b></summary>

<br />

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

<br />

CoreCurve began as the .NET app **PboStudio**. **1.1.3** is the final C# release and receives no further updates; existing profiles and learned values can be imported with `corecurve import`. The legacy source remains in `src/`, alongside its [manual](docs/USER_MANUAL.md), [Handbuch](docs/BENUTZER_HANDBUCH.md), and [changelog](CHANGELOG.md).

</details>

<details>
<summary><b>License &amp; third-party credits</b></summary>

<br />

Licensed under **GPL-3.0**. Builds on register addresses and message numbers from [ZenStates-Core](https://github.com/irusanov/ZenStates-Core) (GPL-3.0) and unchanged [PawnIO](https://github.com/namazso/PawnIO.Modules) modules (LGPL-2.1). Full embedded licenses are in [`rust/THIRD-PARTY.txt`](rust/THIRD-PARTY.txt) and via `corecurve licenses`.

[Prime95](https://www.mersenne.org/) and [y-cruncher](http://www.numberworld.org/y-cruncher/) belong to their respective authors and are downloaded from their official sites with SHA-256 verification.

</details>
