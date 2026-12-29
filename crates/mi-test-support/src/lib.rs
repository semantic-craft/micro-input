//! Time fixtures for tests that accept absolute std instants, and real performance probes.
use std::time::{Duration, Instant};

/// A fixed reference for relative timestamps. Time only advances by explicit offsets.
pub fn epoch() -> Instant {
    thread_local! { static ORIGIN: Instant = Instant::now(); }
    ORIGIN.with(|origin| *origin)
}

/// Elapsed wall time is the contract for end-to-end latency and OS timeout tests.
pub struct Latency(Instant);

impl Latency {
    pub fn start() -> Self {
        Self(Instant::now())
    }

    pub fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }
}

/// CPU charged to this thread, excluding time descheduled by other processes.
pub fn thread_cpu() -> Duration {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts is a writable timespec and the clock belongs to the calling thread.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    assert_eq!(rc, 0, "thread clock: {}", std::io::Error::last_os_error());
    Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
}

/// Latch a callback even when it arrives between the condition check and the wait.
/// The timeout bounds a broken test, never indicates success.
pub struct Wake(std::sync::mpsc::Receiver<()>);
impl Wake {
    pub fn register(install: impl FnOnce(std::sync::Arc<dyn Fn() + Send + Sync>)) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        install(std::sync::Arc::new(move || {
            let _ = tx.try_send(());
        }));
        Self(rx)
    }

    #[track_caller]
    pub fn until(&self, timeout: Duration, mut complete: impl FnMut() -> bool) {
        let deadline = Instant::now() + timeout;
        while !complete() {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .expect("deadline exceeded");
            self.0
                .recv_timeout(remaining)
                .expect("missing completion signal");
        }
    }
}

/// Multiple observers may wait for a worker to publish state. The sequence number
/// closes the check-to-wait race without holding a lock during user code.
#[derive(Clone, Default, Debug)]
pub struct Progress(std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>);
impl Progress {
    pub fn signal(&self) {
        let (lock, cv) = &*self.0;
        *lock.lock().unwrap() += 1;
        cv.notify_all();
    }
    #[track_caller]
    pub fn until(&self, timeout: Duration, mut complete: impl FnMut() -> bool) {
        let (lock, cv) = &*self.0;
        let deadline = Instant::now() + timeout;
        loop {
            let seen = *lock.lock().unwrap();
            if complete() {
                return;
            }
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .expect("deadline exceeded");
            let (guard, result) = cv
                .wait_timeout_while(lock.lock().unwrap(), remaining, |n| *n == seen)
                .unwrap();
            drop(guard);
            assert!(!result.timed_out(), "worker did not publish expected state");
        }
    }
}
