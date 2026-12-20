//! Deterministic pinned single-core micro-benchmark and idle/wake-up integrity check.
//!
//! Used to catch silent clock stretching (throughput dropping even when reported clocks stay high)
//! and idle-to-boost wake-up arithmetic errors without needing an external stress tool.

use std::hint::black_box;
use std::time::{Duration, Instant};

use crate::pin_current_thread;

/// Fixed chunk of deterministic integer + floating-point operations.
const OPS_PER_CHUNK: u64 = 4_096;

/// Expected checksum for one `deterministic_chunk(0x9E37_79B9_7F4A_7C15)` pass.
fn deterministic_chunk(seed: u64) -> u64 {
    let mut x = seed;
    let mut f = (seed & 0xFFFF) as f64 + 1.125;
    for i in 0..OPS_PER_CHUNK {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407 ^ i);
        x ^= x.rotate_left(17);
        f = (f * 1.0000001192092896 + 0.375).sqrt();
        if (i & 63) == 0 {
            x ^= f.to_bits();
        }
    }
    black_box(x ^ f.to_bits())
}

/// Measures median deterministic throughput (ops/s) on `logical` across 3 short runs.
/// Returns `None` if pinning fails or the run is interrupted before completing a sample.
pub fn measure_core_ops(logical: usize, per_sample: Duration) -> Option<f64> {
    let _pin = pin_current_thread(logical)?;
    let mut samples = [0.0f64; 3];
    for slot in &mut samples {
        let mut ops = 0u64;
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let start = Instant::now();
        while start.elapsed() < per_sample {
            seed = deterministic_chunk(black_box(seed));
            ops += OPS_PER_CHUNK;
        }
        let secs = start.elapsed().as_secs_f64();
        if ops == 0 || secs <= 0.0 {
            return None;
        }
        *slot = ops as f64 / secs;
    }
    samples.sort_by(f64::total_cmp);
    Some(samples[1])
}

/// Exercises idle-to-boost wake-up stability on `logical`: sleeps so the core can enter C-states,
/// then wakes with a deterministic compute burst and verifies exact checksum agreement.
/// Returns `Ok(())` if every wake-up cycle matched, or `Err(reason)` on a mismatch.
pub fn idle_wake_check(
    logical: usize,
    cycles: usize,
    idle_pause: Duration,
    cancelled: impl Fn() -> bool,
) -> Result<(), String> {
    let _pin = pin_current_thread(logical)
        .ok_or_else(|| format!("could not pin idle/wake check to logical processor {logical}"))?;
    let seed = 0x9E37_79B9_7F4A_7C15u64;
    let reference = deterministic_chunk(black_box(seed));
    for cycle in 1..=cycles {
        if cancelled() {
            return Ok(());
        }
        std::thread::sleep(idle_pause);
        if cancelled() {
            return Ok(());
        }
        let mut acc = seed;
        for _ in 0..8 {
            let got = deterministic_chunk(black_box(seed));
            if got != reference {
                return Err(format!(
                    "idle/wake-up mismatch on cycle {cycle}/{cycles}: expected {reference:#x}, got {got:#x}"
                ));
            }
            acc = acc.wrapping_add(got);
        }
        black_box(acc);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_benchmark_returns_positive_ops_per_second() {
        let ops = measure_core_ops(0, Duration::from_millis(20)).unwrap();
        assert!(ops.is_finite() && ops > 1_000.0, "ops={ops}");
    }

    #[test]
    fn idle_wake_check_matches_reference_checksum() {
        assert!(idle_wake_check(0, 2, Duration::from_millis(10), || false).is_ok());
    }
}
