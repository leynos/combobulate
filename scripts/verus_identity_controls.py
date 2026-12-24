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

import hashlib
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
    producer_artifacts,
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
# Variables Verus must not inherit: it sets its own toolchain, refuses to sit
# behind a compiler wrapper such as sccache, and must not let an inherited
# build target disagree with the compiler host recorded in the manifest.
INHERITED_VARIABLES = (
    "RUSTUP_TOOLCHAIN",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_TARGET",
)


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


class ArtefactBinding(NamedTuple):
    """The producer artefacts and digests a consumer verification must consume."""

    library: Path
    metadata: Path
    library_digest: str
    metadata_digest: str

    @classmethod
    def from_paths(cls, library: Path, metadata: Path) -> "ArtefactBinding":
        """Return the binding for the two existing producer artefacts."""
        return cls(library, metadata, _digest(library), _digest(metadata))


def _digest(path: Path) -> str:
    """Return the SHA-256 hex digest of one file."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def preflight_refusal(expected: ArtefactBinding) -> str | None:
    """Return why the consumer must not verify, or ``None`` when the pair matches."""
    for role, path, digest in (
        ("library", expected.library, expected.library_digest),
        ("metadata", expected.metadata, expected.metadata_digest),
    ):
        if not path.exists():
            return f"refused before consumer verification: missing producer {role} {path}"
        actual = _digest(path)
        if actual != digest:
            return (
                f"refused before consumer verification: producer {role} digest changed "
                f"from {digest} to {actual}"
            )
    return None


def verify_bound_manifest(
    environment: dict[str, str], cargo: str, scratch, expected: ArtefactBinding
) -> Run:
    """Verify a consumer only after its bound producer artefacts still match.

    This is the normal consumer verification route: the positive step binds the
    producer pair it just built and then verifies the consumer through this
    entry point, and the perturbation controls call the same route to show a
    changed or missing pair is refused before any verifier invocation. A
    consumer source refresh forces its summary to appear even when the bound
    producer is still cached.
    """
    refusal = preflight_refusal(expected)
    if refusal is not None:
        return Run(2, 0, 0, f"{refusal}\n")
    scratch.consumer_source.touch()
    return verify_manifest(
        cargo, scratch.consumer_manifest, environment, refresh_source=None
    )


def _positive_ok(run: Run) -> bool:
    """Report whether a positive run verified the producer and consumer tail.

    An earlier clean dependency summary (``vstd`` on a cold target) is
    tolerated, but the run must end with the producer's 12 and the consumer's
    6 obligations. Requiring only two clean summaries could let a dependency
    and the producer stand in for a missing consumer verification.
    """
    return run.exit_code == 0 and summaries_end_with(run.output, [(12, 0), (6, 0)])


def _binding_from_build(run: Run) -> ArtefactBinding | None:
    """Return the binding for the producer artefacts one verbose build emitted."""
    library, metadata = producer_artifacts(run.output)
    if library is None or metadata is None:
        return None
    if not (library.exists() and metadata.exists()):
        return None
    return ArtefactBinding.from_paths(library, metadata)


def _bound_consumer_ok(run: Run) -> bool:
    """Require the guarded consumer run to verify the consumer tail cleanly."""
    return run.succeeded and summaries_end_with(run.output, [(6, 0)])


def _positive_log(build: Run, bound: Run | None) -> str:
    """Render the build and guarded consumer runs into one reviewable log."""
    if bound is None:
        return build.output
    return (
        "=== build and bind producer ===\n"
        + build.output
        + "\n=== bound consumer verification ===\n"
        + bound.output
    )


def _positive_bound(
    environment: dict[str, str],
    cargo: str,
    scratch,
    build: Run,
) -> Run | None:
    """Run the guarded consumer verification for a clean positive build."""
    if not _positive_ok(build):
        return None
    binding = _binding_from_build(build)
    if binding is None:
        return None
    return verify_bound_manifest(environment, cargo, scratch, binding)


def _bound_detail(bound: Run | None, bound_ok: bool) -> str:
    """Describe the guarded consumer run, naming a refusal's first line."""
    if bound is None:
        return "bound consumer not run"
    if bound_ok:
        return f"bound consumer exit {bound.exit_code}"
    lines = bound.output.strip().splitlines()
    first = lines[0] if lines else "no output"
    return f"bound consumer exit {bound.exit_code}: {first}"


def positive(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Run the positive proof and verify its bound pair through the guarded route."""
    bound: Run | None = None
    with disposable_tree() as scratch:
        build = verify_manifest_verbose(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
        )
        bound = _positive_bound(environment, cargo, scratch, build)
        bound_ok = bound is not None and _bound_consumer_ok(bound)
    log.write_text(_positive_log(build, bound), encoding="utf-8")
    found = summaries(build.output)
    ok = _positive_ok(build) and bound_ok
    return ok, (
        f"exit {build.exit_code}, {build.verified} verified over {len(found)} crates; "
        f"{_bound_detail(bound, bound_ok)}"
    )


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
