#!/usr/bin/env python3
"""Rebuild and refusal controls for the identity proof's Python scripts.

The positive build already binds the imported producer artefacts. This module
challenges that binding in fresh scratch trees: after a positive setup, a
missing library or changed metadata is refused by the digest preflight in the
guarded consumer verification route before any consumer verification; metadata
deletion is refused by cargo-verus before any summary; and a broken producer
fails its rebuild with old outputs present and no summary. Every control
requires its exact refusal diagnostic and summary rule, not an error kind found
anywhere in the output.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_controls import (
    ArtefactBinding,
    Run,
    summaries,
    verify_bound_manifest,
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
    producer_artifacts,
    producer_running_vir,
    replace_once,
)


class PositiveSetup(NamedTuple):
    """A positive scratch build's run and producer artefacts."""

    run: Run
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


class ChangedMetadata(NamedTuple):
    """The weakened-producer build run and the metadata bytes it emitted."""

    run: Run | None
    metadata: bytes | None


def _write_log(
    log: Path,
    *,
    setup: Run | None = None,
    changed: Run | None = None,
    final: Run | None = None,
) -> None:
    """Write every available build stage and final invocation to ``log``."""
    sections = []
    for title, run in (
        ("changed producer build", changed),
        ("positive setup build", setup),
        ("final invocation", final),
    ):
        if run is not None:
            sections.append(f"=== {title} (exit {run.exit_code}) ===\n{run.output}")
    log.write_text("\n".join(sections), encoding="utf-8")


def _positive(scratch, environment: dict[str, str], cargo: str) -> PositiveSetup:
    """Build the positive consumer once and return its run and producer artefacts."""
    run = verify_manifest_verbose(
        cargo,
        scratch.consumer_manifest,
        environment,
        refresh_source=scratch.producer_source,
    )
    library, metadata = producer_artifacts(run.output)
    return PositiveSetup(run, library, metadata)


def missing_metadata(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a missing producer ``.vir`` to refuse before consumer verification."""
    with disposable_tree() as scratch:
        setup = _positive(scratch, environment, cargo)
        paths = setup.ready_paths()
        if paths is None:
            _write_log(log, setup=setup.run)
            return False, "the positive setup produced no identifiable metadata file"
        _, metadata = paths
        metadata.unlink()
        scratch.consumer_source.touch()
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
    _write_log(log, setup=setup.run, final=run)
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
            _write_log(log, setup=setup.run)
            return False, "the positive setup produced no identifiable library file"
        library, metadata = paths
        if not metadata.exists():
            _write_log(log, setup=setup.run)
            return False, "the positive setup produced no identifiable metadata file"
        expected = ArtefactBinding.from_paths(library, metadata)
        library.unlink()
        run = verify_bound_manifest(environment, cargo, scratch, expected)
    _write_log(log, setup=setup.run, final=run)
    refused = (
        run.exit_code == 2
        and "missing producer library" in run.output
        and not summaries(run.output)
    )
    return refused, run.output.strip()


def _changed_metadata(
    scratch, environment: dict[str, str], cargo: str
) -> ChangedMetadata:
    """Build the weakened producer and retain its run and metadata bytes."""
    original = scratch.producer_source.read_text(encoding="utf-8")
    if not replace_once(scratch.producer_source, IDENTITY_CONTRACT, WEAKENED_CONTRACT):
        return ChangedMetadata(None, None)
    changed = verify_manifest_verbose(
        cargo,
        scratch.consumer_manifest,
        environment,
        refresh_source=None,
    )
    _, changed_metadata = producer_artifacts(changed.output)
    if changed_metadata is None:
        changed_metadata = producer_running_vir(changed.output)
    if changed_metadata is None or not changed_metadata.exists():
        return ChangedMetadata(changed, None)
    changed_bytes = changed_metadata.read_bytes()
    scratch.producer_source.write_text(original, encoding="utf-8")
    return ChangedMetadata(changed, changed_bytes)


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
        changed = _changed_metadata(scratch, environment, cargo)
        if changed.metadata is None:
            _write_log(log, changed=changed.run)
            return False, "the changed producer emitted no metadata"
        setup = _positive(scratch, environment, cargo)
        paths = setup.ready_paths()
        if paths is None:
            _write_log(log, changed=changed.run, setup=setup.run)
            return False, "the positive setup produced no identifiable metadata file"
        library, metadata = paths
        if not library.exists():
            _write_log(log, changed=changed.run, setup=setup.run)
            return False, "the positive setup produced no identifiable library file"
        expected = ArtefactBinding.from_paths(library, metadata)
        metadata.write_bytes(changed.metadata)
        run = verify_bound_manifest(environment, cargo, scratch, expected)
    _write_log(log, changed=changed.run, setup=setup.run, final=run)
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
            _write_log(log, setup=setup.run)
            return False, "the positive setup produced no identifiable library file"
        library, metadata = paths
        if not (library.exists() and metadata.exists()):
            _write_log(log, setup=setup.run)
            return False, "the positive setup did not leave both old producer artefacts"
        if not _seed_failed_rebuild(scratch):
            _write_log(log, setup=setup.run)
            return False, "the failed-rebuild substitution did not apply"
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
        matched = _broken_producer_diagnostic(scratch, run)
        old_removed = not library.exists()
        ok = _failed_rebuild_ok(run, matched, old_removed)
    _write_log(log, setup=setup.run, final=run)
    found = summaries(run.output)
    return ok, (
        f"exit {run.exit_code}, summaries {found}, paired diagnostic: {matched}, "
        f"old library removed: {old_removed}"
    )
