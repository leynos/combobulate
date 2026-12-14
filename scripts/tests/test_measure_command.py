"""Keep a timed-out measurement from leaving its workload running.

The acceptance wrapper runs ``/usr/bin/time``, which forks the measured
command. A timeout that kills only the wrapper would return a timeout record
while the verifier and its solver children keep running, contaminating the
next harness's measurement. These tests use a small stand-in for
``/usr/bin/time`` so they exercise the wrapper's own process-group handling
without depending on GNU time being installed.
"""

from __future__ import annotations

import importlib.util
import json
import shlex
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))


def measurement():
    """Load the measurement wrapper by path, as the uv script it is."""
    spec = importlib.util.spec_from_file_location(
        "measure_command", SCRIPTS / "measure_command.py"
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules["measure_command"] = module
    spec.loader.exec_module(module)
    return module


def stand_in_time(directory: Path, report: str = "") -> Path:
    """Write a tiny stand-in for ``/usr/bin/time`` that execs its command.

    ``report`` is written to the ``-o`` path before the command runs, so a
    test can exercise the parser without depending on GNU time being installed.
    """
    path = directory / "time"
    lines = ["#!/bin/sh"]
    if report:
        payload = directory / "time.report"
        payload.write_text(report, encoding="utf-8")
        lines.append('cat "' + str(payload) + '" > "$3"')
    lines.extend(['shift 3', 'exec "$@"'])
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    path.chmod(0o755)
    return path


def is_running(pid: int) -> bool:
    """Report whether ``pid`` is a live process rather than a zombie."""
    try:
        state = Path(f"/proc/{pid}/stat").read_text(encoding="utf-8").split()[2]
    except (FileNotFoundError, IndexError, ProcessLookupError):
        return False
    return state != "Z"


class TimeoutTests(unittest.TestCase):
    """The timed-out workload must not survive the record."""

    def test_a_timeout_kills_the_measured_process_group(self) -> None:
        """The verifier's child must be gone when ``run`` returns."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root))
            pidfile = root / "child.pid"
            request = module.RunRequest(
                command=[
                    "/bin/sh",
                    "-c",
                    f"sleep 30 & echo $! > {shlex.quote(str(pidfile))}; wait",
                ],
                record_path=root / "record.json",
                log_path=root / "run.log",
                timeout_seconds=1,
                memory_limit_bytes=None,
            )
            result = module.run(request)
            self.assertTrue(result["timed_out"], "the run must be a timeout")
            child = int(pidfile.read_text(encoding="utf-8").strip())
            self.assertFalse(
                is_running(child),
                "the measured child must already be stopped when run() returns",
            )

    def test_a_fast_command_keeps_its_exit_status(self) -> None:
        """A command that finishes before the deadline is not a timeout."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root))
            request = module.RunRequest(
                command=["/bin/true"],
                record_path=root / "record.json",
                log_path=root / "run.log",
                timeout_seconds=5,
                memory_limit_bytes=None,
            )
            result = module.run(request)
            self.assertFalse(result["timed_out"], "a fast command is not a timeout")
            self.assertEqual(result["exit_code"], 0, "the exit status must survive")


class TimeReportTests(unittest.TestCase):
    """The memory and status facts must come from the report, not a guess."""

    def test_a_report_yields_its_recorded_facts(self) -> None:
        """Kilobytes become bytes, and the exit status is read as an integer."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "run.time"
            report.write_text(
                "\tCommand being timed: \"true\"\n"
                "\tElapsed (wall clock) time (h:mm:ss or m:ss): 0:02.51\n"
                "\tMaximum resident set size (kbytes): 4096\n"
                "\tExit status: 0\n",
                encoding="utf-8",
            )
            facts = module.parse_time_report(report)
        self.assertEqual(
            facts,
            {
                "peak_rss_bytes": 4096 * 1024,
                "time_report_wall": "0:02.51",
                "time_report_exit": 0,
            },
            "every recorded fact must be parsed, with kilobytes converted",
        )

    def test_a_missing_report_yields_no_facts(self) -> None:
        """A killed child leaves no report; the wrapper must not invent one."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            facts = module.parse_time_report(Path(directory) / "absent.time")
        self.assertEqual(
            facts, {}, "an absent report must yield no memory or status fact"
        )

    def test_an_unrelated_report_line_is_ignored(self) -> None:
        """Only the three recorded facts are read, so noise cannot mislead."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "run.time"
            report.write_text(
                "\tMaximum resident set size (kbytes): 1024\n"
                "\tPercent of CPU this job got: 99%\n",
                encoding="utf-8",
            )
            facts = module.parse_time_report(report)
        self.assertEqual(
            set(facts), {"peak_rss_bytes"}, "an unrelated line must not be recorded"
        )


class CleanupTests(unittest.TestCase):
    """A leaked process group must be a distinguishable, recorded outcome."""

    def test_unconfirmed_cleanup_is_recorded_and_exits_distinctly(self) -> None:
        """A group that will not stop must leave a record and a unique status."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root))
            record_path = root / "record.json"
            confirmed = module.terminate

            def unconfirmed(process: subprocess.Popen, grace_seconds: float = 5.0) -> bool:
                """Kill the group for hygiene, then report the confirmation lost."""
                confirmed(process, grace_seconds)
                return False

            module.terminate = unconfirmed
            try:
                status = module.measure(
                    ["/bin/sh", "-c", "sleep 30"],
                    record=record_path,
                    timeout=0.5,
                    log=root / "run.log",
                    memory_limit=None,
                )
            finally:
                module.terminate = confirmed
            record = json.loads(record_path.read_text(encoding="utf-8"))
        self.assertEqual(
            status,
            module.CLEANUP_FAILURE_STATUS,
            "failed cleanup must not look like an ordinary verifier failure",
        )
        self.assertTrue(record["timed_out"], "the run reached its timeout")
        self.assertFalse(
            record["cleanup_confirmed"],
            "the record must say cleanup was not confirmed",
        )
        self.assertGreater(
            record["wall_seconds"], 0.0, "the available observations must survive"
        )

    def test_a_confirmed_timeout_records_its_measurements(self) -> None:
        """A timeout that stops cleanly keeps its observations."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root))
            record_path = root / "record.json"
            module.measure(
                ["/bin/sh", "-c", "sleep 30"],
                record=record_path,
                timeout=0.5,
                log=root / "run.log",
                memory_limit=None,
            )
            record = json.loads(record_path.read_text(encoding="utf-8"))
        self.assertTrue(record["timed_out"], "the run reached its timeout")
        self.assertTrue(
            record["cleanup_confirmed"],
            "a stopped process group is confirmed cleanup",
        )


class TerminateTests(unittest.TestCase):
    """The grace period bounds the whole cleanup, not only the polling."""

    def test_terminate_reports_a_group_that_was_killed(self) -> None:
        """A child in its own session is gone when terminate returns true."""
        module = measurement()
        process = subprocess.Popen(["/bin/sleep", "30"], start_new_session=True)
        self.assertTrue(module.terminate(process), "the group must be confirmed gone")
        self.assertFalse(is_running(process.pid), "the direct child must be reaped")

    def test_the_grace_period_bounds_the_direct_child_wait(self) -> None:
        """Cleanup of a killed leader must finish inside a bounded grace."""
        module = measurement()
        process = subprocess.Popen(["/bin/sleep", "30"], start_new_session=True)
        started = time.monotonic()
        try:
            confirmed = module.terminate(process, grace_seconds=0.2)
        finally:
            process.kill()
            process.wait()
        elapsed = time.monotonic() - started
        self.assertTrue(confirmed, "a killed leader is reaped within the grace")
        self.assertLess(
            elapsed, 3.0, "cleanup must finish well inside a bounded grace period"
        )


class LimitTests(unittest.TestCase):
    """The address-space limit is applied in the child, or not at all."""

    def test_no_limit_yields_no_hook(self) -> None:
        """An unset limit must not install a pre-exec hook."""
        module = measurement()
        self.assertIsNone(module.limit_memory(None))

    def test_a_limit_yields_a_hook_that_sets_the_child_limit(self) -> None:
        """The hook must set RLIMIT_AS for the child that executes it.

        The hook runs in the forked child, so it is exercised directly here
        rather than through a subshell: calling it in this process would lower
        the test runner's own limit.
        """
        module = measurement()
        hook = module.limit_memory(8 * 1024 * 1024)
        self.assertTrue(callable(hook), "a set limit must return a hook")
        applied = []
        original = module.resource.setrlimit

        def record(resource_id: int, limits: tuple[int, int]) -> None:
            """Record the request instead of applying it to this process."""
            applied.append((resource_id, limits))

        module.resource.setrlimit = record
        try:
            hook()
        finally:
            module.resource.setrlimit = original
        self.assertEqual(
            applied,
            [(module.resource.RLIMIT_AS, (8 * 1024 * 1024, 8 * 1024 * 1024))],
            "the hook must apply the limit as both soft and hard",
        )


class CgroupTests(unittest.TestCase):
    """The secondary memory observation is read from the path it is given."""

    def test_reading_the_peak_path_yields_bytes(self) -> None:
        """A readable peak file is parsed as an integer byte count."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            peak = Path(directory) / "memory.peak"
            peak.write_text("123456\n", encoding="utf-8")
            self.assertEqual(module.cgroup_peak(peak), 123456)

    def test_an_unreadable_peak_path_yields_none(self) -> None:
        """No observation is reported rather than a guessed zero."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            self.assertIsNone(module.cgroup_peak(Path(directory) / "absent"))


class StartupTests(unittest.TestCase):
    """A command that cannot start leaves a record the transcription can read."""

    def test_a_missing_time_tool_records_the_shape_ac02_reads(self) -> None:
        """Without the timing tool the record must still carry the facts AC-02 reads.

        The wrapper launches ``time``, not the command, so an absent tool is a
        launch failure; the record must say so with the shape the transcriber
        reads rather than inventing a measurement.
        """
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(root / "missing-time")
            record_path = root / "record.json"
            status = module.measure(
                ["/bin/true"],
                record=record_path,
                timeout=5,
                log=root / "run.log",
                memory_limit=None,
            )
            record = json.loads(record_path.read_text(encoding="utf-8"))
        self.assertEqual(status, 127, "a start failure must exit 127")
        self.assertEqual(record["exit_code"], 127, "the record must carry the status")
        self.assertEqual(record["wall_seconds"], 0.0, "no time was observed")
        self.assertIsNone(record["peak_rss_bytes"], "no memory was observed")
        self.assertFalse(record["timed_out"], "a start failure is not a timeout")
        self.assertIn("error", record, "the launch failure must be recorded")

    def test_a_missing_time_tool_still_writes_into_a_new_directory(self) -> None:
        """A launch failure must create the record's directory before writing.

        ``--record raw/ac08.json`` names a directory the workflow has not made
        yet. The missing-tool branch bypasses ``run()``, so without an explicit
        ``mkdir`` the write raises FileNotFoundError and no record survives.
        """
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(root / "missing-time")
            record_path = root / "raw" / "ac08.json"
            status = module.measure(
                ["/bin/true"],
                record=record_path,
                timeout=5,
                memory_limit=None,
            )
            written = record_path.is_file()
            record = json.loads(record_path.read_text(encoding="utf-8")) if written else {}
        self.assertEqual(status, 127, "a start failure must exit 127")
        self.assertTrue(written, "the launch failure must leave its record behind")
        self.assertIn("error", record, "the record must name the launch failure")

    def test_a_command_that_cannot_start_is_measured_not_a_launch_failure(self) -> None:
        """A missing command is `time` reporting 127, not a missing tool.

        ``time`` starts, so the wrapper has observations: a wall time and the
        report's exit status. The record must not take the launch-failure shape,
        whose zero wall time would read as "never ran".
        """
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root, report="\tExit status: 127\n"))
            record_path = root / "record.json"
            status = module.measure(
                ["/bin/definitely-not-a-command"],
                record=record_path,
                timeout=5,
                log=root / "run.log",
                memory_limit=None,
            )
            record = json.loads(record_path.read_text(encoding="utf-8"))
        self.assertEqual(status, 127, "the child's status must be returned")
        self.assertNotIn("error", record, "the tool did start; this is a measurement")
        self.assertEqual(record["exit_code"], 127, "the report's status is recorded")
        self.assertGreater(
            record["wall_seconds"], 0.0, "a started run has a measured wall time"
        )


if __name__ == "__main__":
    unittest.main()
