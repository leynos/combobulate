#!/usr/bin/env python3
"""Mutation controls run against disposable copies of the verified pair.

Every control copies the producer and consumer into a temporary workspace before
changing a source file and checks the exact diagnostic location Verus reported,
not merely an error kind and a file name somewhere in the output. The tracked
files are never edited, so an interrupted run cannot leave a mutant behind.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_controls import summaries, summaries_end_with, verify_manifest
from verus_identity_scratch import (
    disposable_consumer,
    disposable_tree,
    line_containing,
    lines_containing,
    located_diagnostics,
    replace_once,
)

# The identity contract and weakened form used to expose a missing preservation
# obligation. The weakened contract keeps only the length, so both witness
# assertions in `i64_vector_contract.rs` no longer follow from it.
IDENTITY_CONTRACT = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@ == view@))]\n"
    "pub const fn identity_i64(view: I64Vector<'_>) -> I64Vector<'_> { view }"
)
WEAKENED_CONTRACT = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@.len() == view@.len()))]\n"
    "pub const fn identity_i64(view: I64Vector<'_>) -> I64Vector<'_> { view }"
)
# A preservation mutant: the body returns an empty view while the contract still
# promises the operand's cells. The postcondition attribute is the sole failure.
IDENTITY_BODY = "pub const fn identity_i64(view: I64Vector<'_>) -> I64Vector<'_> { view }"
EMPTY_IDENTITY_BODY = (
    "pub const fn identity_i64(view: I64Vector<'_>) -> I64Vector<'_> "
    "{ I64Vector { values: &[] } }"
)
# The read body a wrong-cells producer replaces: returning the first cell makes
# the read postcondition false for any non-zero index while the guard holds.
READ_BODY = (
    "pub const fn read_i64(view: I64Vector<'_>, index: usize) -> Option<i64> {\n"
    "    if index < view.values.len() {\n"
    "        Some(view.values[index])\n"
    "    } else {\n"
    "        None\n"
    "    }\n"
    "}"
)
WRONG_READ_BODY = (
    "pub const fn read_i64(view: I64Vector<'_>, index: usize) -> Option<i64> {\n"
    "    if index < view.values.len() {\n"
    "        Some(view.values[0])\n"
    "    } else {\n"
    "        None\n"
    "    }\n"
    "}"
)
# The ordinary consumer's route call, mutated to present the reversed cells.
ROUTE_CALL = "    let kept = identity_i64(admitted);"
ROUTE_REVERSED = (
    "    let kept = identity_i64(admitted);\n"
    "    let mut reversed_cells = kept.as_slice().to_vec();\n"
    "    reversed_cells.reverse();\n"
    "    let kept = total_i64_vector(&reversed_cells);"
)


class DiagnosticExpectation(NamedTuple):
    """One expected diagnostic: its source file, one-based line and error kind."""

    source: Path
    line: int
    kind: str


def _diagnostics_match(
    output: str,
    base: Path,
    expected: list[DiagnosticExpectation],
) -> bool:
    """Report whether ``output`` reports exactly the expected diagnostics."""
    found = located_diagnostics(output, base)
    if len(found) != len(expected):
        return False
    remaining = list(found)
    for want in expected:
        target = want.source.resolve()
        match = next(
            (
                item
                for item in remaining
                if item[1] == target
                and item[2] == want.line
                and want.kind in item[0]
            ),
            None,
        )
        if match is None:
            return False
        remaining.remove(match)
    return not remaining


def stale_metadata(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a weakened producer contract to be rejected at its witnesses.

    The mutant's `identity_i64` contract promises only equal length, so the
    preservation assertions in the producer's own contract module no longer
    follow. Both assertions must fail at their exact lines, and no other
    diagnostic may appear; a compile failure or a failure in another file is not
    evidence that the contract is load-bearing.
    """
    with disposable_tree() as scratch:
        if not replace_once(scratch.producer_source, IDENTITY_CONTRACT, WEAKENED_CONTRACT):
            return False, "the weakened-contract substitution did not apply"
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment,
            refresh_source=scratch.producer_source,
        )
        witness_lines = lines_containing(
            scratch.producer_contract, "assert(result@ == view@);"
        ) + lines_containing(
            scratch.producer_contract,
            "assert(kept@ == seq![7i64, -3i64, 7i64, 0i64]);",
        )
        expected = [
            DiagnosticExpectation(scratch.producer_contract, line, "assertion failed")
            for line in witness_lines
        ]
        matched = (
            len(expected) == 2
            and _diagnostics_match(run.output, scratch.producer, expected)
        )
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = (
        run.exit_code != 0
        and summaries_end_with(run.output, [(10, 2)])
        and matched
    )
    return ok, (
        f"exit {run.exit_code}, summaries {found}, paired witness diagnostics: "
        f"{matched}"
    )


