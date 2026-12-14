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


MUTANTS_SOURCE = "crates/combobulate-kernel/verus/cardinality_mutants.rs"
MUTANTS_PATH = "crates/combobulate-kernel/verus/cardinality_mutants.rs"


def _mutants_text() -> str:
    """Return the mutants source from the checkout."""
    return (SCRIPTS.parent / MUTANTS_PATH).read_text(encoding="utf-8")


def _first_line_of(text: str, function: str) -> int:
    """Return the 1-based line of one function's declaration."""
    for index, line in enumerate(text.splitlines(), start=1):
        stripped = line.lstrip()
        if stripped.startswith(("pub fn ", "fn ")) and stripped.split("fn ", 1)[1].split("(", 1)[0].strip() == function:
            return index
    raise AssertionError(f"{function} is not declared in the mutants source")


def _mixed_log(name: str, line: int, clause: str) -> str:
    """Return a control log that measures `name` but locates the failure at `line`."""
    failure = (
        "error: postcondition not satisfied\n"
        f"  --> {MUTANTS_PATH}:{line}:9\n"
        "   |\n"
        f"{line} |         {clause}, limit, r),\n"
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


class FunctionSpanTests(unittest.TestCase):
    """A diagnostic's location must fall in the named control's own function."""

    def _decide(self, name: str, line: int, clause: str) -> tuple[tuple[bool, str], ...]:
        """Decide a mixed log against the named control with sources supplied."""
        base = json.loads((CORPUS / "manifest.json").read_text())
        document = dict(base)
        document["controls"] = [dict(base["controls"][0], function=name), *base["controls"][1:]]
        sources = {MUTANTS_SOURCE: _mutants_text()}
        return decide(
            parse((CORPUS / "verified.log").read_text(encoding="utf-8")),
            manifest_from_document(document),
            {name: parse(_mixed_log(name, line, clause))},
            sources,
        ).negative_controls

    def test_a_diagnostic_in_another_function_is_not_the_named_control(self) -> None:
        """A C1 diagnostic in `mutant_first_extent_only` is not the named control.

        ``mutant_multiply_before_zero`` and ``mutant_first_extent_only`` both
        declare C1. A mixed log could report the first as measured and failed
        while its C1 diagnostic is located in the second. The location's line
        is derived from the source, so the case does not drift with the file.
        """
        text = _mutants_text()
        other = _first_line_of(text, "mutant_first_extent_only")
        self.assertIn(
            (True, REJECTED_OTHERWISE),
            self._decide("mutant_multiply_before_zero", other + 3, "c1(seq![a, b, c]"),
            "a diagnostic outside the named function must not count as its rejection",
        )

    def test_a_diagnostic_in_the_named_function_is_the_control(self) -> None:
        """The same clause located in the named function's own span counts.

        This is the positive control: without it, a rule that rejected every
        location (a missing path key, a malformed block) would pass the case
        above.
        """
        text = _mutants_text()
        own = _first_line_of(text, "mutant_multiply_before_zero")
        self.assertIn(
            (True, REJECTED_AS_INTENDED),
            self._decide("mutant_multiply_before_zero", own + 7, "c1(seq![a, b, c]"),
            "a diagnostic inside the named function is the rejection it declares",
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
