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
import sys
import tempfile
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


def stand_in_time(directory: Path) -> Path:
    """Write a tiny stand-in for ``/usr/bin/time`` that execs its command."""
    path = directory / "time"
    path.write_text("#!/bin/sh\nshift 3\nexec \"$@\"\n", encoding="utf-8")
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
                    f"sleep 30 & echo $! > {pidfile}; wait",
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


class StartupTests(unittest.TestCase):
    """A command that cannot start leaves a record the transcription can read."""

    def test_a_start_failure_records_the_shape_ac02_reads(self) -> None:
        """The failure record must carry the wall and exit facts, not only an error."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(root / "missing-time")
            record_path = root / "record.json"
            with self.assertRaises(SystemExit) as raised:
                module.app(
                    [
                        "--record",
                        str(record_path),
                        "--timeout",
                        "5",
                        "--",
                        "/bin/true",
                    ]
                )
            record = json.loads(record_path.read_text(encoding="utf-8"))
        self.assertEqual(raised.exception.code, 127, "a start failure must exit 127")
        self.assertEqual(record["exit_code"], 127, "the record must carry the status")
        self.assertEqual(record["wall_seconds"], 0.0, "no time was observed")
        self.assertIsNone(record["peak_rss_bytes"], "no memory was observed")
        self.assertFalse(record["timed_out"], "a start failure is not a timeout")


if __name__ == "__main__":
    unittest.main()
