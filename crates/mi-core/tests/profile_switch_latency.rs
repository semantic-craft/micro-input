use mi_core::{OwnershipBannerState, WorkbenchStore};
use mi_test_support::{thread_cpu, Latency};
use std::time::Duration;
use tempfile::TempDir;

#[test]
fn switching_across_all_canonical_profiles_stays_under_two_milliseconds_with_zero_banner_flashes() {
    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();

    let profile_ids: Vec<String> = store
        .sidebar_rows()
        .iter()
        .map(|row| row.profile_id.clone())
        .collect();
    assert_eq!(profile_ids.len(), 6);

    let per_switch_ceiling = if std::env::var_os("CI").is_some() {
        Duration::from_millis(15)
    } else {
        Duration::from_millis(2)
    };
    store.select_and_activate_profile(&profile_ids[0]).unwrap();

    let rounds = 7;
    let expected_switches = rounds * profile_ids.len();
    let mut samples_us: Vec<u128> = Vec::with_capacity(expected_switches);
    let mut wall_us = Vec::with_capacity(expected_switches);
    let mut completed_switches = 0usize;
    let mut error_count = 0usize;

    for _round in 0..rounds {
        for pid in &profile_ids {
            let started = Latency::start();
            let cpu_start = thread_cpu();
            match store.select_and_activate_profile(pid) {
                Ok(()) => completed_switches += 1,
                Err(_) => error_count += 1,
            }
            let elapsed = thread_cpu() - cpu_start;
            let wall = started.elapsed();
            samples_us.push(elapsed.as_micros());
            wall_us.push(wall.as_micros());
            assert!(
                wall < per_switch_ceiling,
                "profile switch took {wall:?} (CPU {elapsed:?}), exceeding {per_switch_ceiling:?} budget"
            );
            assert!(
                store.last_switch_duration() < per_switch_ceiling,
                "recorded switch duration {:?} exceeded {per_switch_ceiling:?} budget",
                store.last_switch_duration()
            );
            assert!(
                store.last_switch_duration() <= wall
                    && store.last_switch_duration() > Duration::ZERO,
                "recorded switch duration {:?} outside measured wall time {wall:?}",
                store.last_switch_duration()
            );
            assert_eq!(store.selected_profile_id(), Some(pid.as_str()));
            assert_eq!(
                store.active_host_profile_id().as_deref(),
                Some(pid.as_str())
            );
            assert!(
                !matches!(
                    store.projection().header.banner,
                    OwnershipBannerState::Caution { .. }
                ),
                "switching profiles must never flash a caution banner"
            );
        }
    }

    samples_us.sort_unstable();
    wall_us.sort_unstable();
    let wall_median_us = wall_us[wall_us.len() / 2];
    assert!(
        wall_median_us < 2000,
        "wall median {wall_median_us}us exceeded 2ms"
    );
    let median_us = samples_us[samples_us.len() / 2];
    let min_us = samples_us[0];
    let max_us = *samples_us.last().unwrap();
    println!(
        "BENCHMARK_PROFILE_SWITCH rounds={rounds} switches={completed_switches} errors={error_count} clock=thread_cpu median_us={median_us} wall_median_us={wall_median_us} range_us={min_us}..={max_us} banner_flashes={}",
        store.banner_flash_count()
    );

    assert_eq!(error_count, 0);
    assert_eq!(completed_switches, expected_switches);
    assert!(
        median_us < 2_000,
        "median profile switch {median_us}us exceeded 2000us budget"
    );
    assert_eq!(store.banner_flash_count(), 0);
}
