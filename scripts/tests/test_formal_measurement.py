"""Require the acceptance transcription to decide the frozen budgets honestly.

The fixtures are raw shapes the hosted jobs produce: one wrapper record per
run, the verifier log beside it, and one metadata document. The positive cases
reach ``pass`` and satisfy the measurement schema. Each negative case changes
one fact, whether a wall time, a timeout, a cover or a missing harness, and
requires the outcome to move rather than be rounded up to a pass.
"""

from __future__ import annotations

import importlib.util
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

from jsonschema import validate

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from measurement_model import MeasurementInputError  # noqa: E402

FIXTURES = SCRIPTS / "tests/fixtures/formal_measurements"
SCHEMA = SCRIPTS.parent / "spec/measurement-record.schema.json"
DATE = "2026-12-11"
PASS_HARNESS = ("ac02-zero_extent_wins.json", "ac02-zero_extent_wins.log")
COVER_HARNESS = ("ac02-unsatisfied_cover.json", "ac02-unsatisfied_cover.log")


# The production manifest path, captured once before any test overrides it.
_ORIGINAL_MANIFEST = None


def measurement(manifest: str = "harness-manifest.json"):
    """Load the transcription script and bind a fixture harness manifest.

    The binder records the production path the first time it runs so the
    per-test ``tearDown`` can restore it; every test that loads the transcriber
    also runs inside a ``ManifestBinding`` that restores the path afterwards.
    """
    global _ORIGINAL_MANIFEST
    spec = importlib.util.spec_from_file_location(
        "formal_measurement", SCRIPTS / "formal_measurement.py"
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules["formal_measurement"] = module
    spec.loader.exec_module(module)
    import measurement_model
    if _ORIGINAL_MANIFEST is None:
        _ORIGINAL_MANIFEST = measurement_model.HARNESS_MANIFEST
    measurement_model.HARNESS_MANIFEST = FIXTURES / manifest
    return module


class ManifestBinding:
    """Restore the production harness manifest after each test.

    A module-level ``tearDownModule`` runs once for the whole module, so a failed
    test could leave the fixture binding in force for the next one. This mixin
    restores it in ``tearDown`` on success and failure alike.
    """

    def tearDown(self) -> None:
        """Restore the manifest binding the test installed."""
        if _ORIGINAL_MANIFEST is not None:
            import measurement_model
            measurement_model.HARNESS_MANIFEST = _ORIGINAL_MANIFEST
        super().tearDown()


def metadata() -> dict:
    """Return the fixture metadata."""
    return json.loads((FIXTURES / "metadata.json").read_text(encoding="utf-8"))


class RawDirectory:
    """A temporary raw directory holding selected fixture files."""

    def __init__(self, *names: str) -> None:
        """Copy the metadata and the named fixture files into a scratch directory."""
        self._directory = tempfile.TemporaryDirectory()
        self.path = Path(self._directory.name)
        for name in ("metadata.json", *names):
            shutil.copy(FIXTURES / name, self.path / name)

    def replace(self, name: str, **changes: object) -> "RawDirectory":
        """Change fields of one copied wrapper record, returning self."""
        document = json.loads((self.path / name).read_text(encoding="utf-8"))
        document.update(changes)
        (self.path / name).write_text(json.dumps(document, indent=2), encoding="utf-8")
        return self

    def __enter__(self) -> "RawDirectory":
        """Return the scratch directory handle for a ``with`` block."""
        return self

    def __exit__(self, *_exc: object) -> None:
        """Remove the scratch directory when the block ends."""
        self._directory.cleanup()


class Ac08Tests(ManifestBinding, unittest.TestCase):
    """AC-08's outcome follows the wall, rlimit and memory budgets."""

    def test_a_within_budget_run_passes_and_validates(self) -> None:
        """The fixture's 2.5 s, 201,029 rlimit and 150 MiB are within budget."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        validate(record, json.loads(SCHEMA.read_text(encoding="utf-8")))
        self.assertEqual(record["outcome"], "pass")
        self.assertEqual(record["control_ids"], ["AC-08"])
        self.assertEqual(
            {workload["id"] for workload in record["workloads"]},
            {
                "verus-wall",
                "verus-rlimit-max-function",
                "verus-rlimit-total",
                "verus-memory-peak",
            },
        )

    def test_a_wall_overrun_is_a_budget_failure(self) -> None:
        """28 s exceeds AC-08's 27 s wall threshold."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            raw.replace("ac08.json", wall_seconds=28.0)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "budget-exceeded")

    def test_a_missing_memory_record_fails(self) -> None:
        """A run with no peak-memory observation cannot pass."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            raw.replace("ac08.json", peak_rss_bytes=None)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")

    def test_a_memory_overrun_is_a_budget_failure(self) -> None:
        """900 MiB exceeds AC-08's 896 MiB memory threshold."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            raw.replace("ac08.json", peak_rss_bytes=900 * 1024 * 1024)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "budget-exceeded")

    def test_a_killed_run_is_resource_exhausted(self) -> None:
        """A hard timeout is not a pass and not a missing record."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            raw.replace("ac08.json", timed_out=True, exit_code=-9)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "resource-exhausted")

    def test_an_empty_timed_out_log_keeps_its_record(self) -> None:
        """A kill before any output is still a measured exhaustion."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            (raw.path / "ac08.log").write_text("", encoding="utf-8")
            raw.replace("ac08.json", timed_out=True, exit_code=-9)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        validate(record, json.loads(SCHEMA.read_text(encoding="utf-8")))
        self.assertEqual(record["outcome"], "resource-exhausted")
        self.assertNotIn(
            "verus-rlimit-max-function",
            {workload["id"] for workload in record["workloads"]},
            "a killed run must not record an invented rlimit",
        )

    def test_a_truncated_timed_out_log_keeps_its_record(self) -> None:
        """A kill in the middle of the JSON is still a measured exhaustion."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            text = (raw.path / "ac08.log").read_text(encoding="utf-8")
            (raw.path / "ac08.log").write_text(
                text[: len(text) // 3], encoding="utf-8"
            )
            raw.replace("ac08.json", timed_out=True, exit_code=-9)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "resource-exhausted")

    def test_a_nonzero_exit_with_a_good_summary_fails(self) -> None:
        """A verifier that reported success but exited non-zero is not a pass."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            raw.replace("ac08.json", exit_code=1)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")

    def test_an_empty_non_timeout_log_keeps_a_failure_record(self) -> None:
        """A launch failure with no log still produces a failure record."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            (raw.path / "ac08.log").write_text("", encoding="utf-8")
            raw.replace("ac08.json", exit_code=127)
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        validate(record, json.loads(SCHEMA.read_text(encoding="utf-8")))
        self.assertNotEqual(record["outcome"], "pass")

    def test_a_completed_run_without_per_function_rlimits_fails(self) -> None:
        """A summary without the per-function JSON cannot support AC-08."""
        with RawDirectory("ac08.json", "ac08.log") as raw:
            (raw.path / "ac08.log").write_text(
                "verification results:: 24 verified, 0 errors\n", encoding="utf-8"
            )
            record = measurement().ac08_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")


class Ac02Tests(ManifestBinding, unittest.TestCase):
    """AC-02's outcome follows the harness and job budgets and the covers."""

    def test_a_verified_harness_passes(self) -> None:
        """A successful harness with its cover satisfied is a pass."""
        with RawDirectory(*PASS_HARNESS) as raw:
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        validate(record, json.loads(SCHEMA.read_text(encoding="utf-8")))
        self.assertEqual(record["outcome"], "pass")
        self.assertIn(
            "kani-zero_extent_wins",
            {workload["id"] for workload in record["workloads"]},
        )

    def test_a_missing_memory_record_fails(self) -> None:
        """A harness with no peak-memory observation cannot pass."""
        with RawDirectory(*PASS_HARNESS) as raw:
            raw.replace("ac02-zero_extent_wins.json", peak_rss_bytes=None)
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")

    def test_required_unwinding_assertions_must_be_echoed(self) -> None:
        """A run that cannot show its unwinding bound cannot pass."""
        with RawDirectory(*PASS_HARNESS) as raw:
            log = raw.path / PASS_HARNESS[1]
            log.write_text(
                log.read_text(encoding="utf-8").replace("--unwind 4", ""),
                encoding="utf-8",
            )
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")

    def test_a_metadata_subset_of_the_inventory_is_refused(self) -> None:
        """A metadata list that drops a required harness is not an inventory."""
        data = metadata()
        data["expected_harnesses"] = ["zero_extent_wins"]
        with RawDirectory(*PASS_HARNESS) as raw:
            with self.assertRaises(MeasurementInputError):
                measurement("harness-manifest-cover.json").ac02_record(
                    raw.path, data, DATE
                )

    def test_a_metadata_cover_subset_is_refused(self) -> None:
        """A metadata cover set that drops a manifest cover is refused."""
        data = metadata()
        data["expected_covers"] = {"zero_extent_wins": []}
        with RawDirectory(*PASS_HARNESS) as raw:
            with self.assertRaises(MeasurementInputError):
                measurement().ac02_record(raw.path, data, DATE)

    def test_a_missing_job_time_is_recorded_not_refused(self) -> None:
        """An interrupted job must still transcribe the harnesses it measured.

        Aborting would lose the per-harness observations the raw directory
        already holds, so the record says the job time is absent and cannot
        pass the per-job budget.
        """
        data = metadata()
        data.pop("job_seconds", None)
        with RawDirectory(*PASS_HARNESS) as raw:
            record = measurement().ac02_record(raw.path, data, DATE)
        self.assertEqual(record["outcome"], "missing")
        job = next(
            workload for workload in record["workloads"] if workload["id"] == "kani-job"
        )
        self.assertEqual(
            job["samples"],
            ["not-recorded"],
            "the record must say the job time was not observed, not invent a zero",
        )

    def test_a_manifest_cover_absent_from_the_log_fails(self) -> None:
        """The manifest's declared cover, not the log's own, is enforced."""
        data = metadata()
        data.pop("expected_covers", None)
        with RawDirectory(*PASS_HARNESS) as raw:
            record = measurement("harness-manifest-unmet.json").ac02_record(
                raw.path, data, DATE
            )
        self.assertEqual(record["outcome"], "fail")

    def test_a_missing_harness_record_fails(self) -> None:
        """A raw directory with a subset is missing, not a pass over the subset."""
        with RawDirectory(*PASS_HARNESS) as raw:
            record = measurement("harness-manifest-cover.json").ac02_record(
                raw.path, metadata(), DATE
            )
        self.assertEqual(record["outcome"], "missing")

    def test_an_unsatisfied_cover_fails(self) -> None:
        """A harness that passes while a cover is unsatisfied does not pass."""
        data = metadata()
        data.pop("expected_covers", None)
        with RawDirectory(*PASS_HARNESS, *COVER_HARNESS) as raw:
            record = measurement("harness-manifest-cover.json").ac02_record(
                raw.path, data, DATE
            )
        self.assertEqual(record["outcome"], "fail")

    def test_a_harness_overrun_is_a_budget_failure(self) -> None:
        """A harness above 10 s fails the budget even when it verified."""
        import re

        with RawDirectory(*PASS_HARNESS) as raw:
            log = raw.path / PASS_HARNESS[1]
            log.write_text(
                re.sub(
                    r"Verification Time: [0-9.]+s",
                    "Verification Time: 30s",
                    log.read_text(encoding="utf-8"),
                ),
                encoding="utf-8",
            )
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "budget-exceeded")

    def test_a_missing_harness_record_is_missing(self) -> None:
        """No harness record is ``missing``, which is distinct from a failure."""
        with RawDirectory() as raw:
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "missing")

    def test_a_job_overrun_is_a_budget_failure(self) -> None:
        """A job above 100 s fails even when every harness passed."""
        with RawDirectory(*PASS_HARNESS) as raw:
            over = metadata()
            over["job_seconds"] = 101
            record = measurement().ac02_record(raw.path, over, DATE)
        self.assertEqual(record["outcome"], "budget-exceeded")

    def test_an_unconfirmed_cleanup_cannot_pass(self) -> None:
        """A verifier left running contaminates the record it was measured in.

        The wrapper reports ``cleanup_confirmed`` false when its process group
        outlived the grace period. No observation from that harness is sound,
        so the record is a resource exhaustion rather than a pass.
        """
        with RawDirectory(*PASS_HARNESS) as raw:
            raw.replace(
                "ac02-zero_extent_wins.json",
                timed_out=True,
                cleanup_confirmed=False,
            )
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "resource-exhausted")

    def test_an_unsuccessful_exit_status_fails(self) -> None:
        """A wrapper that exited non-zero cannot pass on its parsed blocks."""
        with RawDirectory(*PASS_HARNESS) as raw:
            raw.replace("ac02-zero_extent_wins.json", exit_code=2)
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")

    def test_a_startup_failure_is_not_a_zero_second_sample(self) -> None:
        """A wrapper that never started its tool must not publish 0.0 seconds.

        The launch record carries no timing tool's observation, so its
        ``wall_seconds`` is zero. Transcribing that as a harness-time sample
        would invent a measurement; it must be recorded as absent and fail.
        """
        with RawDirectory(*PASS_HARNESS) as raw:
            raw.replace(
                "ac02-zero_extent_wins.json",
                error="No such file or directory: '/usr/bin/time'",
                wall_seconds=0.0,
            )
            record = measurement().ac02_record(raw.path, metadata(), DATE)
            workload = next(
                sample
                for sample in record["workloads"]
                if sample["id"] == "kani-zero_extent_wins"
            )
        self.assertEqual(record["outcome"], "fail")
        self.assertEqual(
            workload["samples"],
            ["not-recorded"],
            "the launch failure must be recorded as an absent sample",
        )

    def test_the_block_must_name_the_required_harness(self) -> None:
        """A log copied under another harness's name is not that harness's run."""
        with RawDirectory(*PASS_HARNESS) as raw:
            (raw.path / "ac02-scalar_is_one.json").write_text(
                (raw.path / "ac02-zero_extent_wins.json").read_text(
                    encoding="utf-8"
                ),
                encoding="utf-8",
            )
            (raw.path / "ac02-scalar_is_one.log").write_text(
                (raw.path / "ac02-zero_extent_wins.log").read_text(
                    encoding="utf-8"
                ),
                encoding="utf-8",
            )
            (raw.path / "ac02-zero_extent_wins.json").unlink()
            (raw.path / "ac02-zero_extent_wins.log").unlink()
            record = measurement("harness-manifest-scalar.json").ac02_record(
                raw.path, metadata(), DATE
            )
        self.assertEqual(record["outcome"], "fail")

    def test_a_log_with_two_blocks_is_rejected(self) -> None:
        """One `--exact` run reports one block; a second could lend its time."""
        with RawDirectory(*PASS_HARNESS) as raw:
            log = raw.path / PASS_HARNESS[1]
            log.write_text(
                log.read_text(encoding="utf-8") * 2, encoding="utf-8"
            )
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertEqual(record["outcome"], "fail")

    def test_a_missing_harness_keeps_an_observed_timeout(self) -> None:
        """A missing record must not erase another harness's exhaustion."""
        with RawDirectory(*PASS_HARNESS) as raw:
            raw.replace("ac02-zero_extent_wins.json", timed_out=True)
            record = measurement("harness-manifest-cover.json").ac02_record(
                raw.path, metadata(), DATE
            )
        self.assertEqual(record["outcome"], "resource-exhausted")
        self.assertIn(
            "kani-missing",
            {workload["id"] for workload in record["workloads"]},
            "the record must still name the harness it never ran",
        )

    def test_an_absent_inventory_falls_back_to_the_manifest(self) -> None:
        """A metadata document without a list must not mean "no harnesses"."""
        data = metadata()
        data.pop("expected_harnesses", None)
        names = measurement()._inventory(data)
        self.assertEqual(
            names,
            ["zero_extent_wins"],
            "the authoritative manifest must supply the inventory",
        )

    def test_an_empty_inventory_falls_back_to_the_manifest(self) -> None:
        """An empty list is absent evidence, not evidence of an empty set."""
        data = metadata()
        data["expected_harnesses"] = []
        names = measurement()._inventory(data)
        self.assertEqual(
            names,
            ["zero_extent_wins"],
            "the manifest must replace an empty list",
        )

    def test_each_harness_records_its_peak_memory(self) -> None:
        """The memory budget the record checks must be visible in the record."""
        with RawDirectory(*PASS_HARNESS) as raw:
            record = measurement().ac02_record(raw.path, metadata(), DATE)
        self.assertIn(
            "kani-zero_extent_wins-memory",
            {workload["id"] for workload in record["workloads"]},
            "a harness with a memory observation must record it",
        )


if __name__ == "__main__":
    unittest.main()