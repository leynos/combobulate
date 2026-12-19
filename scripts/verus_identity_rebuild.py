#!/usr/bin/env python3
"""Rebuild and refusal controls for the identity proof's Python scripts.

The positive build already binds the imported producer artefacts. This module
challenges that binding by deleting or replacing the imported metadata and by
breaking the producer before a rebuild, all in fresh scratch trees. Each
control requires the exact refusal diagnostic and exact summary counts, not an
error kind found anywhere in the output.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_artefacts import _producer_artifacts
from verus_identity_controls import (
    summaries,
    summaries_end_with,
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
    """Require deleting the library and metadata to force a clean rebuild."""
    with disposable_tree() as scratch:
        setup = _positive(scratch, environment, cargo)
        paths = setup.ready_paths()
        if paths is None:
            return False, "the positive setup produced no identifiable artefacts"
        library, metadata = paths
        library.unlink()
        metadata.unlink()
        run = verify_manifest_verbose(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=None,
        )
        rebuilt_library, rebuilt_metadata = _producer_artifacts(run.output)
        rebuilt = (
            rebuilt_library is not None
            and rebuilt_metadata is not None
            and rebuilt_library.exists()
            and rebuilt_metadata.exists()
        )
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = run.exit_code == 0 and summaries_end_with(run.output, [(12, 0), (6, 0)]) and rebuilt
    return ok, f"exit {run.exit_code}, summaries {found}, rebuilt: {rebuilt}"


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


def _is_kept_assertion(source: Path, item: tuple[str, Path, int]) -> bool:
    """Report whether one located diagnostic is a kept-assertion failure."""
    text, path, line = item
    return (
        "assertion failed" in text
        and path == source.resolve()
        and line in _lines(source, "assert(kept@ == view@);")
    )


def _paired_assertions(scratch, run) -> bool:
    """Report whether the consumer failed exactly its two kept assertions."""
    located = located_diagnostics(run.output, scratch.consumer)
    kept_lines = _lines(scratch.consumer_source, "assert(kept@ == view@);")
    return (
        len(kept_lines) == 2
        and len(located) == 2
        and sum(
            _is_kept_assertion(scratch.consumer_source, item) for item in located
        )
        == 2
    )


def swapped_metadata(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require stale metadata from a changed producer to fail consumer proofs.

    The changed and positive producers are built from one scratch path so the
    weakened ``.vir`` resolves the producer sources in the positive build's
    tree rather than failing with an unsupported-type error on a foreign path.
    The changed producer is built first, its metadata saved, and the source
    restored before the positive build; the positive ``.rmeta`` is then paired
    with the weakened ``.vir`` and the consumer is re-verified.
    """
    with disposable_tree() as scratch:
        changed_bytes = _changed_metadata(scratch, environment, cargo)
        if changed_bytes is None:
            return False, "the changed producer emitted no metadata"
        setup = _positive(scratch, environment, cargo)
        paths = setup.ready_paths()
        if paths is None:
            return False, "the positive setup produced no identifiable metadata file"
        _, metadata = paths
        metadata.write_bytes(changed_bytes)
        scratch.consumer_source.touch()
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
        matched = _paired_assertions(scratch, run)
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = run.exit_code != 0 and summaries_end_with(run.output, [(4, 2)]) and matched
    return ok, f"exit {run.exit_code}, summaries {found}, paired diagnostics: {matched}"


def _broken_producer_diagnostic(scratch, run) -> bool:
    """Report whether the rebuild failed at the seeded compile_error line."""
    located = located_diagnostics(run.output, scratch.producer)
    return any(
        "seeded rebuild failure" in text
        and path == scratch.producer_source.resolve()
        for text, path, _ in located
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
        had_metadata = metadata.exists()
        inserted = replace_once(
            scratch.producer_source,
            IDENTITY_CONTRACT,
            'compile_error!("seeded rebuild failure");\n' + IDENTITY_CONTRACT,
        )
        if not inserted:
            return False, "the failed-rebuild substitution did not apply"
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
        matched = _broken_producer_diagnostic(scratch, run)
        old_gone = not library.exists() and had_metadata
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = run.exit_code != 0 and not found and matched and old_gone
    return ok, (
        f"exit {run.exit_code}, summaries {found}, paired diagnostic: {matched}, "
        f"old library removed: {old_gone}"
    )


def _lines(path: Path, needle: str) -> tuple[int, ...]:
    """Return every one-based line containing ``needle``, in order."""
    from verus_identity_scratch import lines_containing

    return lines_containing(path, needle)
