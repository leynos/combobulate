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

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_artefacts import _producer_artifacts
from verus_identity_controls import summaries, summaries_end_with, verify_manifest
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


def missing_metadata(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a missing producer ``.vir`` to refuse before consumer verification."""
    with disposable_tree() as scratch:
        first = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
            verbose=True,
        )
        library, metadata = _producer_artifacts(first.output)
        if library is None or metadata is None or not metadata.exists():
            return False, "the positive setup produced no identifiable metadata file"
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
        first = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
            verbose=True,
        )
        library, metadata = _producer_artifacts(first.output)
        if library is None or metadata is None or not metadata.exists():
            return False, "the positive setup produced no identifiable artefacts"
        library.unlink()
        metadata.unlink()
        run = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=None,
            verbose=True,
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
        original = scratch.producer_source.read_text(encoding="utf-8")
        if not replace_once(scratch.producer_source, IDENTITY_CONTRACT, WEAKENED_CONTRACT):
            return False, "the weakened-contract substitution did not apply"
        changed = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=None,
            verbose=True,
        )
        _, changed_metadata = _producer_artifacts(changed.output)
        if changed_metadata is None:
            changed_metadata = producer_running_vir(changed.output)
        if changed_metadata is None or not changed_metadata.exists():
            return False, f"the changed producer emitted no metadata ({changed.exit_code})"
        changed_bytes = changed_metadata.read_bytes()
        scratch.producer_source.write_text(original, encoding="utf-8")
        first = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=None,
            verbose=True,
        )
        library, metadata = _producer_artifacts(first.output)
        if library is None or metadata is None or not metadata.exists():
            return False, "the positive setup produced no identifiable metadata file"
        metadata.write_bytes(changed_bytes)
        scratch.consumer_source.touch()
        run = verify_manifest(
            cargo, scratch.consumer_manifest, environment, refresh_source=None
        )
        kept_lines = _lines(scratch.consumer_source, "assert(kept@ == view@);")
        located = located_diagnostics(run.output, scratch.consumer)
        matched = (
            len(kept_lines) == 2
            and len(located) == 2
            and sum(
                "assertion failed" in text
                and path == scratch.consumer_source.resolve()
                and line in kept_lines
                for text, path, line in located
            )
            == 2
        )
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = run.exit_code != 0 and summaries_end_with(run.output, [(4, 2)]) and matched
    return ok, f"exit {run.exit_code}, summaries {found}, paired diagnostics: {matched}"


def failed_rebuild(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Require a broken producer to fail its rebuild with old outputs present."""
    with disposable_tree() as scratch:
        first = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
            verbose=True,
        )
        library, metadata = _producer_artifacts(first.output)
        if library is None or metadata is None or not library.exists():
            return False, "the positive setup produced no identifiable library file"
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
        located = located_diagnostics(run.output, scratch.producer)
        matched = any(
            "seeded rebuild failure" in text
            and path == scratch.producer_source.resolve()
            for text, path, _ in located
        )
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
