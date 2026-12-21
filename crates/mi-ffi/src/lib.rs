#![allow(clippy::missing_safety_doc)]
#[cfg(feature = "qa-runner")]
use mi_core::qa_runner::{run_synthetic_scenario, QaLaunchEnv};
use mi_core::{WorkbenchCommand, WorkbenchStore, WorkbenchStoreConfig};
use mi_macos::DocumentInstanceLock;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::PathBuf,
    ptr,
    sync::Arc,
};

fn ffi_safe_log(prefix: &str, detail: &str) {
    let mut stderr = std::io::stderr();
    let _ = std::io::Write::write_all(&mut stderr, prefix.as_bytes());
    let _ = std::io::Write::write_all(&mut stderr, detail.as_bytes());
    let _ = std::io::Write::write_all(&mut stderr, b"\n");
}

fn ffi_guard<T>(fallback: T, name: &str, f: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(val) => val,
        Err(payload) => {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(payload)));
            ffi_safe_log("micro-input FFI panic in ", name);
            fallback
        }
    }
}

unsafe fn parse_optional_trimmed_path(raw_ptr: *const c_char) -> Result<Option<PathBuf>, ()> {
    if raw_ptr.is_null() {
        return Ok(None);
    }
    // SAFETY: Caller guarantees `raw_ptr` points to a valid NUL-terminated C string for this call.
    let raw = CStr::from_ptr(raw_ptr).to_str().map_err(|_| ())?;
    let trimmed = raw.trim();
    Ok((!trimmed.is_empty()).then(|| PathBuf::from(trimmed)))
}

fn string_to_c_char(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(cstr) => cstr.into_raw(),
        Err(_) => ptr::null_mut(),
    }
}

#[cfg(not(feature = "qa-runner"))]
fn dispatch_qa_from_scenario_env(scenario_raw: Option<&str>) -> i32 {
    if let Some(raw) = scenario_raw.map(str::trim).filter(|s| !s.is_empty()) {
        ffi_safe_log(
            "MI_SYNTHETIC_SCENARIO is unavailable in production builds: ",
            raw,
        );
        return 1;
    }
    -1
}

