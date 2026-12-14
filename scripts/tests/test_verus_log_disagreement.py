"""Decide logs whose diagnostics disagree with their summary or their clause.

These cases were split out of :mod:`test_verus_log`, which is at the
repository's 400-line limit. They cover the two rules that bind a verdict to
the diagnostics rather than the summary line: a zero-error summary cannot admit
a log that still carries a located failure, and a control's declared clause must
be the source span the compiler marked as failed rather than text quoted
elsewhere in the diagnostic.

The corpus is the same committed set of real captures; nothing here starts a
verifier.
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from docs_validation.verus_log import decide, manifest_from_document, parse  # noqa: E402
from docs_validation.verus_log.decide import (  # noqa: E402
    COUNTEREXAMPLE,
    REJECTED_AS_INTENDED,
    REJECTED_OTHERWISE,
)

CORPUS = SCRIPTS / "tests/fixtures/verus_logs"

_FAILURE = (
    "\nerror: postcondition not satisfied\n"
    "  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:46:9\n"
    "   |\n"
    "46 |         c1(seq![a, b, c], limit, r),\n"
    "   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^ failed this postcondition\n"
)


def manifest() -> object:
    """Return the committed corpus manifest."""
    return manifest_from_document(json.loads((CORPUS / "manifest.json").read_text()))


class SummaryContradictionTests(unittest.TestCase):
    """A summary must not admit a log its own diagnostics contradict."""

    def test_a_zero_error_summary_with_a_located_error_is_not_verified(self) -> None:
        """The summary reports zero errors while a located failure sits above it.

        The diagnostics are the more specific evidence, so the log is a
        counterexample rather than a pass. ``verified.log`` takes its zero-error
        count from the JSON block, so the diagnostic is appended after that
        block and the summary stays the one the parser prefers.
        """
        text = (CORPUS / "verified.log").read_text(encoding="utf-8")
        decision = decide(parse(text + _FAILURE), manifest(), {})
        self.assertEqual(
            decision.outcome,
            COUNTEREXAMPLE,
            "a zero-error summary must not outrank a located diagnostic failure",
        )


class MarkedClauseTests(unittest.TestCase):
    """A control's clause must be the one the compiler underlined."""

    def test_a_clause_quoted_in_a_comment_is_not_the_marked_failure(self) -> None:
        """The diagnostic underlines C2 and quotes C1 only in a trailing comment.

        A C1 control must not borrow that mention: the declared clause has to be
        the source span the compiler marked as failed, and the same log must
        still count as the rejection when C2 is the declared clause.
        """
        name = "mutant_wrapping_product"
        base = json.loads((CORPUS / "manifest.json").read_text())
        declared = dict(base["controls"][1], function=name)
        log = _marked_c2_log(name)

        def verdict(expected_failure: str) -> tuple[tuple[bool, str], ...]:
            """Decide the fixed log against one declared clause."""
            document = dict(base)
            document["controls"] = [
                dict(declared, expected_failure=expected_failure),
                *base["controls"][2:],
            ]
            return decide(
                parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
                manifest_from_document(document),
                {name: parse(log)},
            ).negative_controls

        self.assertIn(
            (True, REJECTED_AS_INTENDED),
            verdict("c2(seq![a, b, c], limit, r)"),
            "the clause the caret row marks is the rejection the control counts",
        )
        self.assertIn(
            (True, REJECTED_OTHERWISE),
            verdict("c1(seq![a, b, c], limit, r)"),
            "a clause quoted in a comment must not satisfy the marked-failure rule",
        )


