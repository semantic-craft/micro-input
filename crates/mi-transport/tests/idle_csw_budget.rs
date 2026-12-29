#![cfg(target_os = "macos")]

use mi_transport::{
    ActivationPayload, EventDrivenMacLinkHarness, HidTransport, MacTransport, UserCommandReceiver,
};
use std::{os::unix::net::UnixDatagram, sync::Arc, thread, time::Duration};

const PROC_PIDTASKINFO: i32 = 4;

#[repr(C)]
#[derive(Default)]
struct ProcTaskInfo {
    pti_virtual_size: u64,
    pti_resident_size: u64,
    pti_total_user: u64,
    pti_total_system: u64,
    pti_threads_user: u64,
    pti_threads_system: u64,
    pti_policy: i32,
    pti_faults: i32,
    pti_pageins: i32,
    pti_cow_faults: i32,
    pti_messages_sent: i32,
    pti_messages_received: i32,
    pti_syscalls_mach: i32,
    pti_syscalls_unix: i32,
    pti_csw: i32,
    pti_threadnum: i32,
    pti_numrunning: i32,
    pti_priority: i32,
}

#[link(name = "proc")]
extern "C" {
    fn proc_pidinfo(
        pid: i32,
        flavor: i32,
        arg: u64,
        buffer: *mut std::ffi::c_void,
        buffersize: i32,
    ) -> i32;
}

fn sample_self_task_info() -> ProcTaskInfo {
    let mut info = ProcTaskInfo::default();
    let pid = std::process::id() as i32;
    let expected = std::mem::size_of::<ProcTaskInfo>() as i32;
    let rc = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDTASKINFO,
            0,
            (&mut info as *mut ProcTaskInfo).cast(),
            expected,
        )
    };
    assert_eq!(rc, expected, "proc_pidinfo(PROC_PIDTASKINFO) failed");
    info
}

#[test]
fn idle_transport_link_and_command_receiver_stay_within_csw_and_cpu_budget() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();

    // 1. Real event-driven MacLink awaiting an incoming HID report (previously polled
    //    at 50 Hz active / 4 Hz idle via hid_read_timeout).
    let harness = Arc::new(EventDrivenMacLinkHarness::new());
    let link = harness.link();
    let (exited, completion) = std::sync::mpsc::channel();
    let read_exit = exited.clone();
    let read_task = runtime.spawn(async move {
        let result = link.read().await;
        let _ = read_exit.send("HID read");
        result
    });

    // 2. Real armed UserCommandReceiver blocking in poll(2) + Condvar::wait (previously
    //    woke on 5s socket/condvar timeouts).
    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();
    let waiter_receiver = Arc::clone(&receiver);
    let waiter = thread::spawn(move || {
        let result = waiter_receiver.next_wait(None);
        let _ = exited.send("command receiver");
        result
    });

    // 3. Real MacTransport IOHIDManager watcher running its CFRunLoop.
    let transport = MacTransport::new();
    let _hotplug_rx = transport.subscribe();

    // Measure real kernel scheduling. Both readers must remain blocked throughout
    // watcher startup and the entire CPU / context-switch sampling window.
    let assert_blocked = |duration| {
        assert_eq!(
            completion.recv_timeout(duration),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        )
    };
    assert_blocked(Duration::from_millis(120));

    let before = sample_self_task_info();
    let window = Duration::from_millis(1000);
    assert_blocked(window);
    let after = sample_self_task_info();

    let csw_delta = after.pti_csw.saturating_sub(before.pti_csw);
    let cpu_ns = after
        .pti_total_user
        .saturating_sub(before.pti_total_user)
        .saturating_add(
            after
                .pti_total_system
                .saturating_sub(before.pti_total_system),
        );
    let cpu_ms = cpu_ns as f64 / 1_000_000.0;

    // With true blocking event-driven waits across HID read, UserCommandReceiver poll(2),
    // Condvar::wait, and IOHIDManager CFRunLoop, steady idle CSW should be near 0 (< 1 Hz
    // per thread). Allow modest headroom (<= 10 CSW/s, < 10 ms CPU/s) for OS scheduler ticks.
    assert!(
        csw_delta <= 10,
        "idle context switch budget exceeded: {csw_delta} CSW in {window:?} (budget <= 10; cpu={cpu_ms:.2}ms)"
    );
    assert!(
        cpu_ms <= 10.0,
        "idle CPU budget exceeded: {cpu_ms:.2}ms in {window:?} (budget <= 10.0ms; csw={csw_delta})"
    );

    // Verify immediate event-driven wakeups after the idle window.
    let wake_start = mi_test_support::Latency::start();
    let expected_report = vec![0x06, 0x02, 0x04, b'p', b'i', b'n', b'g'];
    harness.inject_report(expected_report.clone());
    let received_report = runtime
        .block_on(async move { tokio::time::timeout(Duration::from_millis(200), read_task).await })
        .expect("MacLink::read timed out after report injection")
        .expect("read task panicked")
        .expect("MacLink::read returned error");
    assert_eq!(received_report, expected_report);
    assert!(
        wake_start.elapsed() < Duration::from_millis(100),
        "HID report wakeup too slow: {:?}",
        wake_start.elapsed()
    );

    let cmd_start = mi_test_support::Latency::start();
    let payload = serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 7)).unwrap();
    UnixDatagram::unbound()
        .unwrap()
        .send_to(&payload, receiver.path())
        .unwrap();
    let activation = waiter
        .join()
        .expect("waiter thread panicked")
        .expect("next_wait failed")
        .expect("expected activation");
    assert_eq!(activation.control, 7);
    assert!(
        cmd_start.elapsed() < Duration::from_millis(100),
        "UserCommandReceiver wakeup too slow: {:?}",
        cmd_start.elapsed()
    );

    // Clean teardown must complete promptly without waiting on long runloop timeouts.
    let close_start = mi_test_support::Latency::start();
    harness.close();
    transport.stop_discovery();
    drop(receiver);
    runtime.shutdown_timeout(Duration::from_secs(1));
    assert!(
        close_start.elapsed() < Duration::from_millis(500),
        "event-driven shutdown too slow: {:?}",
        close_start.elapsed()
    );
}
