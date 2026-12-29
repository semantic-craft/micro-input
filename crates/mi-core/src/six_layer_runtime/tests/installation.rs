use super::*;

#[test]
fn outdated_snapshot_requires_explicit_apply_and_refuses_external_modifications() {
    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] =
        include_bytes!("../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json");

    let canonical_template =
        mi_model::apply::compile_six_layer_profile(SIX_SOURCE, Some(SMART)).unwrap();
    let mut outdated_val: serde_json::Value =
        serde_json::from_slice(&canonical_template.keymap).unwrap();
    for layer_idx in 1..6 {
        let layer_obj = outdated_val["profiles"][1]["layers"][layer_idx]
            .as_object_mut()
            .unwrap();
        layer_obj.remove("lights");
        if layer_idx == 1 {
            layer_obj["layout"]["keymap"][0] = serde_json::json!(["KC_F13", "KC_F14"]);
        }
    }
    let raw_doc: std::collections::BTreeMap<&str, &serde_json::value::RawValue> =
        serde_json::from_slice(SIX_SOURCE).unwrap();
    let raw_profiles: Vec<std::collections::BTreeMap<&str, &serde_json::value::RawValue>> =
        serde_json::from_str(raw_doc["profiles"].get()).unwrap();
    let raw_layers: Vec<&serde_json::value::RawValue> =
        serde_json::from_str(raw_profiles[0]["layers"].get()).unwrap();
    let raw_layer0 = raw_layers[0].get();
    let outdated_layers: Vec<String> = (1..6)
        .map(|i| serde_json::to_string(&outdated_val["profiles"][1]["layers"][i]).unwrap())
        .collect();
    let outdated_profile = format!(
        "{{\"id\":1,\"name\":\"{}\",\"layers\":[{},{}]}}",
        mi_model::apply::SIX_LAYER_PROFILE_NAME,
        raw_layer0,
        outdated_layers.join(",")
    );
    let outdated_bytes = std::str::from_utf8(SIX_SOURCE)
        .unwrap()
        .replacen("\"activeProfileId\": 0", "\"activeProfileId\": 1", 1)
        .replacen(
            "  }] }],\n  \"macros\"",
            &format!("  }}] }},{outdated_profile}],\n  \"macros\""),
            1,
        )
        .into_bytes();
    assert!(mi_model::apply::recognize_six_layer_profile(&outdated_bytes, Some(SMART)).is_err());

    let dir = tempfile::tempdir().unwrap();
    let old_backup = dir.path().join("six-layer-backup-old");
    fs::create_dir_all(&old_backup).unwrap();
    fs::write(old_backup.join("keymap.json"), SIX_SOURCE).unwrap();
    fs::write(old_backup.join("planned-keymap.json"), &outdated_bytes).unwrap();
    fs::write(old_backup.join("smart_actions.json"), SMART).unwrap();
    fs::write(
        old_backup.join("manifest.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "format": "micro-input-three-layer-recovery-v1",
            "previous_profile_index": 0,
            "previous_layer_index": 1,
            "planned_profile_index": 1,
            "keymap_sha256": crate::lighting_arbiter::sha256_hex(SIX_SOURCE),
            "planned_keymap_sha256": crate::lighting_arbiter::sha256_hex(&outdated_bytes),
        }))
        .unwrap(),
    )
    .unwrap();

    let device_state = Arc::new(Mutex::new((0u64, outdated_bytes.clone(), 0usize)));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let open_mock_session = |exclusive: bool| {
        let state = Arc::clone(&device_state);
        let (link, mut requests) = mi_transport::MockLink::new();
        let inject = link.inject.clone();
        let session = {
            let _entered = runtime.enter();
            DeviceSession::new(
                Arc::new(MockVendorLink {
                    inner: link,
                    exclusive,
                }),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig {
                    timeout: Duration::from_secs(2),
                    interval: Duration::ZERO,
                },
            )
        };
        runtime.spawn(async move {
            use mi_proto::Framer;
            let mut incoming = mi_proto::NativeFramer::default();
            let outbound = mi_proto::NativeFramer::default();
            let mut staged = Vec::new();
            while let Some(frame) = requests.recv().await {
                let Ok(messages) = incoming.feed(&frame) else {
                    break;
                };
                for bytes in messages {
                    let req: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    let params = &req["params"];
                    let meta = |name: &str, data: &[u8]| {
                        let sha1 = mi_model::operation_record::file_value(data)["sha1"]
                            .as_str()
                            .unwrap()
                            .to_owned();
                        serde_json::json!({"name": name, "size": data.len(), "checksum": sha1})
                    };
                    let result = match req["method"].as_str().unwrap() {
                        "device.status" => {
                            let guard = state.lock().unwrap();
                            serde_json::json!({
                                "version": "0.6.3",
                                "profile_index": guard.0,
                                "layer_index": 2
                            })
                        }
                        "fs.list" => {
                            let guard = state.lock().unwrap();
                            serde_json::json!([
                                meta("keymap.json", &guard.1),
                                meta("smart_actions.json", SMART)
                            ])
                        }
                        "fs.readbin" => {
                            let guard = state.lock().unwrap();
                            let file_bytes = match params["file"].as_str().unwrap() {
                                "keymap.json" => guard.1.as_slice(),
                                "smart_actions.json" => SMART,
                                other => panic!("unexpected file {other}"),
                            };
                            let offset = params["offset"].as_u64().unwrap() as usize;
                            let len = params["len"].as_u64().unwrap() as usize;
                            let end = (offset + len).min(file_bytes.len());
                            serde_json::json!({
                                "total_size": file_bytes.len(),
                                "data": b64_encode(&file_bytes[offset..end])
                            })
                        }
                        "fs.txbegin" => serde_json::json!({"tx": 91}),
                        "fs.writebin" => {
                            staged.extend(b64_decode(params["data"].as_str().unwrap()));
                            serde_json::Value::Null
                        }
                        "fs.txcommit" => {
                            let next_keymap = std::mem::take(&mut staged);
                            let parsed: serde_json::Value =
                                serde_json::from_slice(&next_keymap).unwrap();
                            let mut guard = state.lock().unwrap();
                            guard.0 = parsed["activeProfileId"].as_u64().unwrap();
                            guard.1 = next_keymap;
                            guard.2 += 1;
                            serde_json::Value::Null
                        }
                        other => panic!("unexpected method {other}"),
                    };
                    let reply = serde_json::json!({"id": req["id"], "result": result});
                    let mut wire = reply.to_string();
                    wire.push('\n');
                    for out in outbound.encode(wire.as_bytes()).unwrap() {
                        let _ = inject.send(out);
                    }
                }
            }
        });
        session
    };

    runtime.block_on(async {
        let mut cindy_val: serde_json::Value =
            serde_json::from_slice(&canonical_template.keymap).unwrap();
        cindy_val["profiles"][1]["layers"][3]["name"] = serde_json::json!("Cindy");
        let cindy_bytes = serde_json::to_vec(&cindy_val).unwrap();
        let cindy_session = open_mock_session(false);
        let cindy_err = inspect_resume_snapshot(&cindy_session, &cindy_bytes, Some(SMART), 1)
            .await
            .unwrap_err();
        assert_eq!(cindy_session.request_count(), 0);
        cindy_session.shutdown().await;
        assert!(
            cindy_err.contains("未写设备，请显式应用或恢复"),
            "{cindy_err}"
        );

        let mismatch_profile_session = open_mock_session(false);
        let mismatch_err =
            inspect_resume_snapshot(&mismatch_profile_session, &outdated_bytes, Some(SMART), 1)
                .await
                .unwrap_err();
        mismatch_profile_session.shutdown().await;
        assert!(
            mismatch_err.contains("六层固件、方案身份或层位未就绪；未写设备，请显式应用或恢复"),
            "{mismatch_err}"
        );
        assert_eq!(device_state.lock().unwrap().2, 0);

        {
            let mut guard = device_state.lock().unwrap();
            guard.0 = 1;
            guard.1 = SIX_SOURCE.to_vec();
        }
        let mismatch_bytes_session = open_mock_session(false);
        let mismatch_bytes_err =
            inspect_resume_snapshot(&mismatch_bytes_session, &outdated_bytes, Some(SMART), 1)
                .await
                .unwrap_err();
        mismatch_bytes_session.shutdown().await;
        assert!(mismatch_bytes_err.contains("旧版六层快照与当前设备不符，未自动覆盖"));
        assert_eq!(device_state.lock().unwrap().2, 0);

        {
            let mut guard = device_state.lock().unwrap();
            guard.0 = 1;
            guard.1 = outdated_bytes.clone();
        }
        let probe_session = open_mock_session(false);
        assert_eq!(
            inspect_resume_snapshot(&probe_session, &outdated_bytes, Some(SMART), 1)
                .await
                .unwrap(),
            ResumeSnapshotAction::RequiresExplicitApply
        );
        probe_session.shutdown().await;
        assert!(probe_session.is_disconnected());
        assert_eq!(device_state.lock().unwrap().2, 0);

        let exclusive_session = open_mock_session(true);
        let prepared = exclusive_session
            .prepare_six_layer_write(dir.path())
            .await
            .unwrap();
        merge_previous_original_into_backup(&old_backup, &prepared.backup).unwrap();
        let upgraded_candidate = prepared.candidate.clone();
        let receipt = exclusive_session
            .apply_six_layer_write(prepared)
            .await
            .unwrap();
        exclusive_session.shutdown().await;
        fs::remove_dir_all(&old_backup).unwrap();

        assert_eq!(device_state.lock().unwrap().2, 1);
        assert_eq!(
            mi_model::apply::recognize_six_layer_profile(&upgraded_candidate, Some(SMART)).unwrap(),
            Some(1)
        );
        assert_eq!(
            fs::read(receipt.backup.join("keymap.json")).unwrap(),
            SIX_SOURCE
        );
        assert_eq!(
            fs::read(receipt.backup.join("planned-keymap.json")).unwrap(),
            upgraded_candidate
        );

        let fast_resume_session = open_mock_session(false);
        assert_eq!(
            inspect_resume_snapshot(&fast_resume_session, &upgraded_candidate, Some(SMART), 1)
                .await
                .unwrap(),
            ResumeSnapshotAction::VerifyReady { layer: 2 }
        );
        fast_resume_session.shutdown().await;
        assert_eq!(device_state.lock().unwrap().2, 1);

        let restore_session = open_mock_session(true);
        restore_session
            .restore_six_layer_backup(&receipt.backup)
            .await
            .unwrap();
        restore_session.shutdown().await;
        assert_eq!(device_state.lock().unwrap().2, 2);
        assert_eq!(device_state.lock().unwrap().1, SIX_SOURCE);
    });
}

