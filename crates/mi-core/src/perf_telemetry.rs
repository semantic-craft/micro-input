//! On-demand diagnostics. The store retains its opening sample so reads never reset a window.
use mi_macos::perf::{
    current_process_task_info, snapshot_counters, PerfCounterSnapshot, ProcessTaskInfoSnapshot,
};
use serde::{Deserialize, Serialize};
use std::time::Instant;

pub(crate) struct PerfTelemetryBaseline {
    opened: Instant,
    task: Option<ProcessTaskInfoSnapshot>,
    counters: PerfCounterSnapshot,
}

impl PerfTelemetryBaseline {
    pub(crate) fn new(opened: Instant) -> Self {
        Self {
            opened,
            task: current_process_task_info(),
            counters: snapshot_counters(),
        }
    }

    pub(crate) fn report(&self) -> RuntimePerfReport {
        let task = current_process_task_info();
        let elapsed = self.opened.elapsed().as_secs_f64();
        compute_runtime_perf_report(
            std::process::id(),
            elapsed,
            elapsed,
            self.task,
            task,
            self.counters,
            snapshot_counters(),
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RuntimePerfReport {
    pub pid: u32,
    pub uptime_secs: f64,
    pub window_secs: f64,
    pub task_info: Option<ProcessTaskInfoSnapshot>,
    pub counters: PerfCounterSnapshot,
    pub rates: RuntimePerfRates,
    pub perf_health: PerfHealth,
    pub top_culprit: Option<String>,
    pub perf_anomalies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfHealth {
    Ok,
    Degraded,
    Critical,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RuntimePerfRates {
    pub cpu_percent: f64,
    pub mach_syscalls_per_sec: f64,
    pub unix_syscalls_per_sec: f64,
    pub faults_per_sec: f64,
    pub csw_per_sec: f64,
    pub mach_msg_sent_per_sec: f64,
    pub rss_mb: f64,
    pub threads: u64,
    pub codex_db_opens_per_sec: f64,
    pub codex_stamp_file_reads_per_sec: f64,
    pub codex_priority_scans_per_sec: f64,
    pub codex_ax_crawls_per_sec: f64,
    pub ag_http_requests_per_sec: f64,
    pub ag_ax_crawls_per_sec: f64,
    pub ag_keepalive_emits_per_sec: f64,
    pub keymap_joystick_parses_per_sec: f64,
    pub six_layer_plan_compiles_per_sec: f64,
    pub lighting_reconcile_hashes_per_sec: f64,
    pub ffi_projection_serializes_per_sec: f64,
    pub store_polls_per_sec: f64,
    pub store_commits_per_sec: f64,
    pub poller_ticks_per_sec: f64,
}

fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

pub fn compute_runtime_perf_report(
    pid: u32,
    uptime_secs: f64,
    window_secs: f64,
    start_task: Option<ProcessTaskInfoSnapshot>,
    end_task: Option<ProcessTaskInfoSnapshot>,
    start_counters: PerfCounterSnapshot,
    end_counters: PerfCounterSnapshot,
) -> RuntimePerfReport {
    let uptime_secs = finite_or_zero(uptime_secs).max(0.0);
    let window_secs = finite_or_zero(window_secs).max(0.0);
    let rate = |n: u64| {
        if window_secs > 0.0 {
            finite_or_zero(n as f64 / window_secs)
        } else {
            0.0
        }
    };
    let delta = end_counters.saturating_delta_since(&start_counters);
    let mut rates = RuntimePerfRates {
        codex_db_opens_per_sec: rate(delta.codex_db_opens),
        codex_stamp_file_reads_per_sec: rate(delta.codex_stamp_file_reads),
        codex_priority_scans_per_sec: rate(delta.codex_priority_scans),
        codex_ax_crawls_per_sec: rate(delta.codex_ax_crawls),
        ag_http_requests_per_sec: rate(delta.ag_http_requests),
        ag_ax_crawls_per_sec: rate(delta.ag_ax_crawls),
        ag_keepalive_emits_per_sec: rate(delta.ag_keepalive_emits),
        keymap_joystick_parses_per_sec: rate(delta.keymap_joystick_parses),
        six_layer_plan_compiles_per_sec: rate(delta.six_layer_plan_compiles),
        lighting_reconcile_hashes_per_sec: rate(delta.lighting_reconcile_hashes),
        ffi_projection_serializes_per_sec: rate(delta.ffi_projection_serializes),
        store_polls_per_sec: rate(delta.store_polls),
        store_commits_per_sec: rate(delta.store_commits),
        poller_ticks_per_sec: rate(delta.poller_ticks),
        ..Default::default()
    };
    if let Some(end) = end_task {
        rates.rss_mb = finite_or_zero(end.resident_bytes as f64 / 1_048_576.0);
        rates.threads = end.thread_num;
        if let Some(start) = start_task {
            let diff = |a: u64, b: u64| rate(a.saturating_sub(b));
            rates.cpu_percent = finite_or_zero(
                (diff(end.user_time_ns, start.user_time_ns)
                    + diff(end.system_time_ns, start.system_time_ns))
                    / 10_000_000.0,
            );
            rates.mach_syscalls_per_sec = diff(end.syscalls_mach, start.syscalls_mach);
            rates.unix_syscalls_per_sec = diff(end.syscalls_unix, start.syscalls_unix);
            rates.faults_per_sec = diff(end.faults, start.faults);
            rates.csw_per_sec = diff(end.csw, start.csw);
            rates.mach_msg_sent_per_sec = diff(end.messages_sent, start.messages_sent);
        }
    }
    let (perf_health, top_culprit, perf_anomalies) = classify(&rates);
    RuntimePerfReport {
        pid,
        uptime_secs,
        window_secs,
        task_info: end_task,
        counters: end_counters,
        rates,
        perf_health,
        top_culprit,
        perf_anomalies,
    }
}

// Heuristic sustained budgets. Compare multiples of budget across unlike metrics.
// OS pressure affects severity but cannot by itself identify a subsystem.
fn classify(r: &RuntimePerfRates) -> (PerfHealth, Option<String>, Vec<String>) {
    let mut anomalies = Vec::new();
    let mut peak = 0.0_f64;
    let mut top = None;
    let mut top_ratio = 0.0;
    macro_rules! budget {
        ($metric:ident, $limit:expr, $source:expr) => {
            (stringify!($metric), r.$metric / $limit, $source)
        };
    }
    for (metric, ratio, subsystem) in [
        budget!(cpu_percent, 10.0, None),
        budget!(mach_syscalls_per_sec, 5000.0, None),
        budget!(unix_syscalls_per_sec, 5000.0, None),
        budget!(faults_per_sec, 1000.0, None),
        budget!(csw_per_sec, 500.0, None),
        budget!(mach_msg_sent_per_sec, 1000.0, None),
        budget!(codex_db_opens_per_sec, 2.0, Some("codex_sqlite")),
        budget!(codex_stamp_file_reads_per_sec, 10.0, Some("codex_stamp")),
        budget!(codex_priority_scans_per_sec, 2.0, Some("codex_priority")),
        budget!(codex_ax_crawls_per_sec, 1.0, Some("codex_ax")),
        budget!(ag_http_requests_per_sec, 5.0, Some("antigravity_http")),
        budget!(ag_ax_crawls_per_sec, 1.0, Some("antigravity_ax")),
        budget!(
            ag_keepalive_emits_per_sec,
            2.0,
            Some("antigravity_keepalive")
        ),
        budget!(keymap_joystick_parses_per_sec, 10.0, Some("keymap_parse")),
        budget!(
            six_layer_plan_compiles_per_sec,
            5.0,
            Some("six_layer_compile")
        ),
        budget!(
            lighting_reconcile_hashes_per_sec,
            30.0,
            Some("lighting_reconcile")
        ),
        budget!(
            ffi_projection_serializes_per_sec,
            30.0,
            Some("ffi_projection")
        ),
        budget!(store_polls_per_sec, 60.0, Some("store_poll")),
        budget!(store_commits_per_sec, 30.0, Some("store_commit")),
        budget!(poller_ticks_per_sec, 30.0, Some("poller")),
    ] {
        if !ratio.is_finite() || ratio <= 1.0 {
            continue;
        }
        anomalies.push(metric.to_owned());
        peak = peak.max(ratio);
        if subsystem.is_some() && ratio > top_ratio {
            top = subsystem;
            top_ratio = ratio;
        } else if ratio == top_ratio && subsystem.is_some() && subsystem != top {
            top = None;
        }
    }
    if anomalies.is_empty() {
        return (PerfHealth::Ok, None, anomalies);
    }
    let health = if peak >= 5.0 {
        PerfHealth::Critical
    } else {
        PerfHealth::Degraded
    };
    (health, Some(top.unwrap_or("unknown").to_owned()), anomalies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_use_deltas_but_expose_cumulative_samples() {
        let start = ProcessTaskInfoSnapshot {
            user_time_ns: 800_000_000,
            csw: 24,
            ..Default::default()
        };
        let end = ProcessTaskInfoSnapshot {
            user_time_ns: 810_000_000,
            system_time_ns: 10_000_000,
            csw: 28,
            resident_bytes: 2 << 20,
            thread_num: 3,
            ..Default::default()
        };
        let counters = PerfCounterSnapshot {
            codex_db_opens: 200,
            ..Default::default()
        };
        let report =
            compute_runtime_perf_report(1, 100., 2., Some(start), Some(end), counters, counters);
        assert_eq!(report.task_info, Some(end));
        assert_eq!(report.counters, counters);
        assert_eq!(report.rates.cpu_percent, 1.);
        assert_eq!(report.rates.csw_per_sec, 2.);
        assert_eq!(report.rates.rss_mb, 2.);
        assert_eq!(report.rates.threads, 3);
        assert_eq!(report.perf_health, PerfHealth::Ok);
        assert!(report.top_culprit.is_none() && report.perf_anomalies.is_empty());
    }

    #[test]
    fn health_ranks_subsystems_by_budget_and_handles_missing_samples() {
        let mut counters = PerfCounterSnapshot {
            codex_db_opens: 30,
            ..Default::default()
        };
        let report =
            |c| compute_runtime_perf_report(1, 10., 10., None, None, Default::default(), c);
        let degraded = report(counters);
        assert_eq!(degraded.rates.codex_db_opens_per_sec, 3.);
        assert_eq!(degraded.perf_health, PerfHealth::Degraded);
        assert_eq!(degraded.top_culprit.as_deref(), Some("codex_sqlite"));
        counters.ag_ax_crawls = 100;
        counters.store_commits = 400;
        let critical = report(counters);
        assert_eq!(critical.perf_health, PerfHealth::Critical);
        assert_eq!(critical.top_culprit.as_deref(), Some("antigravity_ax"));
        assert!(critical.perf_anomalies.len() >= 2);
    }

    #[test]
    fn os_only_pressure_is_unknown_and_empty_window_is_safe() {
        let end = ProcessTaskInfoSnapshot {
            syscalls_mach: 200_000,
            ..Default::default()
        };
        let report = |secs| {
            compute_runtime_perf_report(
                1,
                2.,
                secs,
                Some(Default::default()),
                Some(end),
                Default::default(),
                Default::default(),
            )
        };
        let busy = report(2.);
        assert_eq!(busy.perf_health, PerfHealth::Critical);
        assert_eq!(busy.top_culprit.as_deref(), Some("unknown"));
        assert_eq!(report(0.).rates.mach_syscalls_per_sec, 0.);
    }

    #[test]
    fn non_finite_inputs_sanitize_to_zero_and_roundtrip_json() {
        let end_task = ProcessTaskInfoSnapshot {
            user_time_ns: u64::MAX,
            syscalls_mach: u64::MAX,
            ..Default::default()
        };
        let end_counters = PerfCounterSnapshot {
            ag_http_requests: u64::MAX,
            ..Default::default()
        };
        for (uptime, window) in [
            (f64::NAN, f64::NAN),
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NEG_INFINITY),
            (10.0, 1e-320),
        ] {
            let report = compute_runtime_perf_report(
                1,
                uptime,
                window,
                Some(Default::default()),
                Some(end_task),
                Default::default(),
                end_counters,
            );
            assert!(report.uptime_secs.is_finite());
            assert!(report.window_secs.is_finite());
            assert!(report.rates.cpu_percent.is_finite());
            assert!(report.rates.ag_http_requests_per_sec.is_finite());
            let json = serde_json::to_string(&report).unwrap();
            let decoded: RuntimePerfReport = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.uptime_secs, report.uptime_secs);
            assert_eq!(decoded.window_secs, report.window_secs);
            assert_eq!(
                decoded.rates.ag_http_requests_per_sec,
                report.rates.ag_http_requests_per_sec
            );
        }
    }
}
