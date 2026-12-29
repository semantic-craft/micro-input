use super::*;

#[test]
fn qa_launch_env_requires_non_empty_isolated_document_dir_when_scenario_set() {
    assert!(
        QaLaunchEnv::from_pairs(None, None, None, None, Some("host-execution")).is_err(),
        "synthetic scenario without MI_DOCUMENT_DIR must fail instead of falling back to production"
    );
    assert!(
        QaLaunchEnv::from_pairs(Some("   "), None, None, None, Some("host-execution")).is_err(),
        "synthetic scenario with whitespace MI_DOCUMENT_DIR must fail"
    );
    if let Some(home) = env::var_os("HOME") {
        let prod_doc = PathBuf::from(home).join("Library/Application Support/MicroInput");
        assert!(
            QaLaunchEnv::from_pairs(prod_doc.to_str(), None, None, None, Some("host-execution"))
                .is_err(),
            "synthetic scenario targeting production document dir must fail"
        );
        let prod_sub = prod_doc.join("nested");
        assert!(
            QaLaunchEnv::from_pairs(prod_sub.to_str(), None, None, None, Some("host-execution"))
                .is_err(),
            "synthetic scenario inside production document dir must fail"
        );
    }
    assert!(
        QaLaunchEnv::from_pairs(None, None, None, None, None).is_ok(),
        "non-QA launch without scenario must remain permitted"
    );
}

#[test]
fn qa_launch_env_blocks_case_relative_and_symlink_production_bypasses() {
    if let Some(raw_home) = env::var_os("HOME").filter(|h| !h.is_empty()) {
        #[cfg(target_os = "macos")]
        {
            let mixed_case =
                PathBuf::from(&raw_home).join("library/application support/microinput/nested");
            assert!(
                QaLaunchEnv::from_pairs(
                    mixed_case.to_str(),
                    None,
                    None,
                    None,
                    Some("host-execution")
                )
                .is_err(),
                "case-folded production path on macOS must be rejected"
            );
        }
    }

    if env::var_os("MI_QA_GUARD_CHILD").is_some() {
        let res = QaLaunchEnv::from_env();
        assert!(
            res.is_err(),
            "child probe expected production guard rejection, got {res:?}"
        );
        return;
    }

    let temp = tempfile::tempdir().unwrap();
    let fake_home = temp.path().join("home");
    let app_support = fake_home.join("Library/Application Support");
    let prod_dir = app_support.join("MicroInput");
    fs::create_dir_all(&app_support).unwrap();

    let exe = env::current_exe().unwrap();
    let run_probe = |cwd: &Path, doc_dir: &Path| {
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                "qa_runner::tests::qa_launch_env_blocks_case_relative_and_symlink_production_bypasses",
            ])
            .current_dir(cwd)
            .env("MI_QA_GUARD_CHILD", "1")
            .env("HOME", &fake_home)
            .env("MI_DOCUMENT_DIR", doc_dir)
            .env("MI_SYNTHETIC_SCENARIO", "host-execution")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "child probe failed for cwd={} doc_dir={}: stderr={}",
            cwd.display(),
            doc_dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    };

    run_probe(
        &fake_home,
        Path::new("Library/Application Support/MicroInput/sub"),
    );

    let link_to_prod = temp.path().join("alias_prod");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&prod_dir, &link_to_prod).unwrap();
    #[cfg(unix)]
    run_probe(temp.path(), &link_to_prod.join("documents"));

    fs::create_dir_all(&prod_dir).unwrap();
    #[cfg(unix)]
    run_probe(temp.path(), &link_to_prod.join("nonexistent-child"));
    #[cfg(unix)]
    run_probe(
        temp.path(),
        &temp
            .path()
            .join("nonexistent-dir/../alias_prod/report.json"),
    );
}

#[test]
fn qa_launch_env_rejects_production_dir_in_run_dir_audit_log_and_diagnostic_path() {
    let Some(home) = env::var_os("HOME").filter(|h| !h.is_empty()) else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let isolated_doc = temp.path().join("isolated-doc");
    let isolated_run = temp.path().join("isolated-run");
    let prod_doc = PathBuf::from(home).join("Library/Application Support/MicroInput");

    let err = QaLaunchEnv::from_pairs(
        isolated_doc.to_str(),
        None,
        prod_doc.to_str(),
        None,
        Some("config-write"),
    )
    .unwrap_err();
    assert!(err.contains("MI_QA_RUN_DIR"), "{err}");

    let prod_audit = prod_doc.join("evidence/audit.jsonl");
    let err = QaLaunchEnv::from_pairs(
        isolated_doc.to_str(),
        prod_audit.to_str(),
        None,
        None,
        Some("host-execution"),
    )
    .unwrap_err();
    assert!(err.contains("MI_HOST_AUDIT_LOG"), "{err}");

    let prod_report = prod_doc.join("workbench.json");
    let err = QaLaunchEnv::from_pairs(
        isolated_doc.to_str(),
        None,
        isolated_run.to_str(),
        prod_report.to_str(),
        Some("diagnostic-export"),
    )
    .unwrap_err();
    assert!(err.contains("MI_DIAGNOSTIC_EVIDENCE_PATH"), "{err}");

    let ok = QaLaunchEnv::from_pairs(
        isolated_doc.to_str(),
        isolated_run.join("evidence/audit.jsonl").to_str(),
        isolated_run.to_str(),
        isolated_run
            .join("evidence/diagnostic-report.json")
            .to_str(),
        Some("diagnostic-export"),
    );
    assert!(ok.is_ok(), "isolated QA paths should succeed: {ok:?}");
}