class FunctionSpanTests(unittest.TestCase):
    """A diagnostic's location must fall in the named control's own function."""

    def test_a_diagnostic_from_another_function_is_not_the_named_control(self) -> None:
        """Two controls can share a clause; the location must still be theirs.

        ``mutant_multiply_before_zero`` and ``mutant_first_extent_only`` both
        declare C1. A mixed log could report the first as measured and failed
        while its C1 diagnostic is located in the second function. With the
        sources supplied, the location falls outside the named function's span,
        so the control is `rejected-otherwise`.
        """
        name = "mutant_multiply_before_zero"
        base = json.loads((CORPUS / "manifest.json").read_text())
        declared = dict(base["controls"][0], function=name)
        # Line 103 is `mutant_first_extent_only` in the mutants source, not the
        # named control (39-76), so the location belongs to another function.
        failure = (
            "error: postcondition not satisfied\n"
            "  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:106:9\n"
            "   |\n"
            "106 |         c1(seq![a, b, c], limit, r),\n"
            "   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^ failed this postcondition\n"
        )
        times = {
            "times-ms": {
                "smt": {
                    "smt-run-module-times": [
                        {"function-breakdown": [{"function": name, "success": False, "rlimit": 1000}]}
                    ]
                }
            },
            "verification-results": {"verified": 0, "errors": 1},
        }
        log = (
            "note: verifying root module (selected functions)\n\n"
            + failure
            + "\nerror: aborting due to 1 previous error\n\n"
            + json.dumps(times)
        )
        sources = {
            "crates/combobulate-kernel/verus/cardinality_mutants.rs": (
                SCRIPTS.parent / "crates/combobulate-kernel/verus/cardinality_mutants.rs"
            ).read_text(encoding="utf-8"),
        }
        document = dict(base)
        document["controls"] = [declared, *base["controls"][1:]]
        decision = decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest_from_document(document),
            {name: parse(log)},
            sources,
        )
        self.assertIn(
            (True, REJECTED_OTHERWISE),
            decision.negative_controls,
            "a diagnostic outside the named function must not count as its rejection",
        )


class MalformedExcerptTests(unittest.TestCase):
    """A source line without the gutter names no span, so it cannot match."""

    def test_a_source_line_without_the_gutter_is_not_the_marked_failure(self) -> None:
        """A malformed excerpt must fail closed, not yield the whole line.

        If the source line under a caret row has no ``|`` gutter, the caret
        columns cannot be aligned to it. Returning the whole line would let a
        clause quoted in a trailing comment satisfy the declared clause; the
        control must stay `rejected-otherwise`.
        """
        name = "mutant_wrapping_product"
        base = json.loads((CORPUS / "manifest.json").read_text())
        declared = dict(base["controls"][1], function=name)
        # The source line is missing the gutter; the caret row still underlines
        # a span, and the line names both C2 (the marked failure) and C1.
        failure = (
            "error: postcondition not satisfied\n"
            "  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:85:9\n"
            "85         c2(seq![a, b, c], limit, r), // c1(seq![a, b, c], limit, r)\n"
            "   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^ failed this postcondition\n"
        )
        times = {
            "times-ms": {
                "smt": {
                    "smt-run-module-times": [
                        {"function-breakdown": [{"function": name, "success": False, "rlimit": 1000}]}
                    ]
                }
            },
            "verification-results": {"verified": 0, "errors": 1},
        }
        log = (
            "note: verifying root module (selected functions)\n\n"
            + failure
            + "\nerror: aborting due to 1 previous error\n\n"
            + json.dumps(times)
        )

        def verdict(expected_failure: str) -> tuple[tuple[bool, str], ...]:
            """Decide the fixed log against one declared clause."""
            document = dict(base)
            document["controls"] = [
                dict(declared, expected_failure=expected_failure),
                *base["controls"][2:],
            ]
            return decide(
                parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
                manifest_from_document(document),
                {name: parse(log)},
            ).negative_controls

        self.assertIn(
            (True, REJECTED_OTHERWISE),
            verdict("c1(seq![a, b, c], limit, r)"),
            "a malformed excerpt must not supply C1 from a trailing comment",
        )


def _marked_c2_log(name: str) -> str:
    """Return a control log that fails C2 while quoting C1 in a comment.

    The caret row underlines C2 only; C1 appears on the same source line as a
    comment. The JSON block reports the named function's single measured,
    failed run so the control is otherwise a genuine counterexample.
    """
    failure = (
        "error: postcondition not satisfied\n"
        "  --> crates/combobulate-kernel/verus/cardinality_mutants.rs:85:9\n"
        "   |\n"
        "85 |         c2(seq![a, b, c], limit, r), // c1(seq![a, b, c], limit, r)\n"
        "   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^ failed this postcondition\n"
    )
    times = {
        "times-ms": {
            "smt": {
                "smt-run-module-times": [
                    {"function-breakdown": [{"function": name, "success": False, "rlimit": 1000}]}
                ]
            }
        },
        "verification-results": {"verified": 0, "errors": 1},
    }
    return (
        "note: verifying root module (selected functions)\n\n"
        + failure
        + "\nerror: aborting due to 1 previous error\n\n"
        + json.dumps(times)
    )


if __name__ == "__main__":
    unittest.main()
