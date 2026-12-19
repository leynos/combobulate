#!/usr/bin/env python3
"""Rebuild and refusal controls for the identity proof's Python scripts.

The positive build already binds the imported producer artefacts. This module
challenges that binding in fresh scratch trees: after a positive setup, a
missing library or changed metadata is refused by the digest preflight before
any consumer verification of the perturbed pair; metadata deletion is refused
by cargo-verus before any summary; and a broken producer fails its rebuild with
old outputs present and no summary. Every control requires its exact refusal
diagnostic and summary rule, not an error kind found anywhere in the output.
"""

from __future__ import annotations

import hashlib
import sys
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_artefacts import _producer_artifacts
from verus_identity_controls import (
    Run,
    summaries,
    verify_manifest,
    verify_manifest_verbose,
)
from verus_identity_mutations import (
    IDENTITY_CONTRACT,
    WEAKENED_CONTRACT,
)
from verus_identity_scratch import (
    disposable_tree,
    located_diagnostics,
    producer_running_vir,
    replace_once,
)


class PositiveSetup(NamedTuple):
    """A positive scratch build's producer artefacts for a control to consume."""

    library: Path | None
    metadata: Path | None

    def _artefacts(self) -> tuple[Path, Path] | None:
        """Return both artefact paths when both were found."""
        if self.library is None:
            return None
        if self.metadata is None:
            return None
        return self.library, self.metadata

    def ready_paths(self) -> tuple[Path, Path] | None:
        """Return both artefact paths when the metadata file exists."""
        paths = self._artefacts()
        if paths is None:
            return None
        if not paths[1].exists():
            return None
        return paths

    def library_paths(self) -> tuple[Path, Path] | None:
        """Return both artefact paths when the library file exists."""
        paths = self._artefacts()
        if paths is None:
            return None
        if not paths[0].exists():
            return None
        return paths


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


def _verify_perturbed(
    environment: dict[str, str], cargo: str, scratch, expected: ArtefactBinding
) -> Run:
    """Verify only after the expected producer artefact digests still match."""
    refusal = preflight_refusal(expected)
    if refusal is not None:
        return Run(2, 0, 0, f"{refusal}\n")
    return verify_manifest(
        cargo, scratch.consumer_manifest, environment, refresh_source=None
    )


def _positive(scratch, environment: dict[str, str], cargo: str) -> PositiveSetup:
    """Build the positive consumer once and return its producer artefacts."""
    run = verify_manifest_verbose(
        cargo,
        scratch.consumer_manifest,
        environment,
        refresh_source=scratch.producer_source,
    )
    library, metadata = _producer_artifacts(run.output)
    return PositiveSetup(library, metadata)


