# CoreCurve 1.0.1

**Small reliability & security update for the background helper.**

## What's new (the short version)

- **No more dropped helper replies.** The background helper now finishes sending every reply cleanly before closing the connection.
- **Stronger protection against fake helpers.** CoreCurve limits what the other side of the local helper pipe is allowed to do with your Windows identity, even when run as administrator.
- **Multiple windows can follow one run.** External companion modules can now read log lines without stealing them from the CoreCurve window.

## How to update

Download **`corecurve.exe`** from the assets below and replace your previous copy in its folder. Your saved values and settings stay intact.

> **Good to know:** `corecurve.exe` is not code-signed yet, so SmartScreen may warn; verify its SHA-256 against `SHA256SUMS.txt`. All earlier releases (including `corecurve-v1.0.0`) remain untouched.

---

<details>
<summary><b>Technical details &amp; bundled files</b></summary>

- **`pbo-os::pipe`:** calls `FlushFileBuffers` before `DisconnectNamedPipe` (both busy and normal reply paths) and opens client pipe handles with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`. Added a repeated 32 KiB reply test.
- **`pbo::helper` &amp; `pbo::helperlink`:** added sequence-number tracking (`first_seq`), `slice_events` capped at 48 KiB per reply (well within the 64 KiB pipe limit), optional `"since"` parameter on `events` (non-destructive read, always returning `"next"`; omitting `"since"` retains draining compatibility), and bounded multi-batch final drain in `Link::bridge`.

### Bundled files
- `corecurve.exe` — Windows x64 single binary (GUI + CLI)
- `SHA256SUMS.txt` — SHA-256 checksum for `corecurve.exe`
- `guide.md` / `anleitung.md` — English & German user guides
- `CHANGELOG.md` — complete technical changelog
- `LICENSE` / `THIRD-PARTY.txt` — GPL-3.0 and embedded dependency licenses

Full technical history: [`docs/rust/CHANGELOG.md`](CHANGELOG.md).

</details>
