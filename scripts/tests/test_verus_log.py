"""Decide the committed Verus corpus without running a solver.

The corpus logs are real captures of the pinned release. These tests replay
each one through the parser and decision rules and compare the result with
``expected.json``, then mutate the inputs to show the rules reject a verdict
they were not written for. Nothing here starts a verifier; the corpus is the
evidence that the rules admit the real output.

The registration check reads the same ``expected.json``, so a corpus whose
coverage changes fails both the gate and these tests.
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from docs_validation.verus_log import (  # noqa: E402
    Manifest,
    VerusLogError,
    decide,
    manifest_from_document,
    parse,
)
from docs_validation.verus_log.decide import (  # noqa: E402
    ACCEPTED,
    COUNTEREXAMPLE,
    REJECTED_AS_INTENDED,
    REJECTED_OTHERWISE,
    RESOURCE_EXHAUSTED,
    SKIPPED,
    TOOL_ERROR,
    UNSATISFIED,
    UNSUPPORTED,
    VERIFIED,
)

CORPUS = SCRIPTS / "tests/fixtures/verus_logs"


def manifest() -> Manifest:
    """Return the committed corpus manifest."""
    return manifest_from_document(json.loads((CORPUS / "manifest.json").read_text()))


def control_logs() -> dict:
    """Return each manifest control's parsed log, keyed by its function."""
    return {
        control.function: parse(
            (SCRIPTS.parent / control.log.path).read_text(encoding="utf-8")
        )
        for control in manifest().controls
    }


def expected() -> dict:
    """Return the committed decisions."""
    return json.loads((CORPUS / "expected.json").read_text(encoding="utf-8"))[
        "decisions"
    ]


class CorpusTests(unittest.TestCase):
    """Replay every committed log against its recorded decision."""

    def test_every_committed_log_decides_as_recorded(self) -> None:
        """The parser must reproduce expected.json from the real captures."""
        for name, recorded in expected().items():
            with self.subTest(case=name):
                decision = decide(
                    parse((CORPUS / f"{name}.log").read_text(encoding="utf-8")),
                    manifest(),
                    control_logs(),
                )
                self.assertEqual(decision.outcome, recorded["outcome"])
                self.assertEqual(
                    list(decision.witness_statuses), recorded["witnesses"]
                )
                self.assertEqual(
                    [[required, observed] for required, observed in decision.negative_controls],
                    recorded["controls"],
                )
                self.assertEqual(decision.run_mode, recorded["run_mode"])

    def test_the_corpus_reaches_every_required_class(self) -> None:
        """VO-13's outcome classes and the witness axis must all be present."""
        outcomes = {decision["outcome"] for decision in expected().values()}
        self.assertIn(VERIFIED, outcomes)
        self.assertIn(COUNTEREXAMPLE, outcomes)
        self.assertIn(RESOURCE_EXHAUSTED, outcomes)
        self.assertIn(SKIPPED, outcomes)
        self.assertIn(TOOL_ERROR, outcomes)
        self.assertIn(UNSUPPORTED, outcomes)
        statuses = {
            status
            for decision in expected().values()
            for status in decision["witnesses"]
        }
        self.assertIn(UNSATISFIED, statuses)

    def test_the_verified_capture_names_every_witness(self) -> None:
        """The positive run must verify all three witnesses, not one of them."""
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest(),
            control_logs(),
        )
        self.assertEqual(decision.outcome, VERIFIED)
        self.assertEqual(
            list(decision.witness_statuses), ["satisfied", "satisfied", "satisfied"]
        )


