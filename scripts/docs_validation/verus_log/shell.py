"""Bind a Verus claim's cited artefacts to the facts a parser can re-derive.

This is the adapter's shell half. It reads the record's Git-tracked positive
log and result manifest, checks every digest the record and manifest bind,
parses each log, decides the verdict against the manifest, and hands the gate a
:class:`VerifiedLogResult`.

The package is pure; every path this module opens is opened here and nowhere
else. The shared read and digest helpers live in the Kani shell because both
adapters answer the same questions about Git, containment and digests; only the
claim's shape differs.

The shell returns no result for a log it cannot bind. That is a refusal rather
than an error: the record then falls back to ``self-reported`` and the gate
rejects it, which is the documented fail-closed direction (C-EP-10).
"""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from pathlib import Path

from ..evidence_gate import VerifiedLogResult
from ..kani_log.shell import MissingEvidence, read_artefact
from . import VerusLogError, decide, parse
from .decide import (
    Decision,
    FOCUSED,
    NOT_APPLICABLE,
    NOT_RUN,
    TOOL_ERROR,
    UNSATISFIED,
)
from .manifest import Manifest, manifest_from_document as parse_manifest
from .model import VerusLog

VERUS = "verus"
TOOL_ALIASES = {VERUS: VERUS}
ONE_ARTEFACT = (
    "the record must bind exactly one result artefact: its Verus result manifest"
)
UNNAMED_RECORD = "record"


def bind_verdict(
    root: Path, record: Mapping[str, object]
) -> VerifiedLogResult | MissingEvidence:
    """Re-derive one record's Verus verdict from its cited artefacts.

    Parameters
    ----------
    root
        Repository root; every artefact must resolve inside it and be tracked.
    record
        A schema-valid evidence record whose ``method.tool`` this adapter reads.

    Returns
    -------
    VerifiedLogResult | MissingEvidence
        The parsed facts, or the first artefact or field that could not be
        bound. A structural log refusal is not missing evidence: it becomes a
        ``tool-error`` decision, which the gate then rejects on its outcome.

    Examples
    --------
    A record naming an untracked log yields ``MissingEvidence`` rather than a
    verdict, so the gate sees an unbound claim and fails closed.
    """
    problem = _first_mismatch(record)
    if problem is not None:
        return MissingEvidence("field", str(record.get("id", UNNAMED_RECORD)), problem)
    source = record["verdict_source"]
    log_path = str(source["log"]["path"])
    log_sha256 = str(source["log"]["sha256"])
    artefact = record["result_artefacts"][0]
    manifest_path = str(artefact["path"])
    manifest_sha256 = str(artefact["sha256"])
    log_data = read_artefact(root, log_path, log_sha256, "log")
    if isinstance(log_data, MissingEvidence):
        return log_data
    manifest_data = read_artefact(root, manifest_path, manifest_sha256, "manifest")
    if isinstance(manifest_data, MissingEvidence):
        return manifest_data
    manifest = _manifest(manifest_data, manifest_path)
    if isinstance(manifest, MissingEvidence):
        return manifest
    if (manifest.positive.path, manifest.positive.sha256) != (log_path, log_sha256):
        return MissingEvidence(
            "manifest",
            manifest_path,
            "it names a positive log the record does not cite",
        )
    control_logs = _control_logs(root, manifest)
    if isinstance(control_logs, MissingEvidence):
        return control_logs
    try:
        log = parse(log_data.decode("utf-8", errors="replace"))
    except VerusLogError as error:
        return _result(
            _refused(manifest, str(error)),
            log_path,
            log_sha256,
            manifest_path,
            manifest_sha256,
        )
    return _result(
        decide(log, manifest, control_logs),
        log_path,
        log_sha256,
        manifest_path,
        manifest_sha256,
    )


