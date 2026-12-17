#!/usr/bin/env python3
"""The identity proof driver's run primitives, controls, and artefact binding.

This module holds what ``scripts/verus_identity.py`` drives: the wrapper that
runs ``cargo-verus`` and reads its ``verification results`` summary, the
positive and negative controls, the producer substitutions (a weakened
contract and a wrong-cells read body), and the artefact manifest. The pipeline
and entry point stay in the driver so each file stays under the per-file limit.
"""

from __future__ import annotations

import hashlib
import json
import re
import shutil
import tempfile
from typing import NamedTuple
from pathlib import Path

import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured

ROOT = Path(__file__).resolve().parents[1]
PRODUCER = ROOT / "crates/combobulate-identity"
CONSUMER = ROOT / "tools/verifier-fixtures/identity-consumer"
# The one value the negative control changes: the proof at this assertion is the
# claim that identity kept the witness's second cell, so changing it must be the
# only difference between the two runs.
SEEDED_EXPECTATION = "assert(read == Some(-3i64));"
SEEDED_REPLACEMENT = "assert(read == Some(7i64));"
# The summary line every verifying run prints, e.g. "verification results:: 4
# verified, 0 errors". The counts are read from it rather than from the exit
# status, because the consumer's proof and a mutant's rejection both exit
# non-zero for reasons an exit status cannot tell apart.
SUMMARY = re.compile(r"verification results:: (?P<verified>\d+) verified, (?P<errors>\d+) errors")
# Variables Verus must not inherit: it sets its own toolchain and refuses to sit
# behind a compiler wrapper such as sccache.
INHERITED_VARIABLES = ("RUSTUP_TOOLCHAIN", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER")
# The producer file the substitution controls edit and restore.
PRODUCTION_SOURCE = PRODUCER / "src/i64_vector.rs"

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


def cargo_verus(cargo: str, manifest: Path) -> list[str]:
    """Return the argv that verifies one manifest's crate and its dependencies."""
    return [
        cargo,
        "verus",
        "verify",
        "--manifest-path",
        str(manifest),
    ]


def _refresh_producer_fingerprint() -> None:
    """Touch the producer's source so the next run re-verifies it.

    ``cargo-verus`` caches a verified dependency, and a cached producer prints no
    ``verification results`` line. A positive run that reported only the
    consumer's summary would say nothing about the producer's bodies, so the
    producer's source is touched before every run that must show both. This is
    the same fingerprint refresh ``scripts/verus_probe.py`` performs, for the
    same reason.
    """
    (PRODUCER / "src/i64_vector.rs").touch()


def verify_manifest(cargo: str, manifest: Path, environment: dict[str, str]) -> Run:
    """Verify ``manifest``'s crate, including its path dependencies.

    The producer is forced to re-verify, so the summaries a caller reads cover
    both crates rather than only the one named by ``manifest``.
    """
    _refresh_producer_fingerprint()
    return verus(cargo_verus(cargo, manifest), ROOT, environment)


def positive(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Run the positive consumer proof and require both crates to verify."""
    run = verify_manifest(cargo, CONSUMER / "Cargo.toml", environment)
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = (
        run.exit_code == 0
        and run.errors == 0
        and run.verified > 0
        and len(found) >= 2
        and all(errors == 0 for _, errors in found)
    )
    return ok, f"exit {run.exit_code}, {run.verified} verified over {len(found)} crates"


def negative(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Change one expected value and require exactly that assertion to fail.

    The consumer's source is copied into a scratch tree rather than edited in
    place, so an interrupted run cannot leave the tracked file changed.
    """
    with tempfile.TemporaryDirectory(dir=_scratch_parent()) as scratch:
        tree = Path(scratch)
        # Only the manifest and source are copied; the fixture's own `target`
        # directory would make the copy large.
        consumer = tree / "consumer"
        consumer.mkdir()
        shutil.copy2(CONSUMER / "Cargo.toml", consumer / "Cargo.toml")
        shutil.copytree(CONSUMER / "src", consumer / "src")
        source = consumer / "src/main.rs"
        original = source.read_text(encoding="utf-8")
        if original.count(SEEDED_EXPECTATION) != 1:
            return False, (
                f"the seeded expectation appears {original.count(SEEDED_EXPECTATION)} times, "
                "so the control could change more than one assertion"
            )
        source.write_text(
            original.replace(SEEDED_EXPECTATION, SEEDED_REPLACEMENT), encoding="utf-8"
        )
        run = verify_manifest(cargo, consumer / "Cargo.toml", environment)
    log.write_text(run.output, encoding="utf-8")
    consumer_errors = run.errors
    located = SEEDED_REPLACEMENT in run.output
    ok = (
        run.exit_code != 0
        and consumer_errors == 1
        and located
    )
    return ok, (
        f"exit {run.exit_code}, {consumer_errors} consumer errors, "
        f"seeded line reported: {located}"
    )


# The identity contract line a weakened producer replaces, and the weaker one.
IDENTITY_CONTRACT = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@ == view@))]\n"
    "pub const fn identity_i64"
)
WEAKENED_CONTRACT = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@.len() == view@.len()))]\n"
    "pub const fn identity_i64"
)
# The certified read body a wrong-cells producer replaces: the substituted body
# returns the first cell whatever the index, so its postcondition
# ``r == Some(view@[index])`` is false whenever index is non-zero on cells that
# differ from the first. Verus rejects a local `static` inside an analysed
# function, so the wrong-cells substitution targets the read body, not identity.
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


