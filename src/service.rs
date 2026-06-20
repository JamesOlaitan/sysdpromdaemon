use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::log;

#[derive(Debug, Clone)]
pub struct ServiceStatus {
    pub name: String,
    pub active: bool,
    pub check_count: u64,
}

impl ServiceStatus {
    pub fn new(name: String) -> ServiceStatus {
        ServiceStatus {
            name,
            active: false,
            check_count: 0,
        }
    }
}

/// State shared between the poll loop (writer) and the HTTP server (reader).
pub type SharedStatuses = Arc<Mutex<Vec<ServiceStatus>>>;

/// Locks the shared state, recovering the inner data if a previous holder
/// panicked. We always leave the Vec consistent, so a poisoned lock is safe to
/// keep using, and far better than crashing every reader and writer.
pub fn lock(statuses: &SharedStatuses) -> MutexGuard<'_, Vec<ServiceStatus>> {
    statuses
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// True when `systemctl is-active --quiet <name>` exits 0. Anything else (the
/// service being down, systemctl missing, the call failing) reads as not active,
/// so the daemon keeps reporting instead of crashing.
pub fn check_service(name: &str) -> bool {
    Command::new("systemctl")
        .args(["is-active", "--quiet", name])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Polls every service on `interval` until `shutdown` is set, updating shared
/// state and logging each change. Runs one poll immediately on startup.
pub fn run_poll_loop(statuses: SharedStatuses, interval: Duration, shutdown: Arc<AtomicBool>) {
    while !shutdown.load(Ordering::Relaxed) {
        poll_once(&statuses);
        sleep_interruptible(interval, &shutdown);
    }
}

fn poll_once(statuses: &SharedStatuses) {
    // Snapshot the names, then run the systemctl subprocesses without holding
    // the lock. They can be slow, and /metrics readers shouldn't wait on them.
    let names: Vec<String> = {
        let guard = lock(statuses);
        guard.iter().map(|status| status.name.clone()).collect()
    };
    let observed: Vec<bool> = names.iter().map(|name| check_service(name)).collect();

    let mut guard = lock(statuses);
    for (status, now_active) in guard.iter_mut().zip(observed) {
        if status.check_count == 0 {
            log::event(
                "info",
                &format!(
                    "event=initial service={} state={}",
                    status.name,
                    log::state(now_active),
                ),
            );
        } else if now_active != status.active {
            log::event(
                "info",
                &format!(
                    "event=status_change service={} old_state={} new_state={}",
                    status.name,
                    log::state(status.active),
                    log::state(now_active),
                ),
            );
        }
        status.active = now_active;
        status.check_count += 1;
    }
}

/// Sleeps up to `total`, waking every 200ms to notice a shutdown request so
/// SIGTERM doesn't have to wait out a full poll interval.
fn sleep_interruptible(total: Duration, shutdown: &AtomicBool) {
    let step = Duration::from_millis(200);
    let mut slept = Duration::ZERO;
    while slept < total && !shutdown.load(Ordering::Relaxed) {
        let nap = (total - slept).min(step);
        thread::sleep(nap);
        slept += nap;
    }
}