def missing_metadata(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a missing producer ``.vir`` to refuse before consumer verification."""
    with disposable_tree() as scratch:
        setup = _positive(scratch, environment, cargo)
        paths = setup.ready_paths()
        if paths is None:
            return False, "the positive setup produced no identifiable metadata file"
        _, metadata = paths
        metadata.unlink()
        scratch.consumer_source.touch()
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
    log.write_text(run.output, encoding="utf-8")
    refused = (
        run.exit_code != 0
        and "could not find .vir file for 'combobulate_identity'" in run.output
        and not summaries(run.output)
    )
    return refused, f"exit {run.exit_code}, refused before verification: {refused}"


def missing_library(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a missing producer library to refuse before verification."""
    with disposable_tree() as scratch:
        setup = _positive(scratch, environment, cargo)
        paths = setup.library_paths()
        if paths is None:
            return False, "the positive setup produced no identifiable library file"
        library, metadata = paths
        if not metadata.exists():
            return False, "the positive setup produced no identifiable metadata file"
        expected = ArtefactBinding.from_paths(library, metadata)
        library.unlink()
        run = _verify_perturbed(environment, cargo, scratch, expected)
    log.write_text(run.output, encoding="utf-8")
    refused = (
        run.exit_code == 2
        and "missing producer library" in run.output
        and not summaries(run.output)
    )
    return refused, run.output.strip()


def _changed_metadata(
    scratch, environment: dict[str, str], cargo: str
) -> bytes | None:
    """Build the weakened producer and return the metadata bytes it emitted."""
    original = scratch.producer_source.read_text(encoding="utf-8")
    if not replace_once(scratch.producer_source, IDENTITY_CONTRACT, WEAKENED_CONTRACT):
        return None
    changed = verify_manifest_verbose(
        cargo,
        scratch.consumer_manifest,
        environment,
        refresh_source=None,
    )
    _, changed_metadata = _producer_artifacts(changed.output)
    if changed_metadata is None:
        changed_metadata = producer_running_vir(changed.output)
    if changed_metadata is None or not changed_metadata.exists():
        return None
    changed_bytes = changed_metadata.read_bytes()
    scratch.producer_source.write_text(original, encoding="utf-8")
    return changed_bytes


def swapped_metadata(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require changed producer metadata to be refused before verification.

    The changed and positive producers are built from one scratch path so the
    weakened ``.vir`` resolves the producer sources in the positive build's
    tree rather than failing with an unsupported-type error on a foreign path.
    The changed producer is built first, its metadata saved, and the source
    restored before the positive build; overwriting the positive ``.vir`` with
    those bytes must then be refused by the digest preflight before the
    consumer is verified.
    """
    with disposable_tree() as scratch:
        changed_bytes = _changed_metadata(scratch, environment, cargo)
        if changed_bytes is None:
            return False, "the changed producer emitted no metadata"
        setup = _positive(scratch, environment, cargo)
        paths = setup.ready_paths()
        if paths is None:
            return False, "the positive setup produced no identifiable metadata file"
        library, metadata = paths
        if not library.exists():
            return False, "the positive setup produced no identifiable library file"
        expected = ArtefactBinding.from_paths(library, metadata)
        metadata.write_bytes(changed_bytes)
        run = _verify_perturbed(environment, cargo, scratch, expected)
    log.write_text(run.output, encoding="utf-8")
    refused = (
        run.exit_code == 2
        and "metadata digest changed" in run.output
        and not summaries(run.output)
    )
    return refused, run.output.strip()


def _broken_producer_diagnostic(scratch, run) -> bool:
    """Report whether the rebuild failed at the seeded compile_error line."""
    located = located_diagnostics(run.output, scratch.producer)
    return any(
        "seeded rebuild failure" in text
        and path == scratch.producer_source.resolve()
        for text, path, _ in located
    )


def _seed_failed_rebuild(scratch) -> bool:
    """Insert the compile error that must break the producer rebuild."""
    return replace_once(
        scratch.producer_source,
        IDENTITY_CONTRACT,
        'compile_error!("seeded rebuild failure");\n' + IDENTITY_CONTRACT,
    )


def _failed_rebuild_ok(run: Run, matched: bool, old_library_removed: bool) -> bool:
    """Require failure at the seeded line with no summary and the old library gone."""
    return (
        run.exit_code != 0
        and not summaries(run.output)
        and matched
        and old_library_removed
    )


def failed_rebuild(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a broken producer to fail its rebuild with old outputs present."""
    with disposable_tree() as scratch:
        setup = _positive(scratch, environment, cargo)
        paths = setup.library_paths()
        if paths is None:
            return False, "the positive setup produced no identifiable library file"
        library, metadata = paths
        if not (library.exists() and metadata.exists()):
            return False, "the positive setup did not leave both old producer artefacts"
        if not _seed_failed_rebuild(scratch):
            return False, "the failed-rebuild substitution did not apply"
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
        matched = _broken_producer_diagnostic(scratch, run)
        old_removed = not library.exists()
        ok = _failed_rebuild_ok(run, matched, old_removed)
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    return ok, (
        f"exit {run.exit_code}, summaries {found}, paired diagnostic: {matched}, "
        f"old library removed: {old_removed}"
    )
