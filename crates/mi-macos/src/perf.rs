//! Process-wide relaxed counters. Only explicit snapshots sample the kernel.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

macro_rules! perf_counters {
    ($($field:ident, $inc:ident, $add:ident;)*) => {
        /// The live bank uses atomic cells, while the wire format owns plain values.
        #[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct PerfCounters<T = u64> {
            $(pub $field: T,)*
        }

        pub type PerfCounterSnapshot = PerfCounters<u64>;

        static COUNTERS: PerfCounters<AtomicU64> = PerfCounters {
            $($field: AtomicU64::new(0),)*
        };

        impl PerfCounterSnapshot {
            pub fn saturating_delta_since(&self, earlier: &Self) -> Self {
                Self { $($field: self.$field.saturating_sub(earlier.$field),)* }
            }
        }

        pub fn snapshot_counters() -> PerfCounterSnapshot {
            PerfCounterSnapshot { $($field: COUNTERS.$field.load(Ordering::Relaxed),)* }
        }

        $(
            #[inline]
            pub fn $inc() { $add(1); }

            #[inline]
            pub fn $add(n: u64) {
                COUNTERS.$field.fetch_add(n, Ordering::Relaxed);
            }
        )*
    };
}

perf_counters! {
    codex_db_opens, inc_codex_db_opens, add_codex_db_opens;
    codex_stamp_file_reads, inc_codex_stamp_file_reads, add_codex_stamp_file_reads;
    codex_priority_scans, inc_codex_priority_scans, add_codex_priority_scans;
    codex_ax_crawls, inc_codex_ax_crawls, add_codex_ax_crawls;
    ag_http_requests, inc_ag_http_requests, add_ag_http_requests;
    ag_ax_crawls, inc_ag_ax_crawls, add_ag_ax_crawls;
    ag_keepalive_emits, inc_ag_keepalive_emits, add_ag_keepalive_emits;
    keymap_joystick_parses, inc_keymap_joystick_parses, add_keymap_joystick_parses;
    six_layer_plan_compiles, inc_six_layer_plan_compiles, add_six_layer_plan_compiles;
    lighting_reconcile_hashes, inc_lighting_reconcile_hashes, add_lighting_reconcile_hashes;
    ffi_projection_serializes, inc_ffi_projection_serializes, add_ffi_projection_serializes;
    main_wake_signals, inc_main_wake_signals, add_main_wake_signals;
    ax_trust_checks, inc_ax_trust_checks, add_ax_trust_checks;
    store_polls, inc_store_polls, add_store_polls;
    store_commits, inc_store_commits, add_store_commits;
    poller_ticks, inc_poller_ticks, add_poller_ticks;
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProcessTaskInfoSnapshot {
    pub user_time_ns: u64,
    pub system_time_ns: u64,
    pub resident_bytes: u64,
    pub virtual_bytes: u64,
    pub faults: u64,
    pub pageins: u64,
    pub cow_faults: u64,
    pub messages_sent: u64,
    pub messages_received: u64,
    pub syscalls_mach: u64,
    pub syscalls_unix: u64,
    pub csw: u64,
    pub thread_num: u64,
    pub num_running: u64,
}

pub fn current_process_task_info() -> Option<ProcessTaskInfoSnapshot> {
    process_task_info(std::process::id() as i32)
}

#[cfg(not(target_os = "macos"))]
pub fn process_task_info(_pid: i32) -> Option<ProcessTaskInfoSnapshot> {
    None
}

#[cfg(target_os = "macos")]
pub fn process_task_info(pid: i32) -> Option<ProcessTaskInfoSnapshot> {
    use std::mem::{size_of, MaybeUninit};
    use std::sync::OnceLock;

    static TIMEBASE: OnceLock<Option<(u32, u32)>> = OnceLock::new();
    // libc deprecates the Mach bindings in favor of a separate crate.
    #[allow(deprecated)]
    let &(numer, denom) = TIMEBASE
        .get_or_init(|| {
            let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
            // SAFETY: info is a writable timebase struct for the duration of the call.
            let status = unsafe { libc::mach_timebase_info(&mut info) };
            (status == 0 && info.denom != 0 && info.numer != 0).then_some((info.numer, info.denom))
        })
        .as_ref()?;
    let nanos = |ticks: u64| u64::try_from(ticks as u128 * numer as u128 / denom as u128).ok();
    let mut raw = MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: the buffer matches PROC_PIDTASKINFO and is read only after a full write.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTASKINFO,
            0,
            raw.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: proc_pidinfo returned the full struct.
    let task = unsafe { raw.assume_init() };
    // Cumulative kernel counters are 32-bit bit patterns in signed ABI fields.
    Some(ProcessTaskInfoSnapshot {
        user_time_ns: nanos(task.pti_total_user)?,
        system_time_ns: nanos(task.pti_total_system)?,
        resident_bytes: task.pti_resident_size,
        virtual_bytes: task.pti_virtual_size,
        faults: task.pti_faults as u32 as u64,
        pageins: task.pti_pageins as u32 as u64,
        cow_faults: task.pti_cow_faults as u32 as u64,
        messages_sent: task.pti_messages_sent as u32 as u64,
        messages_received: task.pti_messages_received as u32 as u64,
        syscalls_mach: task.pti_syscalls_mach as u32 as u64,
        syscalls_unix: task.pti_syscalls_unix as u32 as u64,
        csw: task.pti_csw as u32 as u64,
        thread_num: task.pti_threadnum.max(0) as u64,
        num_running: task.pti_numrunning.max(0) as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_delta_counts_batches_and_saturates_on_reset() {
        let start = snapshot_counters();
        inc_codex_db_opens();
        add_codex_db_opens(3);
        let end = snapshot_counters();
        assert_eq!(end.saturating_delta_since(&start).codex_db_opens, 4);
        assert_eq!(start.saturating_delta_since(&end).codex_db_opens, 0);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn live_task_info_is_available() {
        let task = current_process_task_info().unwrap();
        assert!(task.resident_bytes > 0 && task.virtual_bytes >= task.resident_bytes);
        assert!(task.thread_num > 0);
        assert!(task.user_time_ns + task.system_time_ns > 0);
        assert!(process_task_info(-1).is_none());
    }
}