class RuleTests(unittest.TestCase):
    """Mutate one fact at a time and require the decision to move."""

    def test_removing_the_resource_marker_demotes_the_verdict(self) -> None:
        """A budget failure without its marker is not a budget verdict."""
        text = (CORPUS / "resource_exhausted.log").read_text(encoding="utf-8")
        mutated = text.replace("Resource limit (rlimit) exceeded", "solver gave up")
        decision = decide(parse(mutated), manifest(), {})
        self.assertNotEqual(decision.outcome, RESOURCE_EXHAUSTED)

    def test_removing_the_unsupported_marker_demotes_the_verdict(self) -> None:
        """An unsupported construct without its marker is not classified as one."""
        text = (CORPUS / "unsupported.log").read_text(encoding="utf-8")
        mutated = text.replace("does not yet support", "refuses")
        with self.assertRaises(VerusLogError):
            parse(mutated)

    def test_a_partial_run_marks_unselected_witnesses_unsatisfied(self) -> None:
        """A zero-resource entry in a selection run was not verified."""
        decision = decide(
            parse((CORPUS / "skipped.log").read_text(encoding="utf-8")),
            manifest(),
            control_logs(),
        )
        self.assertEqual(decision.outcome, SKIPPED)
        self.assertIn(UNSATISFIED, decision.witness_statuses)
        self.assertIn("satisfied", decision.witness_statuses)

    def test_a_missing_control_log_is_not_run(self) -> None:
        """An unrun control must not be read as a rejection."""
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest(),
            {},
        )
        self.assertIn((True, "not-run"), decision.negative_controls)

    def test_a_verified_control_is_accepted(self) -> None:
        """A control that verifies must be observed as accepted, not rejected."""
        verified = parse((CORPUS / "verified.log").read_text(encoding="utf-8"))
        decision = decide(
            verified,
            manifest(),
            {"mutant_multiply_before_zero": verified},
        )
        self.assertIn((True, ACCEPTED), decision.negative_controls)

    def test_a_budget_failed_control_is_rejected_otherwise(self) -> None:
        """A control that ran out of budget did not establish the defect."""
        budget = parse((CORPUS / "resource_exhausted.log").read_text(encoding="utf-8"))
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest(),
            {"mutant_multiply_before_zero": budget},
        )
        self.assertIn((True, REJECTED_OTHERWISE), decision.negative_controls)

    def test_the_control_is_rejected_as_intended_by_its_counterexample(self) -> None:
        """The committed control log is the rejection the manifest claims."""
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest(),
            control_logs(),
        )
        self.assertIn((True, REJECTED_AS_INTENDED), decision.negative_controls)

    def renamed_manifest(self, name: str) -> Manifest:
        """Return the committed manifest with one control renamed to ``name``."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["controls"] = [dict(document["controls"][0], function=name)]
        return manifest_from_document(document)

    def test_a_control_naming_a_missing_function_is_not_rejected(self) -> None:
        """A manifest cannot borrow another mutant's counterexample."""
        name = "mutant_not_in_the_log"
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            self.renamed_manifest(name),
            {name: parse((CORPUS / "counterexample.log").read_text(encoding="utf-8"))},
        )
        self.assertIn((True, REJECTED_OTHERWISE), decision.negative_controls)

    def test_a_control_with_an_unexpected_diagnostic_is_not_rejected(self) -> None:
        """The declared obligation, not just any counterexample, must appear."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["controls"][0]["expected_failure"] = "c5(seq![a, b, c], limit, r)"
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest_from_document(document),
            {
                "mutant_multiply_before_zero": parse(
                    (CORPUS / "control-multiply_before_zero.log").read_text(
                        encoding="utf-8"
                    )
                )
            },
        )
        self.assertIn((True, REJECTED_OTHERWISE), decision.negative_controls)

    def test_a_control_failing_an_assertion_is_not_rejected(self) -> None:
        """An assertion that quotes the clause is not a postcondition failure."""
        text = (CORPUS / "control-multiply_before_zero.log").read_text(
            encoding="utf-8"
        ).replace("error: postcondition not satisfied", "error: assertion failed")
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest(),
            {"mutant_multiply_before_zero": parse(text)},
        )
        self.assertIn((True, REJECTED_OTHERWISE), decision.negative_controls)

    def test_a_separate_diagnostic_quoting_the_clause_is_not_rejected(self) -> None:
        """The failure kind and the clause must be read from one diagnostic.

        A C2 postcondition failure and a separate diagnostic that happens to
        quote C1 describe two observations. Counting them together would
        report C1 as rejected when only C2 failed.
        """
        name = "mutant_multiply_before_zero"
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["controls"] = [
            dict(document["controls"][0], function=name), *document["controls"][1:]
        ]
        text = (CORPUS / "control-multiply_before_zero.log").read_text(
            encoding="utf-8"
        )
        # Keep a located C2 failure, and leave C1 mentioned only by a
        # diagnostic that is a different failure kind.
        failure = (
            "error: postcondition not satisfied\n"
            "  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:47:9\n"
            "   |\n"
            "47 |         c2(seq![a, b, c], limit, r),\n"
            "   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^ failed this postcondition\n"
        )
        mention = (
            "error: assertion failed\n"
            "  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:46:9\n"
            "   |\n"
            "46 |         c1(seq![a, b, c], limit, r),\n"
            "   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^ failed this assertion\n"
        )
        log = (
            text.split("error:", 1)[0]
            + failure
            + "\n"
            + mention
            + "\nverification results:: 0 verified, 2 errors\n"
        )
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest_from_document(document),
            {name: parse(log)},
        )
        self.assertIn(
            (True, REJECTED_OTHERWISE),
            decision.negative_controls,
            "a diagnostic of a different kind must not supply the clause",
        )

    def test_a_control_diagnostic_without_a_location_is_not_rejected(self) -> None:
        """A located diagnostic names the function it belongs to.

        A postcondition failure with no source location cannot be tied to the
        control, so it is not the rejection the manifest describes.
        """
        text = (
            (CORPUS / "control-multiply_before_zero.log")
            .read_text(encoding="utf-8")
            .replace("  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:46:9\n", "")
        )
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest(),
            {"mutant_multiply_before_zero": parse(text)},
        )
        self.assertIn((True, REJECTED_OTHERWISE), decision.negative_controls)

    def test_a_control_naming_a_successful_mutant_is_not_rejected(self) -> None:
        """A named mutant that did not fail is not counted as rejected."""
        name = "mutant_ignores_limit"
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            self.renamed_manifest(name),
            {name: parse((CORPUS / "counterexample.log").read_text(encoding="utf-8"))},
        )
        self.assertIn((True, REJECTED_OTHERWISE), decision.negative_controls)


class FieldTypeTests(unittest.TestCase):
    """Refuse JSON fields whose types would be silently coerced."""

    def test_a_string_summary_boolean_is_rejected(self) -> None:
        """A string 'false' must not become a whole-crate run."""
        text = json.dumps(
            {
                "verification-results": {
                    "verified": 1,
                    "errors": 0,
                    "is-verifying-entire-crate": "false",
                }
            }
        )
        with self.assertRaises(VerusLogError):
            parse(text)

    def test_a_string_function_boolean_is_rejected(self) -> None:
        """A string 'false' must not become a successful witness."""
        text = json.dumps(
            {
                "verification-results": {
                    "verified": 1,
                    "errors": 0,
                    "is-verifying-entire-crate": True,
                },
                "times-ms": {
                    "smt": {
                        "smt-run-module-times": [
                            {
                                "function-breakdown": [
                                    {
                                        "function": "f",
                                        "success": "false",
                                        "rlimit": 1,
                                        "time-micros": 1,
                                    }
                                ]
                            }
                        ]
                    }
                },
            }
        )
        with self.assertRaises(VerusLogError):
            parse(text)


    def test_a_function_without_its_rlimit_is_rejected(self) -> None:
        """A missing rlimit must not be read as a measured zero."""
        text = json.dumps(
            {
                "verification-results": {
                    "verified": 0,
                    "errors": 1,
                    "is-verifying-entire-crate": True,
                },
                "times-ms": {
                    "smt": {
                        "smt-run-module-times": [
                            {
                                "function-breakdown": [
                                    {
                                        "function": "f",
                                        "success": False,
                                        "time-micros": 1,
                                    }
                                ]
                            }
                        ]
                    }
                },
            }
        )
        with self.assertRaises(VerusLogError):
            parse(text)


class ManifestTests(unittest.TestCase):
    """Keep the manifest binding honest."""

    def test_a_repeated_witness_is_refused(self) -> None:
        """Two entries with one name would claim two obligations from one result."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["witnesses"].append(document["witnesses"][0])
        with self.assertRaisesRegex(ValueError, "repeats the witness"):
            manifest_from_document(document)

    def test_a_short_digest_is_refused(self) -> None:
        """A digest that is not a SHA-256 cannot bind the bytes an adapter reads."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["sources"][0]["sha256"] = "abc"
        with self.assertRaisesRegex(ValueError, "lowercase SHA-256"):
            manifest_from_document(document)

    def test_a_manifest_without_sources_is_refused(self) -> None:
        """The scanner needs at least one source to audit."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["sources"] = []
        with self.assertRaisesRegex(ValueError, "at least one source"):
            manifest_from_document(document)

    def test_a_manifest_without_controls_is_refused(self) -> None:
        """A claim with no negative control fails closed."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        document["controls"] = []
        with self.assertRaisesRegex(ValueError, "at least one negative control"):
            manifest_from_document(document)

    def test_a_control_without_its_failure_is_refused(self) -> None:
        """A control must name the diagnostic it demonstrates."""
        document = json.loads((CORPUS / "manifest.json").read_text())
        del document["controls"][0]["expected_failure"]
        with self.assertRaisesRegex(ValueError, "failure it must demonstrate"):
            manifest_from_document(document)


if __name__ == "__main__":
    unittest.main()