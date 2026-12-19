#!/usr/bin/env python3
"""Run primitives and the positive/negative controls for the identity proof.

This module owns the wrapper around ``cargo-verus``: it builds the command line,
captures the verification summaries, and runs the tracked positive and negative
controls. Mutation controls live in ``verus_identity_mutations``, artefact and
rebuild controls in ``verus_identity_artefacts``, and the pipeline in
``scripts/verus_identity.py``. Splitting by role keeps each file under the
repository's per-file length limit.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured
from verus_identity_scratch import (
    ROOT,
    disposable_tree,
    line_containing,
    located_diagnostics,
    replace_once,
)

# The one value the negative control changes: the proof at this assertion is the
# claim that identity kept the witness's second cell, so changing it must be the
# only difference between the two runs.
SEEDED_EXPECTATION = "assert(read == Some(-3i64));"
SEEDED_REPLACEMENT = "assert(read == Some(7i64));"
# The summary line every verifying run prints, e.g. "verification results:: 4
# verified, 0 errors". The counts are read from it rather than from the exit
# status, because the consumer's proof and a mutant's rejection both exit
# non-zero for reasons an exit status cannot tell apart.
SUMMARY = re.compile(
    r"verification results:: (?P<verified>\d+) verified, (?P<errors>\d+) errors"
)
# Variables Verus must not inherit: it sets its own toolchain and refuses to sit
# behind a compiler wrapper such as sccache.
INHERITED_VARIABLES = ("RUSTUP_TOOLCHAIN", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER")


class Run(NamedTuple):
    """One verifier invocation's captured facts; e.g. ``Run(0, 4, 0, '')``."""

    exit_code: int
    verified: int
    errors: int
    output: str

    @property
    def succeeded(self) -> bool:
        """Report whether this run verified something with no error."""
        return self.exit_code == 0 and self.verified > 0 and self.errors == 0


def summaries_end_with(output: str, tail: list[tuple[int, int]]) -> bool:
    """Report whether ``output`` ends with ``tail`` and has no earlier errors.

    ``cargo-verus`` may verify ``vstd`` ahead of the producer when the shared
    target is cold, printing its summary first. The producer and consumer, or
    the failing crate alone, are always the trailing summaries, so a check
    compares the tail while still refusing any error in an earlier dependency.
    """
    found = summaries(output)
    if not tail:
        return False
    if len(found) < len(tail):
        return False
    if found[-len(tail):] != tail:
        return False
    return all(errors == 0 for _, errors in found[:-len(tail)])


def summaries(output: str) -> list[tuple[int, int]]:
    """Return every ``(verified, errors)`` pair the output reported, in order.

    A verifying run prints one summary per crate it checked, so the producer and
    the consumer each contribute one. A run that printed none printed nothing a
    verdict can rest on.

    Examples
    --------
    >>> summaries("verification results:: 7 verified, 0 errors")
    [(7, 0)]
    """
    return [
        (int(match["verified"]), int(match["errors"]))
        for match in SUMMARY.finditer(output)
    ]


def verus(argv: list[str], cwd: Path, environment: dict[str, str]) -> Run:
    """Run one verifier command and capture its status, summaries and output."""
    unset = [flag for name in INHERITED_VARIABLES for flag in ("-u", name)]
    result = run_captured(["env", *unset, *argv], cwd=cwd, env=environment)
    found = summaries(result.output)
    verified = sum(item[0] for item in found)
    errors = sum(item[1] for item in found)
    # The overall run reports zero errors only when every crate did; an error in
    # the producer is an error in the run however the consumer fared.
    return Run(result.exit_code, verified, errors, result.output)


def cargo_verus(cargo: str, manifest: Path, *, verbose: bool = False) -> list[str]:
    """Return the argv that verifies one manifest's crate and dependencies."""
    argv = [
        cargo,
        "verus",
        "verify",
        "--manifest-path",
        str(manifest),
        "--features",
        "verus",
        "--locked",
    ]
    if verbose:
        # Verbose output prints the ``Running`` command so the control can pair
        # an imported artefact with the compiler invocation that consumed it.
        argv += ["--verbose", "--message-format=json-render-diagnostics"]
    return argv


def verify_manifest(
    cargo: str, manifest: Path, environment: dict[str, str], *, refresh_source: Path | None
) -> Run:
    """Verify ``manifest``'s crate, optionally refreshing one source file first.

    ``cargo-verus`` caches a verified dependency, and a cached producer prints
    no ``verification results`` line. Touching ``refresh_source`` forces it to
    re-verify so the summaries cover both crates. The caller names the file
    explicitly, so a control cannot accidentally touch the tracked producer and
    a cached-artefact run passes ``None``.
    """
    return _verify(cargo, manifest, environment, _VerifyOptions(refresh_source, False))


def verify_manifest_verbose(
    cargo: str, manifest: Path, environment: dict[str, str], *, refresh_source: Path | None
) -> Run:
    """Verify ``manifest``'s crate with the running command printed.

    The verbose form is used where a control pairs an imported artefact with
    the compiler invocation that consumed it.
    """
    return _verify(cargo, manifest, environment, _VerifyOptions(refresh_source, True))


class _VerifyOptions(NamedTuple):
    """The optional verification behaviours a caller selects."""

    refresh_source: Path | None
    verbose: bool


def _verify(
    cargo: str, manifest: Path, environment: dict[str, str], options: _VerifyOptions
) -> Run:
    """Run one verification with the selected optional behaviours."""
    if options.refresh_source is not None:
        options.refresh_source.touch()
    return verus(cargo_verus(cargo, manifest, verbose=options.verbose), ROOT, environment)


def _positive_ok(run: Run) -> bool:
    """Report whether a positive run verified the producer and consumer tail.

    An earlier clean dependency summary (``vstd`` on a cold target) is
    tolerated, but the run must end with the producer's 12 and the consumer's
    6 obligations. Requiring only two clean summaries could let a dependency
    and the producer stand in for a missing consumer verification.
    """
    return run.exit_code == 0 and summaries_end_with(run.output, [(12, 0), (6, 0)])


def positive(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Run the positive consumer proof in a fresh copy and require both crates."""
    with disposable_tree() as scratch:
        run = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
        )
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = _positive_ok(run)
    return ok, f"exit {run.exit_code}, {run.verified} verified over {len(found)} crates"


def negative(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Change one expected value and require exactly that assertion to fail.

    Both the consumer source and the lockfile are copied into a scratch tree;
    the producer is still re-verified so the run prints its clean summary too.
    The diagnostic must name the substituted assertion's exact source line.
    """
    with disposable_tree() as scratch:
        expected_line = line_containing(scratch.consumer_source, SEEDED_EXPECTATION)
        if expected_line is None:
            return False, "the seeded expectation is not unique in the consumer source"
        if not replace_once(
            scratch.consumer_source, SEEDED_EXPECTATION, SEEDED_REPLACEMENT
        ):
            return False, "the seeded expectation substitution did not apply"
        run = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
        )
        found = summaries(run.output)
        located = located_diagnostics(run.output, scratch.consumer)
        matched = (
            len(located) == 1
            and located[0][1] == scratch.consumer_source.resolve()
            and located[0][2] == expected_line
            and "assertion failed" in located[0][0]
        )
    log.write_text(run.output, encoding="utf-8")
    ok = (
        run.exit_code != 0
        and summaries_end_with(run.output, [(5, 1)])
        and matched
    )
    return ok, (
        f"exit {run.exit_code}, summaries {found}, matched seeded line "
        f"{expected_line}: {matched}"
    )
