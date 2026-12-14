"""Require the transcription to refuse records its observation cannot support.

These cases sit beside :mod:`test_formal_measurement` because the primary file
is at the repository's 400-line limit. They cover the two guards the records
added later: a run may only claim the registered runner class it observed, and
a launch failure must be recorded as an absent observation rather than
published as a zero-second run.

The shared harness loader, raw-directory builder and manifest-restoring base
live in :mod:`formal_measurement_fixtures`.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from formal_measurement_fixtures import (
    ManifestBinding,
    RawDirectory,
    measurement,
    metadata,
)

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from measurement_model import MeasurementInputError  # noqa: E402

DATE = "2026-12-11"


class RunnerClassTests(ManifestBinding):
    """The record may only claim the machine class it actually observed."""

    def test_a_different_observed_thread_count_is_refused(self) -> None:
        """A run with another thread count cannot claim the calibrated class."""
        data = metadata()
        data["threads"] = 8
        with RawDirectory("ac08.json", "ac08.log") as raw:
            with self.assertRaises(MeasurementInputError):
                measurement().ac08_record(raw.path, data, DATE)

    def test_an_absent_thread_count_is_refused(self) -> None:
        """No observation is not the registered class either."""
        data = metadata()
        data.pop("threads", None)
        with RawDirectory("ac08.json", "ac08.log") as raw:
            with self.assertRaises(MeasurementInputError):
                measurement().ac08_record(raw.path, data, DATE)

    def test_the_registered_class_still_renders(self) -> None:
        """The guard must admit the class the hosted job really is."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["hardware"]["threads"], 4)


class Ac08StartupTests(ManifestBinding):
    """An AC-08 run whose verifier never started observed no wall time."""

    def test_a_startup_failure_is_not_a_zero_second_sample(self) -> None:
        """The launch record carries no ``ac08.log`` and a zero wall time.

        The transcription must record the launch failure and fail, not publish
        a zero-second run or raise on the absent log.
        """
        with RawDirectory("ac08.json") as raw:
            raw.replace(
                "ac08.json",
                error="No such file or directory: '/usr/bin/time'",
                wall_seconds=0.0,
            )
            record = measurement().ac08_record(raw.path, metadata(), DATE)
            wall = next(
                workload
                for workload in record["workloads"]
                if workload["id"] == "verus-wall"
            )
        self.assertEqual(record["outcome"], "fail")
        self.assertEqual(
            wall["samples"],
            ["not-recorded"],
            "the launch failure must be recorded as an absent sample",
        )
        self.assertIn(
            "No such file or directory: '/usr/bin/time'",
            wall["description"],
            "the record must carry the launch error, not just an absent sample",
        )


class Ac02LaunchErrorTests(ManifestBinding):
    """A launch error's text must not decide a budget or resource outcome."""

    def _record(self, error: str) -> dict:
        """Transcribe a run whose only harness failed to start with `error`."""
        with RawDirectory("ac02-zero_extent_wins.json", "ac02-zero_extent_wins.log") as raw:
            raw.replace("ac02-zero_extent_wins.json", error=error, wall_seconds=0.0)
            return measurement().ac02_record(raw.path, metadata(), DATE)

    def test_an_error_mentioning_timed_out_is_not_resource_exhausted(self) -> None:
        """`timed out` in a launch message is text, not an observed timeout."""
        record = self._record("could not spawn /usr/bin/time: timed out")
        self.assertEqual(
            record["outcome"],
            "fail",
            "a launch error's wording must not produce a resource outcome",
        )

    def test_an_error_mentioning_exceeded_is_not_budget_exceeded(self) -> None:
        """`exceeded` in a launch message is text, not an observed overrun."""
        record = self._record("argument list exceeded the kernel limit")
        self.assertEqual(
            record["outcome"],
            "fail",
            "a launch error's wording must not produce a budget outcome",
        )


if __name__ == "__main__":
    unittest.main()
