use sniffer_core::vault::DataVault;
use sniffer_pkg::error::PackageError;
use std::sync::{
    Arc, Condvar, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use std::thread;
use std::time::Duration;

/// Waits for `dur` or returns `true` immediately when shutdown is signaled.
fn wait_or_stop(stop_signal: &(Mutex<bool>, Condvar), running: &AtomicBool, dur: Duration) -> bool {
    let (lock, cvar) = stop_signal;
    let guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let (guard, _) = cvar
        .wait_timeout_while(guard, dur, |stopped| {
            !*stopped && running.load(Ordering::Relaxed)
        })
        .unwrap_or_else(PoisonError::into_inner);
    *guard || !running.load(Ordering::Relaxed)
}

pub fn spawn_worker_thread(
    running: Arc<AtomicBool>,
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    poll_ms: Arc<AtomicU64>,
    cpu_bits: Arc<AtomicU32>,
    mem_bits: Arc<AtomicU32>,
    vault: Arc<DataVault>,
) -> Result<thread::JoinHandle<()>, PackageError> {
    let mut sys = sysinfo::System::new()
        .map_err(|e| PackageError::Init(format!("Failed to initialize sysinfo System: {e}")))?;

    thread::Builder::new()
        .name("sniffer-perf-monitor".into())
        .spawn(move || {
            // Warm-up: first refresh establishes the CPU baseline.
            sys.refresh_cpu_usage();
            if wait_or_stop(&stop_signal, &running, Duration::from_millis(200)) {
                return;
            }

            while running.load(Ordering::Relaxed) {
                sys.refresh_cpu_usage();
                sys.refresh_memory();

                let cpu = sys.global_cpu_usage();
                let mem_mb = sys.used_memory() as f32 / (1024.0 * 1024.0);

                cpu_bits.store(cpu.to_bits(), Ordering::Relaxed);
                mem_bits.store(mem_mb.to_bits(), Ordering::Relaxed);

                let _ = vault.set(
                    "pkg.perf.cpu_usage",
                    &format!("{cpu:.1}"),
                    "com.sniffer.perf",
                );
                let _ = vault.set(
                    "pkg.perf.mem_mb",
                    &format!("{mem_mb:.0}"),
                    "com.sniffer.perf",
                );

                let interval = poll_ms.load(Ordering::Relaxed);
                if wait_or_stop(&stop_signal, &running, Duration::from_millis(interval)) {
                    break;
                }
            }
        })
        .map_err(|e| PackageError::Init(e.to_string()))
}
