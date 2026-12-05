import hashlib
import importlib.machinery
import importlib.util
from pathlib import Path
import unittest


loader = importlib.machinery.SourceFileLoader(
    "check_boundaries",
    str(Path(__file__).parents[1] / "check-boundaries.py"),
)
spec = importlib.util.spec_from_loader(loader.name, loader)
module = importlib.util.module_from_spec(spec)
loader.exec_module(module)


class CheckBoundariesTests(unittest.TestCase):
    def test_clean_room_scan_rejects_leaks_and_allows_legitimate_docs_and_fixtures(self):
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "see .scratch/input-study/foo"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "see .scratch/input-study"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", ".scratch/input-study/foo"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", "see .scratch/input-study"))
        self.assertTrue(module.find_clean_room_leaks("scripts/a.py", "ROOT / '.scratch/input-study'"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "/Applications/input.app"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "app." + "asar"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "dist-" + "electron/main/index.js"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "K:13730"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "ev_" + "0" * 64))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "0x420742ac"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "wl_host_follow." + "cpp"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "wl_lights." + "cpp"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", "wl_lights." + "cpp"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", "/dev/cu.usbmodem" + "11401"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "de:ad:" + "be:ef:ca:fe"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", "de-ad-" + "be-ef-ca-fe"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "mac:de:ad:" + "be:ef:ca:fe"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", "usb-de-ad-" + "be-ef-ca-fe"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "de:ad-" + "be:ef-ca:fe"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "firmware-1794634846067366000-95189"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "xw-notary"))
        self.assertTrue(module.find_clean_room_leaks("scripts/release.sh", "notarytool --keychain-profile xw-notary"))
        self.assertTrue(module.find_clean_room_leaks("scripts/release-macos", "micro-input-notary"))
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "custom-app-notary"))
        self.assertEqual(
            module.find_clean_room_leaks("scripts/release-macos", "macos-notary-profile"),
            [],
        )
        self.assertEqual(
            module.find_clean_room_leaks("scripts/release-macos", "macos-notary submit"),
            [],
        )
        self.assertTrue(module.find_clean_room_leaks("docs/note.md", "input-app-lean-triage"))
        self.assertTrue(module.find_clean_room_leaks("crates/mi-core/src/a.rs", "input-app-lean-triage"))

        synthetic_sha1 = "deadbeef" * 5
        synthetic_sha1_digest = hashlib.sha256(b"mi-cleanroom-v1:" + synthetic_sha1.encode("ascii")).hexdigest()
        synthetic_sha256 = "cafebabe12345678" + "0" * 48
        synthetic_sha256_digest = hashlib.sha256(b"mi-cleanroom-v1:" + synthetic_sha256[:16].encode("ascii")).hexdigest()
        self.assertTrue(
            module.find_clean_room_leaks(
                "docs/note.md",
                synthetic_sha1.upper(),
                extra_sha1_digests=[synthetic_sha1_digest],
            )
        )
        self.assertTrue(
            module.find_clean_room_leaks(
                "crates/mi-core/src/a.rs",
                synthetic_sha256.upper(),
                extra_sha256_prefix_digests=[synthetic_sha256_digest],
            )
        )
        self.assertTrue(
            module.find_clean_room_leaks(
                "crates/mi-core/src/a.rs",
                "0x" + synthetic_sha256,
                extra_sha256_prefix_digests=[synthetic_sha256_digest],
            )
        )
        self.assertTrue(
            module.find_clean_room_leaks(
                "docs/note.md",
                "0x" + synthetic_sha1,
                extra_sha1_digests=[synthetic_sha1_digest],
            )
        )

        self.assertEqual(
            module.find_clean_room_leaks(
                "crates/mi-session/tests/support/mod.rs",
                'let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.scratch/hardware-probes");',
            ),
            [],
        )
        self.assertEqual(
            module.find_clean_room_leaks(
                "README.md",
                "Accurate main-session filtering; /dev/cu.usbmodem-test-101; sha256:1d8bd545b9047182d7112dd86b14f6c636bad3834725ee0a6eca7cacee0ec6a7",
            ),
            [],
        )
        self.assertEqual(
            module.find_clean_room_leaks(
                "crates/mi-macos/src/scenarios.rs",
                "macs 02:00:5e:10:00:01 02:00-5e:10-00:01 aa:bb:cc:dd:ee:ff at 12:34:56 on 2026-11-16 uuid 12345678-1234-1234-1234-123456789012 oid 00:11:22:33:44:55:66",
            ),
            [],
        )
        self.assertEqual(
            module.find_clean_room_leaks(
                "crates/mi-proto/src/lib.rs",
                r'out.push_str(&format!("\\u{u:04x}"));',
            ),
            [],
        )
        self.assertEqual(
            module.find_clean_room_leaks(
                "skills/verify-micro-input/SKILL.md",
                ".scratch/qa-runs/<timestamp>-<pid>/",
            ),
            [],
        )

    def test_non_test_unix_stream_connect_is_confined_to_ipc(self):
        sample = """
fn prod() {
    let _ = UnixStream::connect("/tmp/a.sock");
}
#[cfg(test)]
mod tests {
    fn test_only() {
        let _ = UnixStream::connect("/tmp/b.sock");
    }
}
"""
        self.assertTrue(module.find_forbidden_unix_connect("crates/mi-core/src/store.rs", sample))
        self.assertEqual(module.find_forbidden_unix_connect("crates/mi-ipc/src/lib.rs", sample), [])
        self.assertTrue(module.find_forbidden_unix_connect("crates/mi-bridge/src/ipc.rs", sample))

        test_only_sample = """
fn prod() {}
#[cfg(test)]
mod tests {
    fn test_only() {
        let _ = UnixStream::connect("/tmp/b.sock");
    }
}
"""
        self.assertEqual(module.find_forbidden_unix_connect("crates/mi-core/src/store.rs", test_only_sample), [])
        self.assertEqual(
            module.find_forbidden_unix_connect(
                "crates/mi-core/src/store_tests.rs",
                'fn t() { let _ = UnixStream::connect("/tmp/b.sock"); }',
            ),
            [],
        )

        mid_file_test_helper = """
#[cfg(test)]
fn helper_with_braces() {
    let _ = "{ not unmatched }";
}

fn real_prod_after_helper() {
    let _ = UnixStream::connect("/tmp/prod.sock");
}
"""
        self.assertTrue(
            module.find_forbidden_unix_connect("crates/mi-core/src/session_navigation.rs", mid_file_test_helper)
        )

    def test_ffi_extern_c_entrypoints_require_ffi_guard(self):
        bad_ffi = """
#[no_mangle]
pub extern "C" fn mi_core_bad() -> i32 {
    let _brace = "{";
    0
}
"""
        good_ffi = """
#[no_mangle]
pub unsafe extern "C" fn mi_core_good(ptr: *mut c_char) -> i32 {
    ffi_guard(-1, "mi_core_good", || {
        0
    })
}
"""
        self.assertEqual(module.find_unguarded_ffi_entrypoints("crates/mi-ffi/src/lib.rs", bad_ffi), ["mi_core_bad"])
        self.assertEqual(module.find_unguarded_ffi_entrypoints("crates/mi-ffi/src/lib.rs", good_ffi), [])

    def test_rust_lexical_and_cfg_test_scanners_handle_edge_cases(self):
        cfg_variants = """
#[cfg(all(test, unix))]
mod unix_tests {
    fn t() { let _ = UnixStream::connect("/tmp/t1.sock"); }
}
#[cfg(any(test, feature = "sim"))]
fn sim_helper() {
    let _ = UnixStream::connect("/tmp/t2.sock");
}
"""
        self.assertEqual(module.find_forbidden_unix_connect("crates/mi-core/src/a.rs", cfg_variants), [])

        not_test_prod = """
#[cfg(not(test))]
fn prod_only() {
    let _ = UnixStream::connect("/tmp/prod.sock");
}
"""
        self.assertTrue(module.find_forbidden_unix_connect("crates/mi-core/src/a.rs", not_test_prod))

        literals_and_comments = r'''
fn safe<'a>(x: &'a str) {
    // UnixStream::connect("/tmp/comment.sock");
    /* outer /* nested */ UnixStream::connect("/tmp/nested.sock"); */
    let _ = "UnixStream::connect(\"/tmp/str.sock\")";
    let _ = b"UnixStream::connect(\"/tmp/bstr.sock\")";
    let _ = c"UnixStream::connect(\"/tmp/cstr.sock\")";
    let _ = r##"UnixStream::connect("#")"##;
    let _ = br#"UnixStream::connect("x")"#;
    let _ = '\'';
}
'''
        self.assertEqual(module.find_forbidden_unix_connect("crates/mi-core/src/a.rs", literals_and_comments), [])

        lifetime_then_call = """
fn prod<'a, 'b>(_x: &'a str, _y: &'b str) {
    let _ = UnixStream :: connect ("/tmp/ws.sock");
}
"""
        self.assertTrue(module.find_forbidden_unix_connect("crates/mi-core/src/a.rs", lifetime_then_call))

        ffi_edge_cases = r'''
// #[no_mangle] pub extern "C" fn commented_out() {}
#[unsafe(no_mangle)]
pub extern "C" fn spoofed_str<'a>(_: &'a u8) {
    let _ = "ffi_guard(";
    // ffi_guard(
    let _brace = "{";
}

#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn multi_attr_unguarded() -> i32 {
    0
}

#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn guarded_ok<'a>(_x: &'a u8) -> i32 {
    let _c = '\'';
    ffi_guard(-1, "guarded_ok", || 0)
}
'''
        self.assertEqual(
            module.find_unguarded_ffi_entrypoints("crates/mi-ffi/src/lib.rs", ffi_edge_cases),
            ["spoofed_str", "multi_attr_unguarded"],
        )

    def test_find_production_qa_leaks_detects_retired_wiring_and_accepts_clean_tree(self):
        clean = module.find_production_qa_leaks(
            "fn f() { NoopPassivePanelHost::new(); }\n#[cfg(test)] mod tests { fn x() { current_or_synthetic_device_snapshot(); } }",
            "pub struct NoopStatusItemHost;",
            "pub struct NoopPassivePanelHost;",
            "[dependencies]\nmi-session = { path = \"../mi-session\" }\n",
            "mi-ffi v0.2.0\n└── mi-core feature \"default\"\n",
        )
        self.assertEqual(clean, [])

        dirty = module.find_production_qa_leaks(
            "fn f() { current_or_synthetic_device_snapshot(); RecordingPassivePanelHost::new(); PushToTalkController::new_simulated(); }",
            "pub struct RecordingStatusItemHost;",
            "pub struct RecordingPassivePanelHost;",
            "[dependencies]\nespflash = \"=4.7.0\"\nserialport = \"=4.10.1\"\n",
            "mi-ffi v0.2.0\n├── mi-core feature \"qa-runner\"\n├── mi-macos feature \"test-util\"\n└── mi-bridge v0.2.0\n└── mi-transport feature \"synthetic-backend\"\n",
        )
        self.assertTrue(any("current_or_synthetic_device_snapshot" in d for d in dirty))
        self.assertTrue(any("RecordingPassivePanelHost" in d for d in dirty))
        self.assertTrue(any("PushToTalkController::new_simulated" in d for d in dirty))
        self.assertTrue(any("NoopStatusItemHost" in d for d in dirty))
        self.assertTrue(any("NoopPassivePanelHost" in d for d in dirty))
        self.assertTrue(any("espflash" in d for d in dirty))
        self.assertTrue(any("serialport" in d for d in dirty))
        self.assertTrue(any("mi-bridge" in d for d in dirty))
        self.assertTrue(any("qa-runner" in d for d in dirty))
        self.assertTrue(any("synthetic-backend" in d for d in dirty))
        self.assertTrue(any("test-util" in d for d in dirty))

    def test_rc15_kill_switch_focus_and_status_item_state_guards(self):
        good_ui_sources = {
            "app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift": """
                Toggle(
                    store.tr("按键映射"),
                    isOn: Binding(
                        get: { h.hostExecutionEnabled },
                        set: { store.dispatch("header", ["SetExecutionEnabled": $0]) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: false))
                .fixedSize()
            """,
            "app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift": """
                Toggle(
                    store.tr("按键映射"),
                    isOn: Binding(
                        get: { sm.hostExecutionEnabled },
                        set: { store.dispatch("status_menu", ["SetHostExecutionEnabled": $0]) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: false))
            """,
            "app/MicroInput/Sources/MicroInputUI/CreatorMicroBoardView.swift": """
                Button(store.tr("开启按键映射")) {
                    store.dispatch("header", ["SetExecutionEnabled": true])
                }
            """,
        }
        good_theme = """
        private struct NeutralSwitchBody: View {
            var body: some View {
                Group {
                    if allowsKeyboardFocus {
                        Button { configuration.isOn.toggle() } label: { switchContent }
                            .buttonStyle(.plain)
                            .focusEffectDisabled()
                            .contentShape(Rectangle())
                    } else {
                        switchContent
                            .contentShape(Rectangle())
                            .onTapGesture { if isEnabled { configuration.isOn.toggle() } }
                            .accessibilityElement(children: .combine)
                            .accessibilityAddTraits(.isButton)
                            .accessibilityAction { if isEnabled { configuration.isOn.toggle() } }
                    }
                }
            }
        }
        """
        self.assertEqual(module.find_kill_switch_focus_violations(good_ui_sources, good_theme), [])

        missing_focus_flag = {
            "app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift": """
                Toggle(
                    store.tr("按键映射"),
                    isOn: Binding(
                        get: { h.hostExecutionEnabled },
                        set: { store.dispatch("header", ["SetExecutionEnabled": $0]) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true))
            """,
            "app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift": """
                Toggle(
                    store.tr("按键映射"),
                    isOn: Binding(
                        get: { sm.hostExecutionEnabled },
                        set: { store.dispatch("status_menu", ["SetHostExecutionEnabled": $0]) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: true))
            """,
        }
        focus_violations = module.find_kill_switch_focus_violations(missing_focus_flag, good_theme)
        self.assertEqual(len(focus_violations), 2)
        self.assertTrue(any("ClassicWorkbenchView.swift" in v for v in focus_violations))
        self.assertTrue(any("ModalsAndStatusMenuView.swift" in v for v in focus_violations))

        bad_theme = """
        private struct NeutralSwitchBody: View {
            var body: some View {
                if allowsKeyboardFocus {
                    Button { configuration.isOn.toggle() } label: { switchContent }
                } else {
                    Button { configuration.isOn.toggle() } label: { switchContent }
                }
            }
        }
        """
        theme_violations = module.find_kill_switch_focus_violations(good_ui_sources, bad_theme)
        self.assertTrue(any(".onTapGesture" in v for v in theme_violations))
        self.assertTrue(any(".contentShape(Rectangle())" in v for v in theme_violations))
        self.assertTrue(any(".accessibilityAction" in v for v in theme_violations))
        self.assertTrue(any("must not wrap switch content in Button" in v for v in theme_violations))

        good_app = """
        private func observeStoreStatusItemState() {
            withObservationTracking {
                _ = store.statusMenu.hostCautionNotice
                _ = store.statusMenu.canRetryHostCleanup
                _ = store.statusMenu.hostExecutionEnabled
            } onChange: {}
        }
        private func refreshStatusItemAppearance() {
            let presentation = StatusItemIcon.presentation(hostExecutionEnabled: store.statusMenu.hostExecutionEnabled, hasCaution: false)
            button.image = StatusItemIcon.make(locale: store.locale, presentation: presentation)
            button.toolTip = StatusItemIcon.toolTip(locale: store.locale, hostExecutionEnabled: store.statusMenu.hostExecutionEnabled, hostCautionNotice: nil)
        }
        """
        self.assertEqual(module.find_status_item_state_violations(good_app), [])

        missing_observer_app = """
        func applicationDockMenu() {
            _ = store.statusMenu.hostExecutionEnabled
        }
        private func observeStoreHostCaution() {
            withObservationTracking {
                _ = store.statusMenu.hostCautionNotice
                _ = store.statusMenu.canRetryHostCleanup
            } onChange: {}
        }
        private func refreshStatusItemAppearance() {
            button.image = StatusItemIcon.make(locale: store.locale, presentation: .active)
            button.toolTip = store.tr("Micro Input 按键与会话控制")
        }
        """
        app_violations = module.find_status_item_state_violations(missing_observer_app)
        self.assertTrue(any("store.statusMenu.hostExecutionEnabled" in v for v in app_violations))
        self.assertTrue(any("StatusItemIcon.presentation(" in v for v in app_violations))
        self.assertTrue(any("StatusItemIcon.toolTip(" in v for v in app_violations))

    def test_rc16_scattered_antigravity_ax_label_guard(self):
        scattered_prod = """
fn is_toggle(label: &str) -> bool {
    label == "Toggle Side Panel" || label == "Record voice memo"
}
"""
        violations = module.find_scattered_antigravity_ax_label_violations(
            "crates/mi-macos/src/managed_controls.rs",
            scattered_prod,
        )
        self.assertEqual(len(violations), 2)
        self.assertTrue(any("Toggle Side Panel" in v for v in violations))
        self.assertTrue(any("Record voice memo" in v for v in violations))

        self.assertEqual(
            module.find_scattered_antigravity_ax_label_violations(
                "crates/mi-macos/src/antigravity_ax_labels.rs",
                scattered_prod,
            ),
            [],
        )

        test_only = """
fn is_toggle(label: &str) -> bool {
    crate::antigravity_ax_labels::is_toggle_side_panel(label)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample() {
        assert_eq!("Toggle Side Panel", "Toggle Side Panel");
        assert_eq!("Conversation Log", "Conversation Log");
    }
}
"""
        self.assertEqual(
            module.find_scattered_antigravity_ax_label_violations(
                "crates/mi-macos/src/native_ax.rs",
                test_only,
            ),
            [],
        )

        raw_literal_prod = """
fn leaked() -> &'static str {
    r#"Archive conversation"#
}
"""
        raw_violations = module.find_scattered_antigravity_ax_label_violations(
            "crates/mi-macos/src/executor.rs",
            raw_literal_prod,
        )
        self.assertEqual(len(raw_violations), 1)
        self.assertTrue(any("Archive conversation" in v for v in raw_violations))

        execution_side_prod = """
fn match_exec(label: &str) -> bool {
    matches!(label, "Scroll to bottom" | "Send message" | "跳到底部" | "傳送訊息")
}
"""
        exec_violations = module.find_scattered_antigravity_ax_label_violations(
            "crates/mi-macos/src/native_ax.rs",
            execution_side_prod,
        )
        self.assertEqual(len(exec_violations), 4)
        for expected in ("Scroll to bottom", "Send message", "跳到底部", "傳送訊息"):
            self.assertTrue(any(expected in v for v in exec_violations))
        self.assertTrue(
            all(
                "crates/mi-macos/src/antigravity_ax_labels.rs" in v
                for v in exec_violations
            )
        )

    def test_ui_layout_and_modal_contract_checks_catch_regressions(self):
        valid_classic = 'Button("编辑层灯光") {}'
        valid_board = 'struct SimpleLightingControlCard: View {}'
        valid_modals = """
struct StatusMenuPopoverView: View {
    var body: some View { EmptyView() }
}
struct LightingEditorSheet: View {
    var body: some View {
        Button("在键盘上预览") {
            store.dispatch("modal", "LightingBeginPreview")
            store.dispatch("modal", "LightingEndPreview")
        }
        .surfaceButton(.secondary)
    }
}
struct ReconnectComparisonSheet: View {}
"""
        self.assertEqual(
            module.find_ui_layout_and_modal_contract_violations(
                valid_classic, valid_board, valid_modals
            ),
            [],
        )

        toggle_regression = valid_modals.replace(
            "EmptyView()",
            'Button("隐藏按键速查") { store.dispatch("overlay", "ToggleCheatSheet") }',
        )
        toggle_violations = module.find_ui_layout_and_modal_contract_violations(
            valid_classic, valid_board, toggle_regression
        )
        self.assertTrue(any("ToggleCheatSheet" in v for v in toggle_violations))
        self.assertTrue(any("隐藏按键速查" in v for v in toggle_violations))
        self.assertTrue(all("ModalsAndStatusMenuView.swift" in v for v in toggle_violations))

        tint_regression = valid_modals.replace(
            ".surfaceButton(.secondary)",
            ".surfaceButton(.secondary)\n.tint(.blue)",
        )
        tint_violations = module.find_ui_layout_and_modal_contract_violations(
            valid_classic, valid_board, tint_regression
        )
        self.assertEqual(len(tint_violations), 1)
        self.assertIn(".tint(", tint_violations[0])
        self.assertIn("ModalsAndStatusMenuView.swift", tint_violations[0])

        dup_board_violations = module.find_ui_layout_and_modal_contract_violations(
            valid_classic,
            'Button("编辑层灯光") {}',
            valid_modals,
        )
        self.assertEqual(len(dup_board_violations), 1)
        self.assertIn("CreatorMicroBoardView.swift", dup_board_violations[0])

        dup_classic_violations = module.find_ui_layout_and_modal_contract_violations(
            'Button("编辑层灯光") {} Button("编辑层灯光") {}',
            valid_board,
            valid_modals,
        )
        self.assertEqual(len(dup_classic_violations), 1)
        self.assertIn("ClassicWorkbenchView.swift", dup_classic_violations[0])

    def test_ffi_export_surface_allowlist_enforces_exact_nine_functions(self):
        expected_fns = [
            "mi_core_run_qa_from_env",
            "mi_core_acquire_instance_lock",
            "mi_core_release_instance_lock",
            "mi_core_new",
            "mi_core_free",
            "mi_core_project_json",
            "mi_core_dispatch_json",
            "mi_core_poll_json",
            "mi_core_string_free",
        ]
        exact_src = "\n".join(
            f'#[no_mangle]\npub unsafe extern "C" fn {name}() {{ ffi_guard((), "{name}", || {{}}); }}'
            for name in expected_fns
        )
        with_test_only = (
            exact_src
            + '\n#[cfg(test)]\nmod tests {\n    #[no_mangle]\n    pub extern "C" fn test_only_export() {}\n}\n'
        )
        self.assertEqual(
            module.find_ffi_export_surface_violations(
                {"crates/mi-ffi/src/lib.rs": with_test_only}
            ),
            [],
        )

        extra_violations = module.find_ffi_export_surface_violations(
            {
                "crates/mi-ffi/src/lib.rs": exact_src,
                "crates/mi-ffi/src/extra.rs": '#[no_mangle]\npub extern "C" fn mi_core_extra() { ffi_guard((), "mi_core_extra", || {}); }',
            }
        )
        self.assertEqual(len(extra_violations), 1)
        self.assertIn("mi_core_extra", extra_violations[0])
        self.assertIn("crates/mi-ffi/src/extra.rs", extra_violations[0])

        missing_src = "\n".join(
            f'#[no_mangle]\npub unsafe extern "C" fn {name}() {{ ffi_guard((), "{name}", || {{}}); }}'
            for name in expected_fns
            if name != "mi_core_poll_json"
        )
        missing_violations = module.find_ffi_export_surface_violations(
            {"crates/mi-ffi/src/lib.rs": missing_src}
        )
        self.assertEqual(len(missing_violations), 1)
        self.assertIn("mi_core_poll_json", missing_violations[0])

        dup_violations = module.find_ffi_export_surface_violations(
            {
                "crates/mi-ffi/src/lib.rs": exact_src,
                "crates/mi-ffi/src/dup.rs": '#[no_mangle]\npub extern "C" fn mi_core_free() { ffi_guard((), "mi_core_free", || {}); }',
            }
        )
        self.assertEqual(len(dup_violations), 1)
        self.assertIn("duplicate", dup_violations[0])
        self.assertIn("mi_core_free", dup_violations[0])

    def test_open_main_window_clears_first_responder_on_both_branches(self):
        good_app = """
        func openMainWindow() {
            if let win = mainWindow {
                win.makeKeyAndOrderFront(nil)
                win.makeFirstResponder(nil)
                return
            }
            let win = NSWindow()
            win.makeKeyAndOrderFront(nil)
            win.makeFirstResponder(nil)
            self.mainWindow = win
        }
        """
        self.assertEqual(module.find_open_main_window_focus_violations(good_app), [])

        missing_reopen = """
        func openMainWindow() {
            if let win = mainWindow {
                win.makeKeyAndOrderFront(nil)
                return
            }
            let win = NSWindow()
            win.makeKeyAndOrderFront(nil)
            win.makeFirstResponder(nil)
        }
        """
        reopen_violations = module.find_open_main_window_focus_violations(missing_reopen)
        self.assertTrue(any("reopen" in v for v in reopen_violations))

        missing_new = """
        func openMainWindow() {
            if let win = mainWindow {
                win.makeFirstResponder(nil)
                win.makeFirstResponder(nil)
                return
            }
            let win = NSWindow()
            win.makeKeyAndOrderFront(nil)
        }
        """
        new_violations = module.find_open_main_window_focus_violations(missing_new)
        self.assertTrue(any("new-window" in v for v in new_violations))

        commented_out = """
        func openMainWindow() {
            if let win = mainWindow {
                // win.makeFirstResponder(nil)
                return
            }
            let win = NSWindow()
            /* win.makeFirstResponder(nil) */
        }
        """
        commented_violations = module.find_open_main_window_focus_violations(commented_out)
        self.assertTrue(any("found 0" in v for v in commented_violations))

        self.assertTrue(
            module.find_open_main_window_focus_violations("final class AppDelegate {}")
        )

    def test_transport_dependency_isolation_rejects_higher_layer_crates(self):
        clean_toml = """
[package]
name = "mi-transport"
version = "0.1.0"

[dependencies]
# mi-model, mi-proto, mi-macos must not be added here
serde = "1"
hidapi = "2"
"""
        self.assertEqual(module.find_transport_dependency_violations(clean_toml), [])

        dirty_toml = """
[package]
name = "mi-transport"
version = "0.1.0"

[dependencies]
mi-model = { path = "../mi-model" }
proto_alias = { package = "mi-proto", path = "../mi-proto" }

[target.'cfg(target_os = "macos")'.dependencies]
mi-macos = { path = "../mi-macos" }
"""
        violations = module.find_transport_dependency_violations(dirty_toml)
        self.assertEqual(len(violations), 3)
        for dep in ("mi-macos", "mi-model", "mi-proto"):
            self.assertTrue(any(dep in v for v in violations))

    def test_app_capability_boundary_rejects_forbidden_hardware_and_helper_tokens(self):
        clean_swift = {
            "app/MicroInput/Sources/MicroInput/MicroInputApp.swift": """
import AppKit
// CoreBluetooth and SMJobBless are not used in comments
final class AppDelegate {}
""",
        }
        clean_plist = "<plist><dict><key>CFBundleName</key><string>Micro Input</string></dict></plist>"
        self.assertEqual(
            module.find_app_capability_boundary_violations(clean_swift, clean_plist),
            [],
        )

        dirty_swift = {
            "app/MicroInput/Sources/MicroInput/MicroInputApp.swift": "\n".join(
                [
                    "import CoreBluetooth",
                    'let a = "SMJobBless"',
                    'let b = "espflash"',
                    'let c = "serialport"',
                    'let d = "IOSerial"',
                ]
            ),
        }
        dirty_plist = (
            "<plist><dict>"
            "<key>NSBluetoothAlwaysUsageDescription</key><string>nope</string>"
            "</dict></plist>"
        )
        violations = module.find_app_capability_boundary_violations(
            dirty_swift, dirty_plist
        )
        self.assertEqual(len(violations), 6)
        for token in (
            "CoreBluetooth",
            "NSBluetoothAlwaysUsageDescription",
            "SMJobBless",
            "espflash",
            "serialport",
            "IOSerial",
        ):
            self.assertTrue(any(token in v for v in violations), token)

    def test_forbidden_production_tokens_enforces_runtime_isolation_rules(self):
        tcp_prod = 'fn start() { let _ = std::net::TcpListener::bind("127.0.0.1:19147"); }'
        tcp_test_and_comment = """
fn ok() {
    // TcpListener::bind("127.0.0.1:19147")
    let _ = "TcpListener::bind";
}
#[cfg(test)]
mod tests {
    fn t() { let _ = std::net::TcpListener::bind("127.0.0.1:0"); }
}
"""
        self.assertTrue(
            module.find_forbidden_production_tokens("crates/mi-core/src/store.rs", tcp_prod)
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-core/src/store.rs", tcp_test_and_comment
            ),
            [],
        )

        six_layer_cmd = """
fn run() {
    let _ = Command::new("/usr/bin/open");
    let _ = std::process::Command::new("/bin/sh");
}
"""
        self.assertEqual(
            len(
                module.find_forbidden_production_tokens(
                    "crates/mi-core/src/six_layer_runtime.rs", six_layer_cmd
                )
            ),
            2,
        )
        self.assertEqual(
            len(
                module.find_forbidden_production_tokens(
                    "crates/mi-core/src/six_layer_runtime/lifecycle.rs", six_layer_cmd
                )
            ),
            2,
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-core/src/six_layer_runtime/tests.rs", six_layer_cmd
            ),
            [],
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-macos/src/executor.rs", six_layer_cmd
            ),
            [],
        )

        managed_open_b = 'fn bad() { let args = ["-b", "com.example.app"]; }'
        managed_safe = """
fn good() {
    // "-b" in comment is fine
    let _ = "-bar";
}
#[cfg(test)]
mod tests {
    fn t() { let _ = "-b"; }
}
"""
        self.assertEqual(
            len(
                module.find_forbidden_production_tokens(
                    "crates/mi-macos/src/managed_controls.rs", managed_open_b
                )
            ),
            1,
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-macos/src/managed_controls.rs", managed_safe
            ),
            [],
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-macos/src/executor.rs", managed_open_b
            ),
            [],
        )

        session_search = "fn bad() { let _ = crate::antigravity_ax_labels::SEARCH_CONVERSATIONS; }"
        session_safe = """
fn ok() {
    // SEARCH_CONVERSATIONS
    let _ = "SEARCH_CONVERSATIONS";
}
#[cfg(test)]
mod tests {
    fn t() { let _ = SEARCH_CONVERSATIONS; }
}
"""
        self.assertEqual(
            len(
                module.find_forbidden_production_tokens(
                    "crates/mi-macos/src/session_navigation.rs", session_search
                )
            ),
            1,
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-macos/src/session_navigation.rs", session_safe
            ),
            [],
        )
        self.assertEqual(
            module.find_forbidden_production_tokens(
                "crates/mi-macos/src/antigravity_ax_labels.rs", session_search
            ),
            [],
        )

    def test_unregistered_bilingual_label_sets_guard(self):
        good_src = """
pub const SET_A: BilingualLabelSet = BilingualLabelSet { key: "a", en: &["A"], zh: &["甲"] };
pub const SET_B: BilingualLabelSet = BilingualLabelSet { key: "b", en: &["B"], zh: &["乙"] };

pub const ALL_BILINGUAL_LABEL_SETS: &[&BilingualLabelSet] = &[
    &SET_A,
    &SET_B,
];

#[cfg(test)]
mod tests {
    pub const TEST_ONLY: BilingualLabelSet = BilingualLabelSet { key: "t", en: &["T"], zh: &["测"] };
}
"""
        self.assertEqual(module.find_unregistered_bilingual_label_sets(good_src), [])

        missing_src = """
pub const SET_A: BilingualLabelSet = BilingualLabelSet { key: "a", en: &["A"], zh: &["甲"] };
pub const FORGOTTEN_SET: BilingualLabelSet = BilingualLabelSet { key: "f", en: &["F"], zh: &["遗"] };

pub const ALL_BILINGUAL_LABEL_SETS: &[&BilingualLabelSet] = &[
    &SET_A,
];
"""
        violations = module.find_unregistered_bilingual_label_sets(missing_src)
        self.assertEqual(len(violations), 1)
        self.assertIn("FORGOTTEN_SET", violations[0])
        self.assertIn("ALL_BILINGUAL_LABEL_SETS", violations[0])

        no_registry_src = """
pub const SET_A: BilingualLabelSet = BilingualLabelSet { key: "a", en: &["A"], zh: &["甲"] };
"""
        no_registry_violations = module.find_unregistered_bilingual_label_sets(no_registry_src)
        self.assertEqual(len(no_registry_violations), 1)
        self.assertIn("ALL_BILINGUAL_LABEL_SETS", no_registry_violations[0])

    def test_untranslated_managed_error_codes_guard(self):
        good_i18n = """
pub const CORE_EN_TABLE: &[(&str, &str)] = &[
    ("已就绪", "Ready"),
    (
        "目标窗口已变化",
        "Target window changed",
    ),
];

fn localize_managed_error_segment(segment: &str, locale: ResolvedLocale) -> String {
    let known_zh = match segment {
        "ready" => Some("已就绪"),
        "changed_a" | "changed_b" => {
            Some("目标窗口已变化")
        }
        _ => None,
    };
    known_zh.unwrap_or(segment).to_string()
}

#[cfg(test)]
mod tests {
    fn dummy() {
        let _ = match "x" {
            "x" => Some("测试专用未翻译文案"),
            _ => None,
        };
    }
}
"""
        self.assertEqual(module.find_untranslated_managed_error_codes(good_i18n), [])

        missing_i18n = """
pub const CORE_EN_TABLE: &[(&str, &str)] = &[
    ("已就绪", "Ready"),
    ("英文值不能当键", "Target window changed"),
];

fn localize_managed_error_segment(segment: &str, locale: ResolvedLocale) -> String {
    let known_zh = match segment {
        "ready" => Some("已就绪"),
        "new_code" => Some("新增错误但漏翻英文"),
        "multiline_code" => {
            Some("Target window changed")
        }
        _ => None,
    };
    known_zh.unwrap_or(segment).to_string()
}
"""
        violations = module.find_untranslated_managed_error_codes(missing_i18n)
        self.assertEqual(len(violations), 2)
        self.assertTrue(any("新增错误但漏翻英文" in v for v in violations))
        self.assertTrue(any("Target window changed" in v for v in violations))
        self.assertTrue(all("CORE_EN_TABLE" in v for v in violations))
