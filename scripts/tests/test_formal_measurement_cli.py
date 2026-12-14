"""Exercise the acceptance transcription through its command entry point.

`main()` decides whether to transcribe AC-08 or AC-02 and passes the resolved
inventory to the AC-02 transcriber. A subset of harness records must not be
transcribed as a pass over that subset: the resolved inventory disagrees with
the raw set, so the CLI has to produce a `missing` record rather than a pass or
an exception. These cases call `main()` directly, which the unit-level cases in
`test_formal_measurement` do not.

The shared loader, raw-directory builder and manifest-restoring base live in
:mod:`formal_measurement_fixtures`.
"""

from __future__ import annotations

import contextlib
import io
import json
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

DATE = "2026-12-11"
PASS_HARNESS = ("ac02-zero_extent_wins.json", "ac02-zero_extent_wins.log")


def run_cli(raw: Path, *, manifest: str = "harness-manifest.json") -> dict:
    """Run the transcription's `main()` and return the single record it prints."""
    captured = io.StringIO()
    module = measurement(manifest)
    with contextlib.redirect_stdout(captured):
        module.main(raw=raw, date=DATE, output=raw, write=False)
    printed = [line for line in captured.getvalue().splitlines() if line.strip()]
    return json.loads("\n".join(printed))


class CliInventoryTests(ManifestBinding):
    """The CLI must resolve the inventory rather than trust the raw directory."""

    def test_a_complete_set_passes_through_the_cli(self) -> None:
        """A full raw directory transcribes to a passing AC-02 record."""
        with RawDirectory(*PASS_HARNESS) as raw:
            record = run_cli(raw.path)
        self.assertEqual(record["outcome"], "pass")
        self.assertEqual(record["control_ids"], ["AC-02"])

    def test_a_subset_is_missing_through_the_cli(self) -> None:
        """One harness of a two-harness inventory is `missing`, not a pass.

        The manifest names two harnesses while the raw directory holds one
        record, so a per-file loop would transcribe a pass over the subset. The
        CLI passes the resolved inventory, so the record must report the gap
        and name the harness it never ran.
        """
        with RawDirectory(*PASS_HARNESS) as raw:
            record = run_cli(raw.path, manifest="harness-manifest-cover.json")
        self.assertEqual(
            record["outcome"],
            "missing",
            "a raw directory short of the inventory must not pass",
        )
        self.assertIn(
            "kani-missing",
            {workload["id"] for workload in record["workloads"]},
            "the record must still name the harness it never ran",
        )


if __name__ == "__main__":
    unittest.main()