#[no_mangle]
pub extern "C" fn mi_core_run_qa_from_env() -> i32 {
    ffi_guard(-1, "mi_core_run_qa_from_env", || {
        #[cfg(feature = "qa-runner")]
        {
            let launch_env = match QaLaunchEnv::from_env() {
                Ok(env) => env,
                Err(err) => {
                    eprintln!("Micro Input launch env error: {err}");
                    return 1;
                }
            };
            let Some(scenario) = launch_env.scenario else {
                return -1;
            };
            let _instance_lock = match DocumentInstanceLock::acquire(&launch_env.document_dir) {
                Ok(Some(lock)) => lock,
                Ok(None) => {
                    eprintln!(
                        "Micro Input already running for {}",
                        launch_env.document_dir.display()
                    );
                    return 1;
                }
                Err(err) => {
                    eprintln!("Micro Input instance lock failed: {err}");
                    return 1;
                }
            };
            match run_synthetic_scenario(&launch_env, scenario) {
                Ok(()) => 0,
                Err(err) => {
                    eprintln!("synthetic scenario {} failed: {err}", scenario.as_str());
                    1
                }
            }
        }
        #[cfg(not(feature = "qa-runner"))]
        {
            dispatch_qa_from_scenario_env(std::env::var("MI_SYNTHETIC_SCENARIO").ok().as_deref())
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_acquire_instance_lock(
    doc_dir_utf8: *const c_char,
) -> *mut DocumentInstanceLock {
    ffi_guard(ptr::null_mut(), "mi_core_acquire_instance_lock", || {
        // SAFETY: Caller guarantees doc_dir_utf8 is NULL or points to a valid NUL-terminated C string for this call.
        let explicit_dir = match parse_optional_trimmed_path(doc_dir_utf8) {
            Ok(dir) => dir,
            Err(()) => {
                ffi_safe_log("invalid UTF-8 path in mi_core_acquire_instance_lock", "");
                return ptr::null_mut();
            }
        };
        let doc_dir = explicit_dir.unwrap_or_else(WorkbenchStoreConfig::production_document_dir);

        match DocumentInstanceLock::acquire(&doc_dir) {
            Ok(Some(lock)) => Box::into_raw(Box::new(lock)),
            Ok(None) => {
                eprintln!("Micro Input already running for {}", doc_dir.display());
                ptr::null_mut()
            }
            Err(err) => {
                eprintln!("Micro Input instance lock error ({err})");
                ptr::null_mut()
            }
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_release_instance_lock(ptr: *mut DocumentInstanceLock) {
    ffi_guard((), "mi_core_release_instance_lock", || {
        if !ptr.is_null() {
            // SAFETY: Non-null `ptr` transfers unique ownership from `mi_core_acquire_instance_lock`.
            drop(Box::from_raw(ptr));
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_new(doc_dir_utf8: *const c_char) -> *mut WorkbenchStore {
    ffi_guard(ptr::null_mut(), "mi_core_new", || {
        // SAFETY: Caller guarantees doc_dir_utf8 is NULL or points to a valid NUL-terminated C string for this call.
        let custom_dir = match parse_optional_trimmed_path(doc_dir_utf8) {
            Ok(dir) => dir,
            Err(()) => {
                ffi_safe_log("invalid UTF-8 path in mi_core_new", "");
                return ptr::null_mut();
            }
        };

        let (cfg, is_production) = match custom_dir {
            Some(dir) => (WorkbenchStoreConfig::isolated(&dir), false),
            None => (WorkbenchStoreConfig::production(), true),
        };

        match WorkbenchStore::open(cfg) {
            Ok(mut store) => {
                if is_production {
                    store.start_mac_usb_discovery_watcher();
                }
                Box::into_raw(Box::new(store))
            }
            Err(err) => {
                eprintln!("failed to open WorkbenchStore: {err}");
                ptr::null_mut()
            }
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_free(ptr: *mut WorkbenchStore) {
    ffi_guard((), "mi_core_free", || {
        if !ptr.is_null() {
            // SAFETY: Non-null `ptr` transfers unique ownership from `mi_core_new`.
            drop(Box::from_raw(ptr));
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_project_json(ptr: *mut WorkbenchStore) -> *mut c_char {
    ffi_guard(ptr::null_mut(), "mi_core_project_json", || {
        if ptr.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: Caller guarantees `ptr` is live and not concurrently mutated.
        let store = &*ptr;
        match serde_json::to_string(store.projection()) {
            Ok(json) => {
                mi_macos::perf::inc_ffi_projection_serializes();
                string_to_c_char(json)
            }
            Err(err) => {
                eprintln!("failed to serialize projection: {err}");
                ptr::null_mut()
            }
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_dispatch_json(
    ptr: *mut WorkbenchStore,
    cmd_utf8: *const c_char,
) -> *mut c_char {
    ffi_guard(ptr::null_mut(), "mi_core_dispatch_json", || {
        if ptr.is_null() || cmd_utf8.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: Caller guarantees `ptr` is live and exclusively accessed by this thread.
        let store = &mut *ptr;
        let before_gen = store.projection_generation();
        // SAFETY: Caller guarantees `cmd_utf8` points to a valid NUL-terminated C string.
        let raw = match CStr::from_ptr(cmd_utf8).to_str() {
            Ok(s) => s,
            Err(_) => {
                ffi_safe_log("invalid UTF-8 command in mi_core_dispatch_json", "");
                return ptr::null_mut();
            }
        };
        match serde_json::from_str::<WorkbenchCommand>(raw) {
            Ok(cmd) => {
                if let Err(err) = store.dispatch_command(cmd) {
                    eprintln!("dispatch_command error: {err}");
                }
            }
            Err(err) => {
                eprintln!(
                    "invalid WorkbenchCommand JSON ({:?} at line {}, column {})",
                    err.classify(),
                    err.line(),
                    err.column()
                );
                return ptr::null_mut();
            }
        }
        if store.projection_generation() == before_gen {
            return ptr::null_mut();
        }
        match serde_json::to_string(store.projection()) {
            Ok(json) => {
                mi_macos::perf::inc_ffi_projection_serializes();
                string_to_c_char(json)
            }
            Err(_) => ptr::null_mut(),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_poll_json(ptr: *mut WorkbenchStore) -> *mut c_char {
    ffi_guard(ptr::null_mut(), "mi_core_poll_json", || {
        if ptr.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: Caller guarantees `ptr` is live and exclusively accessed by this thread.
        let store = &mut *ptr;
        if store.poll_hardware_events() {
            match serde_json::to_string(store.projection()) {
                Ok(json) => {
                    mi_macos::perf::inc_ffi_projection_serializes();
                    string_to_c_char(json)
                }
                Err(_) => ptr::null_mut(),
            }
        } else {
            ptr::null_mut()
        }
    })
}

struct FfiWakeCallback {
    cb: extern "C" fn(*mut c_void),
    ctx: usize,
    drop_ctx: Option<extern "C" fn(*mut c_void)>,
}

unsafe impl Send for FfiWakeCallback {}
unsafe impl Sync for FfiWakeCallback {}

impl Drop for FfiWakeCallback {
    fn drop(&mut self) {
        if let Some(drop_fn) = self.drop_ctx {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                drop_fn(self.ctx as *mut c_void);
            }));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_set_wake_callback(
    ptr: *mut WorkbenchStore,
    cb: Option<extern "C" fn(*mut c_void)>,
    ctx: *mut c_void,
    drop_ctx: Option<extern "C" fn(*mut c_void)>,
) {
    ffi_guard((), "mi_core_set_wake_callback", || {
        if ptr.is_null() {
            if let Some(drop_fn) = drop_ctx {
                drop_fn(ctx);
            }
            return;
        }
        // SAFETY: Caller guarantees `ptr` is live and exclusively accessed by this thread.
        let store = &mut *ptr;
        match cb {
            Some(cb_fn) => {
                let state = Arc::new(FfiWakeCallback {
                    cb: cb_fn,
                    ctx: ctx as usize,
                    drop_ctx,
                });
                store.set_wake_callback(Some(Arc::new(move || {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        (state.cb)(state.ctx as *mut c_void);
                    }));
                })));
            }
            None => {
                store.set_wake_callback(None);
                if let Some(drop_fn) = drop_ctx {
                    drop_fn(ctx);
                }
            }
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_next_poll_interval_ms(ptr: *mut WorkbenchStore) -> u32 {
    ffi_guard(5_000, "mi_core_next_poll_interval_ms", || {
        if ptr.is_null() {
            return 5_000;
        }
        // SAFETY: Caller guarantees `ptr` is live and not concurrently mutated.
        (&*ptr).next_poll_interval_ms()
    })
}

#[no_mangle]
pub unsafe extern "C" fn mi_core_string_free(s: *mut c_char) {
    ffi_guard((), "mi_core_string_free", || {
        if !s.is_null() {
            // SAFETY: Non-null `s` transfers unique ownership from `CString::into_raw`.
            drop(CString::from_raw(s));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn ffi_roundtrip_projects_and_dispatches_commands() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("mi-ffi-test-{nanos}"));
        let dir_cstr = CString::new(temp_dir.to_string_lossy().to_string()).unwrap();

        unsafe {
            let lock = mi_core_acquire_instance_lock(dir_cstr.as_ptr());
            assert!(!lock.is_null());

            let store = mi_core_new(dir_cstr.as_ptr());
            assert!(!store.is_null());

            let before = mi_macos::perf::snapshot_counters();
            let proj_ptr = mi_core_project_json(store);
            assert!(!proj_ptr.is_null());
            let proj_str = CStr::from_ptr(proj_ptr).to_string_lossy().into_owned();
            mi_core_string_free(proj_ptr);
            assert!(proj_str.contains("\"header\""));
            assert!(proj_str.contains("\"canvas\""));

            let cmd =
                CString::new(r#"{"domain":"canvas","action":{"SelectSurface":"EncoderPress"}}"#)
                    .unwrap();
            let updated_ptr = mi_core_dispatch_json(store, cmd.as_ptr());
            assert!(!updated_ptr.is_null());
            assert!(
                mi_macos::perf::snapshot_counters()
                    .saturating_delta_since(&before)
                    .ffi_projection_serializes
                    >= 2
            );
            let updated_str = CStr::from_ptr(updated_ptr).to_string_lossy().into_owned();
            mi_core_string_free(updated_ptr);
            assert!(updated_str.contains("\"EncoderPress\""));

            let noop_repeat = mi_core_dispatch_json(store, cmd.as_ptr());
            assert!(
                noop_repeat.is_null(),
                "repeating identical surface selection must short-circuit without JSON serialization"
            );

            let noop_fg =
                CString::new(r#"{"domain":"foreground_app_changed","action":{"bundle_id":null}}"#)
                    .unwrap();
            assert!(mi_core_dispatch_json(store, noop_fg.as_ptr()).is_null());

            let noop_win =
                CString::new(r#"{"domain":"main_window_active_changed","action":{"active":true}}"#)
                    .unwrap();
            assert!(mi_core_dispatch_json(store, noop_win.as_ptr()).is_null());

            let unchanged_ptr = mi_core_project_json(store);
            assert!(!unchanged_ptr.is_null());
            let unchanged = CStr::from_ptr(unchanged_ptr).to_string_lossy().into_owned();
            mi_core_string_free(unchanged_ptr);
            assert_eq!(
                unchanged, updated_str,
                "null dispatch must preserve the published JSON"
            );

            mi_core_free(store);
            mi_core_release_instance_lock(lock);
        }
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
    #[test]
    fn ffi_board_intent_never_activates_a_host() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = temporary.path();
        let mut store = WorkbenchStore::open_isolated(directory).unwrap();
        store.config.isolated = false;
        store.document_store.set_host_active_profile(None).unwrap();
        let board = &store.projection().sidebar.board_layers;
        let codex = board
            .profile_choices
            .iter()
            .find(|row| row.display_name == "Codex")
            .unwrap()
            .profile_id
            .clone();
        let ag = board
            .profile_choices
            .iter()
            .find(|row| row.display_name == "Antigravity")
            .unwrap()
            .profile_id
            .clone();
        let commands = [
            (
                serde_json::json!({"PreviewBoardLayer":1}),
                Some(codex.clone()),
            ),
            (
                serde_json::json!({"SetBoardLayerProfile":{"layer":5,"profile_id":ag}}),
                Some(codex.clone()),
            ),
            (serde_json::json!({"PreviewBoardLayer":5}), Some(ag.clone())),
            (
                serde_json::json!({"SetBoardLayerProfile":{"layer":6,"profile_id":codex}}),
                Some(ag.clone()),
            ),
            (
                serde_json::json!({"PreviewBoardLayer":6}),
                Some(codex.clone()),
            ),
            (
                serde_json::json!({"SetBoardLayerProfile":{"layer":6,"profile_id":null}}),
                Some(codex.clone()),
            ),
            (serde_json::json!({"PreviewBoardLayer":6}), None),
            (serde_json::json!("ResetBoardLayerPlan"), None),
            (serde_json::json!("ProvisionBoardLayers"), None),
        ];
        for (action, editing_profile) in commands {
            let input =
                CString::new(serde_json::json!({"domain":"sidebar","action":action}).to_string())
                    .unwrap();
            unsafe {
                let output = mi_core_dispatch_json(&mut store, input.as_ptr());
                if !output.is_null() {
                    mi_core_string_free(output);
                }
            }
            assert!(store.active_host_profile_id().is_none());
            assert_eq!(store.projection().selected_profile_id, editing_profile);
            assert!(!store.live_executor.dictation_active());
            assert!(store.dispatched_receipts().is_empty());
        }
        store
            .document_store
            .set_host_active_profile(Some(codex))
            .unwrap();
        store.set_status_message("force normal runtime reconciliation");
        drop(store);
    }

    #[test]
    fn ffi_rejects_invalid_utf8_paths_and_commands_without_lossy_fallback() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut bad_path = temp_dir.path().to_string_lossy().into_owned().into_bytes();
        bad_path.extend_from_slice(b"/bad-\xff");
        let bad_cstr = CString::new(bad_path).unwrap();

        unsafe {
            let lock = mi_core_acquire_instance_lock(bad_cstr.as_ptr());
            assert!(
                lock.is_null(),
                "invalid UTF-8 doc dir must fail lock acquisition instead of lossy path creation"
            );

            let store = mi_core_new(bad_cstr.as_ptr());
            assert!(
                store.is_null(),
                "invalid UTF-8 doc dir must return null store instead of lossy fallback"
            );

            let valid_cstr = CString::new(temp_dir.path().to_string_lossy().into_owned()).unwrap();
            let valid_store = mi_core_new(valid_cstr.as_ptr());
            assert!(!valid_store.is_null());

            let bad_cmd = CString::new(b"{\"domain\":\"canvas\",\xff}".to_vec()).unwrap();
            let before = CStr::from_ptr(mi_core_project_json(valid_store))
                .to_string_lossy()
                .into_owned();
            assert!(mi_core_dispatch_json(valid_store, bad_cmd.as_ptr()).is_null());
            let after_ptr = mi_core_project_json(valid_store);
            let after = CStr::from_ptr(after_ptr).to_string_lossy().into_owned();
            mi_core_string_free(after_ptr);
            assert_eq!(before, after);

            mi_core_free(valid_store);
        }
    }

    #[test]
    fn ffi_dispatch_json_does_not_leak_raw_payload_to_stderr() {
        if std::env::var_os("MI_FFI_LEAK_PROBE").is_some() {
            let temp_dir = tempfile::tempdir().unwrap();
            let dir_cstr = CString::new(temp_dir.path().to_string_lossy().into_owned()).unwrap();
            let secret_cmd = CString::new("{\"secret\":\"SUPER_SECRET_FFI_PAYLOAD_987\",").unwrap();
            let secret_variant_cmd =
                CString::new("{\"domain\":\"canvas\",\"action\":\"SUPER_SECRET_VARIANT_987\"}")
                    .unwrap();
            unsafe {
                let store = mi_core_new(dir_cstr.as_ptr());
                assert!(!store.is_null());
                let res = mi_core_dispatch_json(store, secret_cmd.as_ptr());
                assert!(res.is_null());
                let res2 = mi_core_dispatch_json(store, secret_variant_cmd.as_ptr());
                assert!(res2.is_null());
                mi_core_free(store);
            }
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let output = std::process::Command::new(exe)
            .args([
                "--exact",
                "tests::ffi_dispatch_json_does_not_leak_raw_payload_to_stderr",
                "--nocapture",
            ])
            .env("MI_FFI_LEAK_PROBE", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "child leak probe failed to run cleanly (status={:?}, stdout={stdout})",
            output.status
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !stderr.contains("SUPER_SECRET_FFI_PAYLOAD_987")
                && !stderr.contains("SUPER_SECRET_VARIANT_987"),
            "mi_core_dispatch_json leaked raw payload to stderr: {stderr}"
        );
    }

    #[test]
    fn ffi_guard_catches_panic_across_c_abi_boundary() {
        let ptr_res = ffi_guard(ptr::null_mut::<c_char>(), "test_ptr", || {
            panic!("simulated panic")
        });
        assert!(ptr_res.is_null());
        let code_res = ffi_guard(-1i32, "test_code", || panic!("simulated panic"));
        assert_eq!(code_res, -1);
    }

    #[test]
    fn ffi_rejects_unstaged_import_preset_while_keeping_export_and_return_available() {
        let temp_dir = tempfile::tempdir().unwrap();
        let dir_cstr = CString::new(temp_dir.path().to_string_lossy().into_owned()).unwrap();

        let export_json = r#"{"domain":"sidebar","action":{"Backup":{"ExportPreset":{"profile_id":null,"layer_id":null}}}}"#;
        assert!(serde_json::from_str::<WorkbenchCommand>(export_json).is_ok());
        let return_json = r#"{"domain":"sidebar","action":{"Backup":"ReturnToHostDocument"}}"#;
        assert!(serde_json::from_str::<WorkbenchCommand>(return_json).is_ok());

        unsafe {
            let store = mi_core_new(dir_cstr.as_ptr());
            assert!(!store.is_null());

            let export_cstr = CString::new(export_json).unwrap();
            let export_out = mi_core_dispatch_json(store, export_cstr.as_ptr());
            assert!(!export_out.is_null());
            mi_core_string_free(export_out);

            let exported_text = (&*store)
                .last_exported_preset()
                .expect("exported preset")
                .to_string();

            let import_payload = serde_json::json!({
                "domain": "sidebar",
                "action": {
                    "Backup": {
                        "ImportPreset": { "text": exported_text }
                    }
                }
            })
            .to_string();
            assert!(
                serde_json::from_str::<WorkbenchCommand>(&import_payload).is_err(),
                "ImportPreset must be rejected during FFI command deserialization"
            );

            let before_ptr = mi_core_project_json(store);
            let before_json = CStr::from_ptr(before_ptr).to_string_lossy().into_owned();
            mi_core_string_free(before_ptr);

            let import_cstr = CString::new(import_payload).unwrap();
            let import_out = mi_core_dispatch_json(store, import_cstr.as_ptr());
            assert!(
                import_out.is_null(),
                "un-staged ImportPreset over FFI must return null without mutating store"
            );

            let after_ptr = mi_core_project_json(store);
            let after_json = CStr::from_ptr(after_ptr).to_string_lossy().into_owned();
            mi_core_string_free(after_ptr);
            assert_eq!(before_json, after_json);

            mi_core_free(store);
        }
    }

    #[cfg(not(feature = "qa-runner"))]
    #[test]
    fn production_qa_runner_entry_refuses_synthetic_scenario_env() {
        assert_eq!(dispatch_qa_from_scenario_env(None), -1);
        assert_eq!(dispatch_qa_from_scenario_env(Some("   ")), -1);
        assert_eq!(dispatch_qa_from_scenario_env(Some("host-execution")), 1);
    }

    #[test]
    fn ffi_poll_json_returns_null_when_no_hardware_events_changed() {
        let temp_dir = tempfile::tempdir().unwrap();
        let dir_cstr = CString::new(temp_dir.path().to_string_lossy().into_owned()).unwrap();

        unsafe {
            assert!(mi_core_poll_json(ptr::null_mut()).is_null());

            let store = mi_core_new(dir_cstr.as_ptr());
            assert!(!store.is_null());

            let before_ptr = mi_core_project_json(store);
            assert!(!before_ptr.is_null());
            let before_json = CStr::from_ptr(before_ptr).to_string_lossy().into_owned();
            mi_core_string_free(before_ptr);

            let poll_ptr = mi_core_poll_json(store);
            assert!(
                poll_ptr.is_null(),
                "idle mi_core_poll_json must return null without re-serializing projection"
            );

            let after_ptr = mi_core_project_json(store);
            assert!(!after_ptr.is_null());
            let after_json = CStr::from_ptr(after_ptr).to_string_lossy().into_owned();
            mi_core_string_free(after_ptr);
            assert_eq!(before_json, after_json);

            mi_core_free(store);
        }
    }

    #[test]
    fn ffi_next_poll_interval_and_wake_callback_lifecycle() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct WakeCtx {
            wakes: Arc<AtomicUsize>,
            drops: Arc<AtomicUsize>,
        }
        extern "C" fn on_wake(raw: *mut c_void) {
            let ctx = unsafe { &*(raw as *const WakeCtx) };
            ctx.wakes.fetch_add(1, Ordering::AcqRel);
        }
        extern "C" fn on_drop(raw: *mut c_void) {
            let ctx = unsafe { Box::from_raw(raw as *mut WakeCtx) };
            ctx.drops.fetch_add(1, Ordering::AcqRel);
        }

        let temp_dir = tempfile::tempdir().unwrap();
        let dir_cstr = CString::new(temp_dir.path().to_string_lossy().into_owned()).unwrap();
        let wakes = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));

        unsafe {
            assert_eq!(mi_core_next_poll_interval_ms(ptr::null_mut()), 5_000);
            let null_ctx = Box::into_raw(Box::new(WakeCtx {
                wakes: Arc::clone(&wakes),
                drops: Arc::clone(&drops),
            })) as *mut c_void;
            mi_core_set_wake_callback(ptr::null_mut(), Some(on_wake), null_ctx, Some(on_drop));
            assert_eq!(
                drops.load(Ordering::Acquire),
                1,
                "null store must invoke drop_ctx immediately without leaking"
            );

            let store = mi_core_new(dir_cstr.as_ptr());
            assert!(!store.is_null());
            assert_eq!(mi_core_next_poll_interval_ms(store), 5_000);

            let ctx = Box::into_raw(Box::new(WakeCtx {
                wakes: Arc::clone(&wakes),
                drops: Arc::clone(&drops),
            })) as *mut c_void;
            mi_core_set_wake_callback(store, Some(on_wake), ctx, Some(on_drop));
            assert_eq!(drops.load(Ordering::Acquire), 1);

            mi_core_set_wake_callback(store, None, ptr::null_mut(), None);
            assert_eq!(
                drops.load(Ordering::Acquire),
                2,
                "clearing wake callback must release the previous callback context"
            );

            mi_core_free(store);
        }
    }

    #[test]
    fn ffi_unified_single_profile_projection_and_sidebar_actions_roundtrip() {
        let temp_dir = tempfile::tempdir().unwrap();
        let dir_cstr = CString::new(temp_dir.path().to_string_lossy().into_owned()).unwrap();

        unsafe {
            let store = mi_core_new(dir_cstr.as_ptr());
            assert!(!store.is_null());

            let initial_ptr = mi_core_project_json(store);
            assert!(!initial_ptr.is_null());
            let initial_json: serde_json::Value =
                serde_json::from_str(&CStr::from_ptr(initial_ptr).to_string_lossy()).unwrap();
            mi_core_string_free(initial_ptr);

            assert_eq!(initial_json["sidebar"]["unified_profile_mode"], true);
            assert_eq!(
                initial_json["sidebar"]["side_button_behavior"],
                "cycle_quick_profiles"
            );
            assert_eq!(initial_json["sidebar"]["scroll_channel_available"], false);
            assert_eq!(initial_json["status_menu"]["unified_profile_mode"], true);
            assert!(!initial_json["sidebar"]["active_profile_display_name"]
                .as_str()
                .unwrap_or_default()
                .is_empty());
            let quick_ids = initial_json["sidebar"]["quick_switch_profile_ids"]
                .as_array()
                .expect("quick_switch_profile_ids array");
            assert_eq!(quick_ids.len(), 2);

            let cmd_behavior =
                CString::new(r#"{"domain":"sidebar","action":{"SetSideButtonBehavior":"ignore"}}"#)
                    .unwrap();
            let after_behavior_ptr = mi_core_dispatch_json(store, cmd_behavior.as_ptr());
            assert!(!after_behavior_ptr.is_null());
            let after_behavior: serde_json::Value =
                serde_json::from_str(&CStr::from_ptr(after_behavior_ptr).to_string_lossy())
                    .unwrap();
            mi_core_string_free(after_behavior_ptr);
            assert_eq!(after_behavior["sidebar"]["side_button_behavior"], "ignore");

            let first_quick_id = quick_ids[0].as_str().unwrap();
            let cmd_toggle = CString::new(format!(
                r#"{{"domain":"sidebar","action":{{"ToggleQuickSwitchProfile":"{first_quick_id}"}}}}"#
            ))
            .unwrap();
            let after_toggle_ptr = mi_core_dispatch_json(store, cmd_toggle.as_ptr());
            assert!(!after_toggle_ptr.is_null());
            let after_toggle: serde_json::Value =
                serde_json::from_str(&CStr::from_ptr(after_toggle_ptr).to_string_lossy()).unwrap();
            mi_core_string_free(after_toggle_ptr);
            assert_eq!(
                after_toggle["sidebar"]["quick_switch_profile_ids"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );

            let cmd_legacy =
                CString::new(r#"{"domain":"sidebar","action":{"SetUnifiedProfileMode":false}}"#)
                    .unwrap();
            let after_legacy_ptr = mi_core_dispatch_json(store, cmd_legacy.as_ptr());
            assert!(!after_legacy_ptr.is_null());
            let after_legacy: serde_json::Value =
                serde_json::from_str(&CStr::from_ptr(after_legacy_ptr).to_string_lossy()).unwrap();
            mi_core_string_free(after_legacy_ptr);
            assert_eq!(after_legacy["sidebar"]["unified_profile_mode"], false);
            assert_eq!(after_legacy["status_menu"]["unified_profile_mode"], false);

            mi_core_free(store);
        }
    }
}