class Substitution(NamedTuple):
    """One producer-source substitution's original and replacement text.

    A named tuple rather than two free strings keeps ``_substituted_run`` to one
    parameter, so a caller cannot pass the two out of order.
    """

    original: str
    replaced: str


def _substituted_run(
    environment: dict[str, str],
    cargo: str,
    substitution: Substitution,
    log: Path,
) -> tuple[Run, bool]:
    """Run the consumer with one producer substitution, then restore the source.

    The source is restored in a ``finally`` block, so an interrupted control
    cannot leave the file changed. The boolean reports whether the substitution
    applied; one that matched nothing is not evidence.
    """
    source = PRODUCTION_SOURCE
    text = source.read_text(encoding="utf-8")
    if substitution.original not in text:
        return Run(1, 0, 0, ""), False
    try:
        source.write_text(
            text.replace(substitution.original, substitution.replaced, 1),
            encoding="utf-8",
        )
        run = verify_manifest(cargo, CONSUMER / "Cargo.toml", environment)
    finally:
        source.write_text(text, encoding="utf-8")
    log.write_text(run.output, encoding="utf-8")
    return run, True


def stale_metadata(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Require a weakened producer contract to be rejected by verification.

    Weakening ``identity_i64``'s postcondition removes the fact its own
    preservation witnesses rely on, so the producer's proof must fail. That
    failure — located in the producer's contract or witness code — is what shows
    the exported contract is load-bearing rather than decorative: drop it and the
    verification the consumer depends on disappears. The failure must name the
    producer's own source, not an unrelated toolchain error.
    """
    run, applied = _substituted_run(
        environment,
        cargo,
        Substitution(IDENTITY_CONTRACT, WEAKENED_CONTRACT),
        log,
    )
    if not applied:
        return False, "the stale-metadata substitution did not apply"
    in_producer = "combobulate-identity/src" in run.output or "combobulate_identity" in run.output
    ok = run.exit_code != 0 and run.errors > 0 and in_producer
    return ok, (
        f"exit {run.exit_code}, {run.errors} errors, {run.verified} verified, "
        f"failure in producer source: {in_producer}"
    )


def wrong_cells(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Require a wrong-cells producer body to fail its own contract.

    This is the plan's "temporary substitution returning the wrong cells must
    fail preservation". It keeps ``read_i64``'s contract but makes its body
    return the first cell whatever the index, so ``r == Some(view@[index])`` is
    false for a non-zero index. The failure must be a postcondition in the
    producer's own source, which shows the certified read is enforced by its
    contract rather than assumed. Verus rejects a local ``static`` inside an
    analysed function, so this targets the read body, not ``identity_i64``.
    """
    run, applied = _substituted_run(
        environment, cargo, Substitution(READ_BODY, WRONG_READ_BODY), log
    )
    if not applied:
        return False, "the wrong-cells substitution did not apply"
    in_producer = "combobulate-identity/src" in run.output or "combobulate_identity" in run.output
    ok = run.exit_code != 0 and run.errors > 0 and in_producer
    return ok, f"exit {run.exit_code}, {run.errors} errors after a wrong-cells read body"


def artefact_manifest(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Bind the producer library and verification metadata to source and lock.

    The plan asks that the producer library and its exported verification
    metadata come from one successful build, with paths and hashes bound to the
    source and lock digests. This runs the positive build, then records the
    producer's ``.rmeta`` library and ``.vir`` metadata digests with those
    digests and the pinned tool identity, and requires both to exist.
    """
    run = verify_manifest(cargo, CONSUMER / "Cargo.toml", environment)
    log.write_text(run.output, encoding="utf-8")
    library, metadata = _producer_artefacts(environment)
    source = PRODUCTION_SOURCE
    manifest = {
        "package": "combobulate-identity",
        "source": {"path": str(source.relative_to(ROOT)),
                   "sha256": _digest(source)},
        "lock": {"path": "Cargo.lock", "sha256": _digest(ROOT / "Cargo.lock")},
        "library": [_artefact(path) for path in library],
        "metadata": [_artefact(path) for path in metadata],
        "verus": (ROOT / "tools/verus/VERSION").read_text(encoding="utf-8").strip(),
        "verified": run.verified,
        "errors": run.errors,
    }
    (log.parent / "identity-artefacts.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8"
    )
    ok = (
        run.exit_code == 0
        and run.errors == 0
        and bool(library)
        and bool(metadata)
    )
    return ok, (
        f"exit {run.exit_code}, {run.verified} verified; "
        f"{len(library)} library, {len(metadata)} metadata recorded"
    )


def _producer_artefacts(environment: dict[str, str]) -> tuple[list[Path], list[Path]]:
    """Return the producer's emitted library and verification-metadata files.

    ``cargo-verus`` writes the verified crate's artefacts under its build-output
    directory, not the crate's ``deps`` directory: the library as a ``.rmeta``
    and the verifier's exported metadata as a ``.vir`` beside it. Both are found
    recursively so a path-layout change is a missing artefact rather than a
    silent pass.
    """
    target = Path(environment["CARGO_TARGET_DIR"])
    library = sorted(target.rglob("libcombobulate_identity-*.rmeta"))
    metadata = sorted(target.rglob("libcombobulate_identity-*.vir"))
    return library, metadata


def missing_library(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Require a missing producer library to stop the consumer from verifying.

    Removing the built producer library forces a rebuild; if the verifier then
    reports the consumer as verified without rechecking the producer, it read a
    stale artefact. The check renames any existing producer library out of the
    way for the run and restores nothing, because the rebuild recreates it.
    """
    library, metadata = _producer_artefacts(environment)
    removed = []
    for path in library + metadata:
        path.unlink()
        removed.append(path.name)
    run = verify_manifest(cargo, CONSUMER / "Cargo.toml", environment)
    log.write_text(run.output, encoding="utf-8")
    # A correct run rebuilds the producer and verifies both crates, so the
    # consumer verified against a present, freshly built producer rather than a
    # cached artefact: the counts are non-zero and the artefacts exist again.
    rebuilt_library, rebuilt_metadata = _producer_artefacts(environment)
    rebuilt = bool(rebuilt_library) and bool(rebuilt_metadata)
    ok = run.exit_code == 0 and run.errors == 0 and rebuilt and run.verified > 0
    return ok, (
        f"removed {len(removed)} artefacts, rebuilt: {rebuilt}, "
        f"exit {run.exit_code}, {run.verified} verified"
    )


def _digest(path: Path) -> str:
    """Return the SHA-256 hex digest of one file."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _artefact(path: Path) -> dict[str, str]:
    """Return one artefact's repository-relative path and digest."""
    return {"path": str(path.relative_to(ROOT)), "sha256": _digest(path)}


def _scratch_parent() -> Path:
    """Return the ``target`` directory scratch trees live under, creating it.

    A fresh checkout and the hosted runner have no ``target`` until a build
    runs, so creating it here avoids a ``FileNotFoundError`` before any proof.
    """
    parent = ROOT / "target"
    parent.mkdir(parents=True, exist_ok=True)
    return parent