def bound_sources(
    root: Path, record: Mapping[str, object]
) -> Mapping[str, bytes] | MissingEvidence:
    """Return the manifest-declared sources of one record's claim, once bound.

    The scanner audits exactly the bytes whose digests this function checked,
    so a record cannot certify a scope its manifest never established.
    """
    problem = _first_mismatch(record)
    if problem is not None:
        return MissingEvidence("field", str(record.get("id", UNNAMED_RECORD)), problem)
    artefact = record["result_artefacts"][0]
    manifest_path = str(artefact["path"])
    manifest_sha256 = str(artefact["sha256"])
    manifest_data = read_artefact(root, manifest_path, manifest_sha256, "manifest")
    if isinstance(manifest_data, MissingEvidence):
        return manifest_data
    manifest = _manifest(manifest_data, manifest_path)
    if isinstance(manifest, MissingEvidence):
        return manifest
    verified: dict[str, bytes] = {}
    for source in manifest.sources:
        data = read_artefact(root, source.path, source.sha256, "source")
        if isinstance(data, MissingEvidence):
            return data
        verified[source.path] = data
    return verified


def _manifest(data: bytes, path: str) -> Manifest | MissingEvidence:
    """Parse the manifest, returning a refusal rather than raising."""
    try:
        document = json.loads(data)
    except ValueError as error:
        return MissingEvidence("manifest", path, f"it is not valid JSON: {error}")
    if not isinstance(document, Mapping):
        return MissingEvidence("manifest", path, "it is not a JSON object")
    try:
        return parse_manifest(document)
    except ValueError as error:
        return MissingEvidence("manifest", path, str(error))


def _control_logs(
    root: Path, manifest: Manifest
) -> dict[str, VerusLog] | MissingEvidence:
    """Read and parse every control log, keyed by its control function."""
    parsed: dict[str, VerusLog] = {}
    for control in manifest.controls:
        data = read_artefact(
            root, control.log.path, control.log.sha256, "control log"
        )
        if isinstance(data, MissingEvidence):
            return data
        try:
            parsed[control.function] = parse(data.decode("utf-8", errors="replace"))
        except VerusLogError as error:
            return MissingEvidence("control log", control.log.path, str(error))
    return parsed


def _first_mismatch(record: Mapping[str, object]) -> str | None:
    """Name the first field whose shape this adapter cannot bind."""
    source = record["verdict_source"]
    log = source["log"] if isinstance(source, Mapping) else None
    method = record["method"]
    if not isinstance(source, Mapping) or source.get("kind") != "log-parser":
        return "the record does not claim a parsed verdict"
    if str(method["tool"]) not in TOOL_ALIASES:
        return (
            f'the record names tool {method["tool"]!r}, which this adapter does '
            "not read"
        )
    if not isinstance(log, Mapping) or not all(
        isinstance(log.get(key), str) for key in ("path", "sha256")
    ):
        return "the record names no log path and digest"
    artefacts = record.get("result_artefacts") or ()
    if not isinstance(artefacts, Sequence) or len(artefacts) != 1:
        return ONE_ARTEFACT
    only = artefacts[0]
    if not isinstance(only, Mapping) or not all(
        isinstance(only.get(key), str) for key in ("path", "sha256")
    ):
        return "the bound result artefact names no path and digest"
    return None


def _refused(manifest: Manifest, reason: str) -> Decision:
    """Render a structural refusal as a tool-error decision."""
    return Decision(
        outcome=TOOL_ERROR,
        bounds=NOT_APPLICABLE,
        witness_statuses=tuple(UNSATISFIED for _ in manifest.witnesses),
        negative_controls=tuple((True, NOT_RUN) for _ in manifest.controls),
        run_mode=FOCUSED,
        reason=reason,
    )


def _result(
    decision: Decision,
    log_path: str,
    log_sha256: str,
    manifest_path: str,
    manifest_sha256: str,
) -> VerifiedLogResult:
    """Render one decision in the shape the gate compares with the record."""
    return VerifiedLogResult(
        tool=VERUS,
        log_path=log_path,
        log_sha256=log_sha256,
        manifest_path=manifest_path,
        manifest_sha256=manifest_sha256,
        outcome=decision.outcome,
        bounds=decision.bounds,
        witness_statuses=decision.witness_statuses,
        negative_controls=decision.negative_controls,
        run_mode=decision.run_mode,
    )