#[test]
fn agent_gateway_short_temp_dir_stays_under_sun_len_and_cleans_up_on_drop() {
    let dir = PrivateTempDir::create("mi-ag-qa", Some(MAX_SHORT_SOCKET_PATH_BYTES))
        .expect("short private temp dir");
    let path = dir.path().to_path_buf();
    assert!(path.is_dir());
    assert!(agent_socket_path(&path).as_os_str().len() < MAX_SHORT_SOCKET_PATH_BYTES);
    drop(dir);
    assert!(!path.exists());
}

#[test]
fn agent_gateway_path_leak_detector_catches_raw_user_segments() {
    let leaked = format!("{{\"path\":\"/{}s/alice/Library\"}}", "User");
    assert!(contains_raw_user_home_path(&leaked));
    assert!(!contains_raw_user_home_path(
        r#"{"path":"~/Library/Application Support/MicroInput"}"#
    ));
}

#[test]
fn run_command_bounded_kills_and_reaps_timed_out_child() {
    let started = mi_test_support::Latency::start();
    let err = run_command_bounded(
        Path::new("/bin/sleep"),
        &["30"],
        None,
        Duration::from_millis(150),
    )
    .expect_err("long-running child must time out");
    let elapsed = started.elapsed();
    assert!(
        err.contains("timed out"),
        "expected timeout error, got: {err}"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "timeout should abort quickly, elapsed={elapsed:?}"
    );
    let pid: i32 = err
        .split("pid=")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .and_then(|digits| digits.parse().ok())
        .expect("timeout error must include child pid");
    assert!(
        !mi_macos::is_process_alive(pid),
        "timed-out child pid {pid} must be terminated and reaped"
    );
}

#[test]
fn child_guard_drop_kills_and_reaps_unawaited_child() {
    let child = Command::new("/bin/sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn /bin/sleep");
    let pid = i32::try_from(child.id()).expect("pid fits i32");
    let guard = ChildGuard::new(child);
    assert!(mi_macos::is_process_alive(pid));
    drop(guard);
    assert!(!mi_macos::is_process_alive(pid));
}

#[test]
fn antigravity_trajectory_classifier_rolls_up_eight_hop_subagent_and_acks_frontmost() {
    let mut summaries = serde_json::Map::new();
    summaries.insert(
        "root-conv".into(),
        json!({
            "summary": "Root Conversation",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "lastModifiedTime": "2026-04-01T10:00:00Z",
            "workspaces": [{"workspaceFolderAbsoluteUri": "file:///workspace/ag-alpha"}],
            "annotations": {"lastUserViewTime": "2026-04-01T09:50:00Z"},
            "trajectoryMetadata": {"projectId": "proj-alpha"}
        }),
    );
    let mut parent = "root-conv".to_string();
    for hop in 1..=8 {
        let cid = format!("sub-hop-{hop}");
        summaries.insert(
            cid.clone(),
            json!({
                "summary": format!("Subagent {hop}"),
                "status": if hop == 8 { "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION" } else { "CASCADE_RUN_STATUS_RUNNING" },
                "trajectoryMetadata": {"parentConversationId": parent},
                "nestingDepth": hop,
                "waitingSteps": if hop == 8 { json!([{}]) } else { json!([]) },
                "workspaces": [{"workspaceFolderAbsoluteUri": "file:///workspace/ag-alpha"}]
            }),
        );
        parent = cid;
    }
    summaries.insert(
        "unread-conv".into(),
        json!({
            "summary": "Completed Unread",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "lastModifiedTime": "2026-04-01T10:05:00Z",
            "workspaces": [{"workspaceFolderAbsoluteUri": "file:///workspace/ag-beta"}],
            "annotations": {"lastUserViewTime": "2026-04-01T09:00:00Z"}
        }),
    );
    let mut seen_running = BTreeSet::new();
    let mut completed_wm = BTreeMap::new();
    let (cands, project_ids, ack) = crate::store::classify_antigravity_trajectory_summaries(
        &summaries,
        Some("unread-conv"),
        &mut seen_running,
        &mut completed_wm,
    );
    assert_eq!(
        cands.len(),
        2,
        "subagents must roll up rather than appear as top-level slots"
    );
    assert_eq!(
        project_ids.get("root-conv").map(String::as_str),
        Some("proj-alpha")
    );
    assert_eq!(
        cands[0].place,
        NavigationPlace::antigravity("root-conv", "/workspace/ag-alpha")
    );
    assert_eq!(cands[0].phase, FourAppSessionKind::NeedsAttention);
    assert!(cands[0].watermark.ends_with(":subwait"));
    assert_eq!(
        cands[1].place,
        NavigationPlace::antigravity("unread-conv", "/workspace/ag-beta")
    );
    assert_eq!(cands[1].phase, FourAppSessionKind::Idle);
    assert!(
        ack.is_some(),
        "frontmost unread conversation must be acknowledged"
    );
}