#[test]
fn external_edit_mid_write_abort_recovers_factory_original_via_pre_write_backup() {
    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] =
        include_bytes!("../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json");

    let canonical = mi_model::apply::compile_six_layer_profile(SIX_SOURCE, Some(SMART)).unwrap();
    let mut external_edit_val: serde_json::Value =
        serde_json::from_slice(&canonical.keymap).unwrap();
    external_edit_val["profiles"][1]["layers"][1]["layout"]["keymap"][0][0] =
        serde_json::json!("KC_F13");
    let external_edit_bytes = serde_json::to_vec(&external_edit_val).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let prev_backup = dir.path().join("six-layer-backup-prev");
    fs::create_dir_all(&prev_backup).unwrap();
    fs::write(prev_backup.join("keymap.json"), SIX_SOURCE).unwrap();
    fs::write(prev_backup.join("planned-keymap.json"), &canonical.keymap).unwrap();
    fs::write(prev_backup.join("smart_actions.json"), SMART).unwrap();
    fs::write(
        prev_backup.join("manifest.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "format": "micro-input-three-layer-recovery-v1",
            "previous_profile_index": 0,
            "previous_layer_index": 1,
            "planned_profile_index": 1,
            "keymap_sha256": crate::lighting_arbiter::sha256_hex(SIX_SOURCE),
            "planned_keymap_sha256": crate::lighting_arbiter::sha256_hex(&canonical.keymap),
        }))
        .unwrap(),
    )
    .unwrap();

    let device_state = Arc::new(Mutex::new((1u64, external_edit_bytes.clone(), 0usize)));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let open_exclusive = || {
        let state = Arc::clone(&device_state);
        let (link, mut requests) = mi_transport::MockLink::new();
        let inject = link.inject.clone();
        let session = {
            let _entered = runtime.enter();
            DeviceSession::new(
                Arc::new(MockVendorLink {
                    inner: link,
                    exclusive: true,
                }),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig {
                    timeout: Duration::from_secs(2),
                    interval: Duration::ZERO,
                },
            )
        };
        runtime.spawn(async move {
            use mi_proto::Framer;
            let mut incoming = mi_proto::NativeFramer::default();
            let outbound = mi_proto::NativeFramer::default();
            let mut staged = Vec::new();
            while let Some(frame) = requests.recv().await {
                let Ok(messages) = incoming.feed(&frame) else {
                    break;
                };
                for bytes in messages {
                    let req: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    let params = &req["params"];
                    let meta = |name: &str, data: &[u8]| {
                        let sha1 = mi_model::operation_record::file_value(data)["sha1"]
                            .as_str()
                            .unwrap()
                            .to_owned();
                        serde_json::json!({"name": name, "size": data.len(), "checksum": sha1})
                    };
                    let result = match req["method"].as_str().unwrap() {
                        "device.status" => {
                            let guard = state.lock().unwrap();
                            serde_json::json!({
                                "version": "0.6.3",
                                "profile_index": guard.0,
                                "layer_index": 2
                            })
                        }
                        "fs.list" => {
                            let guard = state.lock().unwrap();
                            serde_json::json!([
                                meta("keymap.json", &guard.1),
                                meta("smart_actions.json", SMART)
                            ])
                        }
                        "fs.readbin" => {
                            let guard = state.lock().unwrap();
                            let file_bytes = match params["file"].as_str().unwrap() {
                                "keymap.json" => guard.1.as_slice(),
                                "smart_actions.json" => SMART,
                                other => panic!("unexpected file {other}"),
                            };
                            let offset = params["offset"].as_u64().unwrap() as usize;
                            let len = params["len"].as_u64().unwrap() as usize;
                            let end = (offset + len).min(file_bytes.len());
                            serde_json::json!({
                                "total_size": file_bytes.len(),
                                "data": b64_encode(&file_bytes[offset..end])
                            })
                        }
                        "fs.txbegin" => serde_json::json!({"tx": 99}),
                        "fs.writebin" => {
                            staged.extend(b64_decode(params["data"].as_str().unwrap()));
                            serde_json::Value::Null
                        }
                        "fs.txcommit" => {
                            let next_keymap = std::mem::take(&mut staged);
                            let parsed: serde_json::Value =
                                serde_json::from_slice(&next_keymap).unwrap();
                            let mut guard = state.lock().unwrap();
                            guard.0 = parsed["activeProfileId"].as_u64().unwrap();
                            guard.1 = next_keymap;
                            guard.2 += 1;
                            serde_json::Value::Null
                        }
                        other => panic!("unexpected method {other}"),
                    };
                    let reply = serde_json::json!({"id": req["id"], "result": result});
                    let mut wire = reply.to_string();
                    wire.push('\n');
                    for out in outbound.encode(wire.as_bytes()).unwrap() {
                        let _ = inject.send(out);
                    }
                }
            }
        });
        session
    };

    runtime.block_on(async {
        let prep_session = open_exclusive();
        let prepared = prep_session
            .prepare_six_layer_write(dir.path())
            .await
            .unwrap();
        merge_previous_original_into_backup(&prev_backup, &prepared.backup).unwrap();
        let aborted_backup = prepared.backup.clone();
        prep_session.shutdown().await;
        drop(prepared);

        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(aborted_backup.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(
            manifest["pre_write_keymap_sha256"].as_str(),
            Some(crate::lighting_arbiter::sha256_hex(&external_edit_bytes).as_str())
        );
        assert_eq!(device_state.lock().unwrap().1, external_edit_bytes);

        let restore_session = open_exclusive();
        restore_session
            .restore_six_layer_backup(&aborted_backup)
            .await
            .unwrap();
        restore_session.shutdown().await;
        assert_eq!(device_state.lock().unwrap().1, SIX_SOURCE);
    });
}

