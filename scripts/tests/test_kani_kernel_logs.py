"""Decide the kernel subject's committed Kani logs against its manifest.

The logs are real captures of the five harnesses in
``tools/verifier-fixtures/kani-kernel``. Each run verified with unwinding
assertions on, every named cover satisfied, and its verification time recorded.
This test replays each log through the Kani parser and decision rules, so a
harness that silently stops covering an arm, or a log replaced by a weaker run,
fails here rather than only in a hosted job.

The manifest mutation is the negative control: a cover the log never reached
must be reported unsatisfied even though the harness itself verified.
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from docs_validation.kani_log import (  # noqa: E402
    FULL_PROFILE,
    SATISFIED,
    VERIFIED,
    decide,
    manifest_from_document,
    parse,
)

ROOT = SCRIPTS.parent
FIXTURE = ROOT / "tools/verifier-fixtures/kani-kernel"
VERIFICATION_TIME = re.compile(r"(?m)^Verification Time: (?P<seconds>\d+(?:\.\d+)?)s$")
AC02_HARNESS_SECONDS = 10


def manifest() -> object:
    """Return the committed kernel subject manifest."""
    return manifest_from_document(
        json.loads((FIXTURE / "harness-manifest.json").read_text(encoding="utf-8"))
    )


def log_for(harness: str) -> str:
    """Return the committed log for one fully-qualified harness name."""
    short = harness.split("::")[-1]
    return (FIXTURE / "logs" / f"{short}.log").read_text(encoding="utf-8")


class LogDecisionTests(unittest.TestCase):
    """Every committed harness log is a genuine verification of its covers."""

    def test_every_harness_verifies_with_its_covers_satisfied(self) -> None:
        """A successful run, every cover satisfied, and a full-profile mode."""
        for harness in manifest().claims:
            with self.subTest(harness=harness.name):
                decision = decide(
                    parse(log_for(harness.name)), manifest().select([harness.name])
                )
                self.assertEqual(decision.outcome, VERIFIED)
                self.assertEqual(
                    set(decision.witness_statuses), {SATISFIED} if decision.witness_statuses else set()
                )
                self.assertEqual(decision.run_mode, FULL_PROFILE)

    def test_every_verification_time_is_within_the_harness_budget(self) -> None:
        """Each harness's reported verification time is at most 10 s."""
        for harness in manifest().claims:
            with self.subTest(harness=harness.name):
                match = VERIFICATION_TIME.search(log_for(harness.name))
                self.assertIsNotNone(match, "the log must report a verification time")
                seconds = float(match["seconds"])
                self.assertLessEqual(
                    seconds,
                    AC02_HARNESS_SECONDS,
                    f"{harness.name} took {seconds} s, above the AC-02 harness budget",
                )

    def test_every_declared_cover_is_reached(self) -> None:
        """A cover declared by the manifest must appear in its harness's log."""
        for harness in manifest().claims:
            decision = decide(
                parse(log_for(harness.name)), manifest().select([harness.name])
            )
            self.assertEqual(
                len(decision.witness_statuses),
                len(harness.covers),
                f"{harness.name}: the decision must map every declared cover",
            )

    def test_a_cover_the_log_never_reached_is_unsatisfied(self) -> None:
        """The negative control: an extra declared cover cannot pass by silence."""
        document = json.loads(
            (FIXTURE / "harness-manifest.json").read_text(encoding="utf-8")
        )
        first = document["harnesses"][0]
        first["covers"].append("a cover no run reached")
        mutated = manifest_from_document(document)
        decision = decide(
            parse(log_for(first["name"])), mutated.select([first["name"]])
        )
        self.assertIn("unsatisfied", decision.witness_statuses)


class ManifestBindingTests(unittest.TestCase):
    """The manifest binds the exact sources its harnesses check."""

    def test_every_source_digest_matches_the_file(self) -> None:
        """A source edit without a manifest update must fail here."""
        document = json.loads(
            (FIXTURE / "harness-manifest.json").read_text(encoding="utf-8")
        )
        for source in document["sources"]:
            with self.subTest(source=source["path"]):
                digest = hashlib.sha256((ROOT / source["path"]).read_bytes()).hexdigest()
                self.assertEqual(digest, source["sha256"])


if __name__ == "__main__":
    unittest.main()