def identity_preservation(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a body that returns no cells to fail identity's own postcondition.

    This is the plan's preservation mutation: the producer's `identity_i64` body
    is replaced with one returning an empty view while its contract still
    promises the operand's sequence. The sole failure must be the postcondition
    on the contract attribute of the mutant source.
    """
    with disposable_tree() as scratch:
        if not replace_once(scratch.producer_source, IDENTITY_BODY, EMPTY_IDENTITY_BODY):
            return False, "the identity-preservation substitution did not apply"
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment,
            refresh_source=scratch.producer_source,
        )
        postcondition_line = line_containing(
            scratch.producer_source, "verus_spec(r => ensures r@ == view@)"
        )
        expected = (
            []
            if postcondition_line is None
            else [
                DiagnosticExpectation(
                    scratch.producer_source,
                    postcondition_line,
                    "postcondition not satisfied",
                )
            ]
        )
        matched = (
            len(expected) == 1
            and _diagnostics_match(run.output, scratch.producer, expected)
        )
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = run.exit_code != 0 and summaries_end_with(run.output, [(11, 1)]) and matched
    return ok, (
        f"exit {run.exit_code}, summaries {found}, paired identity "
        f"postcondition diagnostics: {matched}"
    )


def wrong_cells(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a wrong-cells read body to fail its own postcondition.

    The read body returns the first cell whatever the index; its postcondition
    on the contract attribute must reject it at that exact line.
    """
    with disposable_tree() as scratch:
        if not replace_once(scratch.producer_source, READ_BODY, WRONG_READ_BODY):
            return False, "the wrong-cells substitution did not apply"
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment,
            refresh_source=scratch.producer_source,
        )
        contract_line = line_containing(
            scratch.producer_source,
            "(index as int) < view@.len() ==> r == Some(view@[index as int])",
        )
        expected = (
            []
            if contract_line is None
            else [
                DiagnosticExpectation(
                    scratch.producer_source, contract_line, "postcondition not satisfied"
                )
            ]
        )
        matched = (
            len(expected) == 1
            and _diagnostics_match(run.output, scratch.producer, expected)
        )
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = run.exit_code != 0 and summaries_end_with(run.output, [(11, 1)]) and matched
    return ok, (
        f"exit {run.exit_code}, summaries {found}, paired read-contract "
        f"diagnostics: {matched}"
    )


def route_reversal(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Mutate the ordinary consumer's route to reverse a non-palindrome.

    The consumer's route is ``checked_i64_vector -> identity_i64 -> read_i64``.
    The copied route presents the reversed cells while keeping the public calls,
    so the ordinary binary must fail on a value mismatch for ``[7, -3, 7, 0]``.
    Restoring the copy's source and rerunning must print ``-3`` again.
    """
    del cargo  # this control runs the ordinary binary, not the verifier
    from verus_identity_ordinary import ordinary_environment, ordinary_output, run_consumer

    with disposable_consumer() as copy:
        original = copy.source.read_text(encoding="utf-8")
        if not replace_once(copy.source, ROUTE_CALL, ROUTE_REVERSED):
            return False, "the route-reversal substitution did not apply"
        mutated = run_consumer(ordinary_environment(environment), copy.manifest)
        copy.source.write_text(original, encoding="utf-8")
        restored = run_consumer(ordinary_environment(environment), copy.manifest)
    log.write_text(
        f"=== mutated exit {mutated.exit_code} ===\n"
        + "\n".join(ordinary_output(mutated))
        + f"\n=== restored exit {restored.exit_code} ===\n"
        + "\n".join(ordinary_output(restored))
        + "\n",
        encoding="utf-8",
    )
    mutated_lines = ordinary_output(mutated)
    restored_lines = ordinary_output(restored)
    value_mismatch = (
        mutated.exit_code != 0
        and any("identity must keep the second cell at index one" in line for line in mutated_lines)
        and any("left: Some(7)" in line for line in mutated_lines)
        and any("right: Some(-3)" in line for line in mutated_lines)
    )
    restored_ok = (
        restored.exit_code == 0
        and bool(restored_lines)
        and restored_lines[0].strip() == "-3"
    )
    ok = value_mismatch and restored_ok
    return ok, (
        f"mutated exit {mutated.exit_code}, value mismatch {value_mismatch}, "
        f"restored exit {restored.exit_code}, restored ok {restored_ok}"
    )
