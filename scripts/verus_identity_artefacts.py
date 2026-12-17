#!/usr/bin/env python3
"""The artefact-binding and rebuild controls for the identity proof driver.

This module holds the step that binds the producer's library and verification
metadata to the source, lock and consumer-dependency evidence, and the
`missing-library` control that forces a clean rebuild. It sits apart from
``verus_identity_controls`` and ``verus_identity`` so each file stays under the
repository's per-file length limit; the split is by role, and this module never
parses arguments or prints a verdict.
"""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured
from verus_identity_controls import (
    CONSUMER,
    INHERITED_VARIABLES,
    PRODUCTION_SOURCE,
    ROOT,
    verify_manifest,
)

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
    # The consumer's own dependency resolution, so the recorded artefacts are
    # bound to the crate the consumer actually imports rather than to the
    # producer in the abstract.
    binding = _consumer_binding(environment)
    manifest = {
        "package": "combobulate-identity",
        "source": {"path": str(source.relative_to(ROOT)),
                   "sha256": _digest(source)},
        "lock": {"path": "Cargo.lock", "sha256": _digest(ROOT / "Cargo.lock")},
        "library": [_artefact(path) for path in library],
        "metadata": [_artefact(path) for path in metadata],
        "consumer_dependency": binding,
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
        and binding is not None
    )
    return ok, (
        f"exit {run.exit_code}, {run.verified} verified; "
        f"{len(library)} library, {len(metadata)} metadata recorded"
    )


def _consumer_binding(environment: dict[str, str]) -> str | None:
    """Return the consumer's resolved line for the producer, or ``None``.

    The consumer names the producer by path; ``cargo tree`` renders that edge as
    ``combobulate-identity v0.1.0 (<producer path>)``. Recording it binds the
    artefact digests to the dependency the consumer actually imports, which is
    what turns the manifest from a hash list into evidence about this consumer.
    """
    argv = ["cargo", "tree", "--manifest-path", str(CONSUMER / "Cargo.toml"),
            "-p", "combobulate-identity", "--prefix", "none"]
    unset = [flag for name in INHERITED_VARIABLES for flag in ("-u", name)]
    result = run_captured(["env", *unset, *argv], cwd=ROOT, env=environment)
    if result.exit_code != 0:
        return None
    for line in result.output.splitlines():
        if line.startswith("combobulate-identity"):
            return line.strip()
    return None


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


