import importlib.machinery
import importlib.util
import io
import json
import unittest
from unittest.mock import Mock, patch
from pathlib import Path


loader = importlib.machinery.SourceFileLoader("perf_baseline", str(Path(__file__).parents[1] / "perf-baseline"))
spec = importlib.util.spec_from_loader(loader.name, loader)
module = importlib.util.module_from_spec(spec)
loader.exec_module(module)


class PerformanceBaselineTests(unittest.TestCase):
    def test_macos_ps_cpu_time_is_not_read_as_centisecond_seconds(self):
        self.assertEqual(module.parse_ps_cpu_time("0:00.52"), 0.52)
        self.assertEqual(module.parse_ps_cpu_time("0:05.40"), 5.4)
        self.assertEqual(module.parse_ps_cpu_time("1:02:03.04"), 3723.04)
        self.assertEqual(module.parse_ps_cpu_time("2-00:00:01"), 172801.0)

    def test_idle_summary_reports_observed_range(self):
        summary = module.summary([
            {"rss_kb": 100, "cpu_percent": 1.0},
            {"rss_kb": 120, "cpu_percent": 3.0},
        ])
        self.assertEqual(summary, {
            "sample_count": 2,
            "rss_kb_min": 100,
            "rss_kb_max": 120,
            "rss_kb_avg": 110,
            "cpu_percent_min": 1.0,
            "cpu_percent_max": 3.0,
            "cpu_percent_avg": 2.0,
        })

    def test_launcher_timeout_contains_startup_observation_and_stop(self):
        self.assertEqual(module.qa_timeout_for(10), 45)
        self.assertEqual(module.qa_timeout_for(45), 80)
        self.assertEqual(module.qa_timeout_for(120), 155)

    def run_live(self, end, *flags, initial_csw=5):
        start = module._ProcTaskInfo(pti_csw=initial_csw, pti_syscalls_mach=100)
        argv = ["perf-baseline", "--live-pid", "123", "--seconds", "1", *flags]
        with patch("sys.argv", argv), patch("sys.stdout", new_callable=io.StringIO) as output, \
                patch("sys.stderr", new_callable=io.StringIO) as errors, \
                patch.object(module, "machine_metadata", return_value={}), \
                patch.object(module.time, "sleep"), patch.object(module.time, "monotonic", side_effect=[10, 11]), \
                patch.object(module, "read_process", side_effect=[(0, 1024, start), (0.02, 2048, end)]), \
                patch.object(module.subprocess, "Popen", side_effect=FileNotFoundError):
            try:
                module.main()
                code = 0
            except SystemExit as exc:
                code = exc.code
            return code, json.loads(output.getvalue()), errors.getvalue()

    def test_live_doctor_only_attaches_matching_pid(self):
        for pid in (123, 456):
            perf = {"pid": pid, "perf_health": "ok"}
            reply = json.dumps({"result": {"runtime_perf": perf}})
            with patch.object(module.subprocess, "check_output", return_value=reply):
                code, report, _ = self.run_live(module._ProcTaskInfo())
            self.assertEqual(code, 0)
            self.assertEqual(report.get("runtime_perf"), perf if pid == 123 else None)

    def test_live_metrics_at_budget_limits(self):
        end = module._ProcTaskInfo(pti_csw=20, pti_syscalls_mach=250, pti_syscalls_unix=150,
                                   pti_messages_sent=20, pti_faults=50, pti_threadnum=7)
        code, report, _ = self.run_live(end, "--enforce-budget")
        self.assertEqual(code, 0)
        self.assertEqual(report["mode"], "live")
        self.assertEqual(report["app_pid"], 123)
        for key, value in {"csw_per_sec": 15, "mach_syscalls_per_sec": 150,
                           "unix_syscalls_per_sec": 150, "faults_per_sec": 50,
                           "mach_msg_sent_per_sec": 20, "threads": 7, "rss_mb": 2,
                           "cpu_percent": 2}.items():
            self.assertEqual(report["idle"]["samples"][0][key], value)
            self.assertEqual(report["idle"]["summary"][key + "_avg"], value)

    def test_counter_crossing_sign_bit_still_counts_against_budget(self):
        end = module._ProcTaskInfo(pti_csw=2**31 + 10)
        code, report, _ = self.run_live(end, "--enforce-budget", initial_csw=2**31 - 10)
        self.assertEqual(report["idle"]["summary"]["csw_per_sec_avg"], 20)
        self.assertEqual(code, 1)

    def test_budget_reports_all_breaches_only_when_requested(self):
        end = module._ProcTaskInfo(pti_csw=21, pti_faults=51)
        self.assertEqual(self.run_live(end)[0], 0)
        code, _, errors = self.run_live(end, "--enforce-budget")
        self.assertNotEqual(code, 0)
        self.assertIn("csw_per_sec_avg", errors)
        self.assertIn("faults_per_sec_avg", errors)
        self.assertIn("16", errors)
        self.assertNotEqual(self.run_live(None, "--enforce-budget")[0], 0)

    def test_isolated_report_keeps_startup_and_cleanup(self):
        launcher = {"pid": 123, "bundle_id": "com.semanticcraft.microinput.qa", "started_ms": 1,
                    "app_bundle_removed": True, "documents_removed": True, "preferences_removed": True}
        ready = {"pid": 123, "ready_at_unix_ms": 5, "monotonic_ready_ms": 3, "trigger": "qa"}
        with patch.object(Path, "read_text", side_effect=list(map(json.dumps, [launcher, ready, launcher]))), \
                patch.object(module, "machine_metadata", return_value={}), \
                patch.object(module.subprocess, "check_output", return_value=""), \
                patch.object(module.time, "sleep"), \
                patch.object(module, "read_process", return_value=(0, 1024, module._ProcTaskInfo())):
            report = module.baseline(Mock(returncode=0), Path("qa"), 1, 1)
        self.assertEqual(report["mode"], "isolated")
        self.assertTrue(report["cleanup_confirmed"])
        self.assertEqual(report["startup"]["launch_to_workbench_ready_ms"], 4)
        self.assertEqual(report["idle"]["summary"]["faults_per_sec_avg"], 0)
