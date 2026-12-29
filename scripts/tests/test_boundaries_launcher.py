import hashlib
import importlib.machinery
import importlib.util
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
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
        for rel, sample in (
            ("docs/note.md", "see .scratch/input-study/foo"),
            ("docs/note.md", "/Applications/input.app"),
            ("docs/note.md", "app." + "asar"),
            ("docs/note.md", "dist-" + "electron/main/index.js"),
            ("docs/note.md", "K:13730"),
            ("docs/note.md", "ev_" + "0" * 64),
            ("docs/note.md", "0x420742ac"),
            ("crates/mi-core/src/a.rs", "wl_lights." + "cpp"),
            ("crates/mi-core/src/a.rs", "/dev/cu.usbmodem" + "11401"),
            ("docs/note.md", "de:ad:" + "be:ef:ca:fe"),
            ("docs/note.md", "firmware-1794634846067366000-95189"),
            ("scripts/release.sh", "notarytool --keychain-profile xw-notary"),
            ("scripts/release-macos", "micro-input-notary"),
            ("docs/note.md", ".scratch/qa-runs/1735689600-123"),
        ):
            self.assertTrue(module.find_clean_room_leaks(rel, sample), sample)

        synthetic_sha1 = "deadbeef" * 5
        synthetic_sha1_digest = hashlib.sha256(b"mi-cleanroom-v1:" + synthetic_sha1.encode("ascii")).hexdigest()
        synthetic_sha256 = "cafebabe12345678" + "0" * 48
        synthetic_sha256_digest = hashlib.sha256(b"mi-cleanroom-v1:" + synthetic_sha256[:16].encode("ascii")).hexdigest()
        self.assertTrue(
            module.find_clean_room_leaks("docs/note.md", synthetic_sha1.upper(), extra_sha1_digests=[synthetic_sha1_digest])
        )
        self.assertTrue(
            module.find_clean_room_leaks(
                "crates/mi-core/src/a.rs",
                "0x" + synthetic_sha256,
                extra_sha256_prefix_digests=[synthetic_sha256_digest],
            )
        )

        for rel, allowed in (
            ("scripts/release-macos", "macos-notary submit"),
            ("README.md", "/dev/cu.usbmodem-test-101"),
            ("crates/mi-macos/src/scenarios.rs", "macs 02:00:5e:10:00:01 aa:bb:cc:dd:ee:ff oid 00:11:22:33:44:55:66"),
            ("skills/verify-micro-input/SKILL.md", ".scratch/qa-runs/<timestamp>-<pid>/"),
        ):
            self.assertEqual(module.find_clean_room_leaks(rel, allowed), [])

    def test_hardcoded_user_path_scan(self):
        self.assertTrue(module.find_hardcoded_user_paths("scripts/a.py", 'p = "/Users/' + 'alice/dev"'))
        self.assertEqual(
            module.find_hardcoded_user_paths("docs/a.md", "/Users/example/a /Users/test/b /Users/Shared/c /Users/private/d"),
            [],
        )

    def test_ffi_guard_and_export_allowlist(self):
        ffi_edge_cases = r'''
// #[no_mangle] pub extern "C" fn commented_out() {}
#[unsafe(no_mangle)]
pub extern "C" fn spoofed_str<'a>(_: &'a u8) {
    let _ = "ffi_guard(";
    // ffi_guard(
    let _brace = "{";
}

#[no_mangle]
pub unsafe extern "C" fn guarded_ok<'a>(_x: &'a u8) -> i32 {
    let _c = '\'';
    ffi_guard(-1, "guarded_ok", || 0)
}
'''
        self.assertEqual(
            module.find_unguarded_ffi_entrypoints("crates/mi-ffi/src/lib.rs", ffi_edge_cases),
            ["spoofed_str"],
        )

        expected_fns = sorted(module._EXPECTED_FFI_EXPORTS)
        exact_src = "\n".join(
            f'#[no_mangle]\npub unsafe extern "C" fn {name}() {{ ffi_guard((), "{name}", || {{}}); }}'
            for name in expected_fns
        )
        with_test_only = exact_src + '\n#[cfg(test)]\nmod tests { #[no_mangle] pub extern "C" fn test_only() {} }\n'
        self.assertEqual(module.find_ffi_export_surface_violations({"crates/mi-ffi/src/lib.rs": with_test_only}), [])

        extra = module.find_ffi_export_surface_violations({
            "crates/mi-ffi/src/lib.rs": exact_src,
            "crates/mi-ffi/src/extra.rs": '#[no_mangle]\npub extern "C" fn mi_core_extra() {}',
        })
        self.assertEqual(len(extra), 1)
        self.assertIn("mi_core_extra", extra[0])

        missing = module.find_ffi_export_surface_violations({
            "crates/mi-ffi/src/lib.rs": "\n".join(
                f'#[no_mangle]\npub unsafe extern "C" fn {name}() {{}}'
                for name in expected_fns
                if name != "mi_core_poll_json"
            ),
        })
        self.assertEqual(len(missing), 1)
        self.assertIn("mi_core_poll_json", missing[0])

    def test_crate_isolation_guards(self):
        dirty_transport = """
[package]
name = "mi-transport"
[dependencies]
mi-model = { path = "../mi-model" }
proto_alias = { package = "mi-proto", path = "../mi-proto" }
[target.'cfg(target_os = "macos")'.dependencies]
mi-macos = { path = "../mi-macos" }
"""
        self.assertEqual(len(module.find_transport_dependency_violations(dirty_transport)), 3)
        self.assertEqual(
            module.find_transport_dependency_violations('[package]\nname = "mi-transport"\n[dependencies]\nhidapi = "2"\n'),
            [],
        )

        unix_sample = 'fn prod() { let _ = UnixStream::connect("/tmp/a.sock"); }\n#[cfg(test)]\nmod tests { fn t() { let _ = UnixStream::connect("/tmp/b.sock"); } }\n'
        self.assertTrue(module.find_forbidden_unix_connect("crates/mi-core/src/store.rs", unix_sample))
        self.assertEqual(module.find_forbidden_unix_connect("crates/mi-ipc/src/lib.rs", unix_sample), [])

        self.assertTrue(
            module.find_forbidden_tcp_listener("crates/mi-core/src/store.rs", 'fn f() { let _ = TcpListener::bind("127.0.0.1:0"); }')
        )
        self.assertEqual(
            module.find_forbidden_tcp_listener("crates/mi-core/src/store.rs", '#[cfg(test)]\nmod t { fn f() { let _ = TcpListener::bind("127.0.0.1:0"); } }'),
            [],
        )

        cap_violations = module.find_app_capability_boundary_violations(
            {"app/MicroInput/Sources/MicroInput/MicroInputApp.swift": 'import CoreBluetooth\n// SMJobBless ignored in comment\nlet x = "espflash"'},
            "<plist><dict><key>NSBluetoothAlwaysUsageDescription</key></dict></plist>",
        )
        self.assertEqual(len(cap_violations), 3)

        iso_violations = module.find_crate_isolation_violations(
            '[dependencies]\nespflash = "4"\nserialport = "4"\n',
            '[dependencies]\nuniffi = "0.28"\n',
            'mi-ffi v0.2.0\n├── mi-core feature "qa-runner"\n└── mi-bridge v0.2.0\n',
        )
        self.assertEqual(len(iso_violations), 5)
        self.assertEqual(
            module.find_crate_isolation_violations(
                '[dependencies]\nmi-session = { path = "../mi-session" }\n',
                '[dependencies]\nmi-core = { path = "../mi-core" }\n',
                'mi-ffi v0.2.0\n└── mi-core feature "default"\n',
            ),
            [],
        )

    def test_idle_polling_and_schema_regression_guards(self):
        lsappinfo_bad = 'pub fn f() { let _ = Command::new("/usr/bin/lsappinfo").args(["info"]); }\n'
        lsappinfo_hits = module.find_forbidden_lsappinfo_spawn("crates/mi-macos/src/executor.rs", lsappinfo_bad)
        self.assertEqual(len(lsappinfo_hits), 1)
        self.assertIn("NSRunningApplication", lsappinfo_hits[0])
        self.assertEqual(
            module.find_forbidden_lsappinfo_spawn("crates/mi-macos/src/executor.rs", "#[cfg(test)]\nmod t { " + lsappinfo_bad + " }"),
            [],
        )

        rowid_bad = 'let sql = "SELECT thread_id FROM active_chat_turns GROUP BY thread_id ORDER BY MAX(rowid) DESC";\n'
        rowid_hits = module.find_forbidden_active_chat_turns_rowid("crates/mi-macos/src/codex_sessions.rs", rowid_bad)
        self.assertEqual(len(rowid_hits), 1)
        self.assertIn("observed_at_ms", rowid_hits[0])
        self.assertEqual(
            module.find_forbidden_active_chat_turns_rowid(
                "crates/mi-macos/src/codex_sessions.rs",
                'let sql = "SELECT thread_id FROM active_chat_turns GROUP BY thread_id ORDER BY MAX(observed_at_ms) DESC";\n',
            ),
            [],
        )

        timer_bad = 'let timer = Timer(timeInterval: 0.12, repeats: true) { [weak self] _ in self?.pollHardware() }\n'
        timer_hits = module.find_forbidden_repeating_subsecond_timer("app/MicroInput/Sources/MicroInputUI/CoreBridge.swift", timer_bad)
        self.assertEqual(len(timer_hits), 1)
        self.assertIn("mi_core_next_poll_interval_ms", timer_hits[0])
        self.assertEqual(
            module.find_forbidden_repeating_subsecond_timer(
                "app/MicroInput/Sources/MicroInputUI/CoreBridge.swift",
                'let timer = Timer(timeInterval: interval, repeats: true) { [weak self] _ in self?.pollHardware() }\n',
            ),
            [],
        )

    def test_appkit_only_in_sources_and_tests(self):
        for directory in ("Sources", "Tests"):
            path = f"app/MicroInput/{directory}/Nested/View.swift"
            for token in ("import SwiftUI", "import\tSwiftUI", "import struct SwiftUI.Text",
                          "import /* native */ SwiftUI", "import `SwiftUI`",
                          "import /* a */ struct /* b */ `SwiftUI`.Text", "SwiftUI.Text",
                          "let module = SwiftUI.self", "#if canImport(SwiftUI)",
                          "NSHostingView", "NSHostingController", "NSViewRepresentable"):
                with self.subTest(path=path, token=token):
                    hits = module.find_swiftui_violations(path, f"import AppKit\n{token}\n")
                    self.assertEqual(len(hits), 1)
                    self.assertIn(f"{path}:2:", hits[0])
            self.assertEqual(module.find_swiftui_violations(path, "import AppKit\nclass View: NSView {}"), [])
        self.assertEqual(module.find_swiftui_violations("docs/example.swift", "import SwiftUI"), [])

    def test_optimized_gate_checks_ignored_swift_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            (root / ".gitignore").write_text(".scratch/\nHidden.swift\n")
            (root / "scripts").mkdir()
            script = root / "scripts/check-boundaries.py"
            shutil.copyfile(module.__file__, script)
            for folder in ("Sources", "Tests"):
                path = root / "app/MicroInput" / folder / "Nested/Hidden.swift"
                path.parent.mkdir(parents=True)
                path.write_text("import /* native */ SwiftUI\n")
                subprocess.run(["git", "check-ignore", "-q", str(path)], cwd=root, check=True)
            result = subprocess.run(
                [sys.executable, "-O", str(script)], cwd=root, capture_output=True, text=True
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("MicroInput is AppKit-only", result.stderr)
            for folder in ("Sources", "Tests"):
                self.assertIn(f"app/MicroInput/{folder}/Nested/Hidden.swift:1:", result.stderr)

    def test_raw_accessibility_identifier_guard(self):
        bad_swift = '\n'.join([
            'Button("Connect") {}',
            '    .accessibilityIdentifier("header-connect")',
            'button.setAccessibilityIdentifier("status-bar")',
            'Text("x").accessibilityIdentifier(#"raw-id"#)',
            'Text("y").accessibilityIdentifier(',
            '    "multiline-id"',
            ')',
            'Text("s").accessibilityIdentifier(String("raw"))',
            'Text("t").accessibilityIdentifier(flag ? "a" : "b")',
            'Text("l").accessibility(identifier: "raw")',
            'Text("v").accessibilityIdentifier(rawVar)',
            'Text("p").accessibilityIdentifier(AccessibilityID.lightingTestPreview("auto"))',
            'let interp = "\\(flag ? "/*" : "ok")"',
            'Text("after-interp").accessibilityIdentifier("after-interp")',
            'let rawBlock = #"/* not a comment"#',
            'Text("after-raw").accessibilityIdentifier("after-raw")',
            'let multi = """',
            '/* not a block comment',
            '"""',
            'Text("after-multi").accessibilityIdentifier("after-multi")',
        ])
        hits = module.find_raw_accessibility_identifier(
            "app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift",
            bad_swift,
        )
        self.assertEqual(len(hits), 12, hits)
        self.assertIn("AccessibilityID", hits[0])
        joined_hits = '\n'.join(hits)
        for marker in (
            '"header-connect"',
            '"status-bar"',
            '#"raw-id"#',
            'String("raw")',
            'flag ? "a" : "b"',
            'identifier: "raw"',
            'rawVar',
            '"auto"',
            '"after-interp"',
            '"after-raw"',
            '"after-multi"',
        ):
            self.assertIn(marker, joined_hits)

        good_swift = '\n'.join([
            '// .accessibilityIdentifier("commented-out")',
            '/* button.setAccessibilityIdentifier("block-comment") */',
            'let doc = ".accessibilityIdentifier(\\"inside-string\\")"',
            'let interpComment = "prefix \\(flag ? /* .accessibilityIdentifier("c") */ 1 : 2)"',
            'Button("Connect") {}',
            '    .accessibilityIdentifier(AccessibilityID.headerConnect)',
            '    .accessibilityIdentifier(AccessibilityID.boardKey(slot))',
            'button.setAccessibilityIdentifier(AccessibilityID.statusBarButton)',
        ])
        self.assertEqual(
            module.find_raw_accessibility_identifier(
                "app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift",
                good_swift,
            ),
            [],
        )
        self.assertEqual(
            module.find_raw_accessibility_identifier(
                "app/MicroInput/Sources/MicroInputUI/AccessibilityRegistry.swift",
                bad_swift,
            ),
            [],
        )
        self.assertEqual(
            module.find_raw_accessibility_identifier(
                "app/MicroInput/Tests/MicroInputTests/AccessibilityRegistryTests.swift",
                bad_swift,
            ),
            [],
        )