#[test]
fn reapply_uses_previous_karabiner_path_and_rejects_profile_name_drift() {
    let dir = tempfile::tempdir().unwrap();
    let karabiner_path = dir.path().join("isolated-karabiner.json");
    let target = TargetKeyboard {
        vendor_id: 0x303a,
        product_id: 0x8298,
        location_id: 0x0110_0000,
        usb_parent: 0x1000_0001,
        vendor_path: "isolated-vendor".into(),
    };
    let receiver = UserCommandReceiver::bind().unwrap();
    let initial_karabiner = serde_json::to_vec_pretty(&serde_json::json!({
            "profiles": [
                {"name": "Default", "selected": true, "complex_modifications": {"rules": []}, "devices": []},
                {"name": "Work", "selected": false, "complex_modifications": {"rules": []}, "devices": []}
            ]
        }))
        .unwrap();
    fs::write(&karabiner_path, &initial_karabiner).unwrap();
    let rule = karabiner::rules(&target, &receiver, BottomRowLayout::Split).unwrap();
    let prev_patch =
        karabiner::prepare_config(karabiner_path.clone(), initial_karabiner, &target, rule)
            .unwrap();
    fs::write(&karabiner_path, &prev_patch.installed).unwrap();

    let saved = SavedSixLayerState {
        installation: Some(Installation {
            status: InstallationStatus::Applied,
            plan: test_plan(),
            target: target.clone(),
            profile_index: 1,
            backup: dir.path().join("backup"),
            config: prev_patch,
        }),
        ..SavedSixLayerState::default()
    };

    let same_profile =
        prepare_apply_karabiner_patch(&saved, &target, &receiver, BottomRowLayout::Split).unwrap();
    assert_eq!(same_profile.path, karabiner_path);
    assert_eq!(same_profile.profile_name, "Default");

    let drifted_karabiner = serde_json::to_vec_pretty(&serde_json::json!({
            "profiles": [
                {"name": "Default", "selected": false, "complex_modifications": {"rules": []}, "devices": []},
                {"name": "Work", "selected": true, "complex_modifications": {"rules": []}, "devices": []}
            ]
        }))
        .unwrap();
    fs::write(&karabiner_path, &drifted_karabiner).unwrap();
    let err = prepare_apply_karabiner_patch(&saved, &target, &receiver, BottomRowLayout::Split)
        .unwrap_err();
    assert_eq!(
        err,
        "原 Karabiner 方案身份已变化；请先恢复原键盘配置后再应用"
    );
}
