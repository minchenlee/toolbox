//! SIGINT, SIGTERM and SIGHUP: passed on to the running command; before it runs, they end the wait.

use std::sync::atomic::{AtomicI32, Ordering};

static CHILD: AtomicI32 = AtomicI32::new(0);
static PENDING: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(sig: libc::c_int) {
    let child = CHILD.load(Ordering::SeqCst);
    if child > 0 {
        // SAFETY: kill is async-signal-safe.
        unsafe { libc::kill(child, sig) };
    } else {
        PENDING.store(sig, Ordering::SeqCst);
    }
}

pub fn install() {
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only touches atomics and calls kill.
        unsafe { libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }
}

/// The signal that arrived while no command ran, or 0.
pub fn pending() -> i32 {
    PENDING.load(Ordering::SeqCst)
}

/// From now on signals go to `pid`; one that arrived just before is passed on now.
pub fn set_child(pid: u32) {
    CHILD.store(pid as i32, Ordering::SeqCst);
    let sig = PENDING.swap(0, Ordering::SeqCst);
    if sig != 0 {
        // SAFETY: as above.
        unsafe { libc::kill(pid as i32, sig) };
    }
}
