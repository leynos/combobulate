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
from dataclasses import dataclass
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


@dataclass(frozen=True, slots=True)
class ResultIdentity:
    """One decision and the artefact identities whose bytes produced it."""

    decision: Decision
    log_path: str
    log_sha256: str
    manifest_path: str
    manifest_sha256: str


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
    problem = _binding_problem(record.get("binding"), manifest)
    if problem is not None:
        return MissingEvidence("binding", manifest_path, problem)
    if (manifest.positive.path, manifest.positive.sha256) != (log_path, log_sha256):
        return MissingEvidence(
            "manifest",
            manifest_path,
            "it names a positive log the record does not cite",
        )
    control_logs = _control_logs(root, manifest)
    if isinstance(control_logs, MissingEvidence):
        return control_logs
    sources = _source_texts(root, manifest)
    if isinstance(sources, MissingEvidence):
        return sources
    try:
        log = parse(log_data.decode("utf-8", errors="replace"))
    except VerusLogError as error:
        decision = _refused(manifest, str(error))
    else:
        decision = decide(log, manifest, control_logs, sources)
    return _result(
        ResultIdentity(
            decision, log_path, log_sha256, manifest_path, manifest_sha256
        )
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
    problem = _binding_problem(record.get("binding"), manifest)
    if problem is not None:
        return MissingEvidence("binding", manifest_path, problem)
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


def _binding_problem(binding: object, manifest: Manifest) -> str | None:
    """Return why the manifest sources do not include the record's kernel digests.

    The binding names the executable and specification bytes the claim is
    about; the manifest names the bytes the scanner audits. Requiring both
    bound digests among the manifest's source digests joins the two, so a
    record cannot claim a kernel body the audit never read.
    """
    if not isinstance(binding, Mapping):
        return "the record states no kernel binding"
    digests = {source.sha256 for source in manifest.sources}
    for field in ("executable_digest", "specification_digest"):
        digest = binding.get(field)
        if not isinstance(digest, str):
            return f"the record states no {field}"
        if digest not in digests:
            return f"the manifest sources do not include the record's {field}"
    return None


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


def _source_texts(root: Path, manifest: Manifest) -> dict[str, str] | MissingEvidence:
    """Read the manifest's sources as text, keyed by repository-relative path.

    The decision binds a control's diagnostic location to the named function's
    span, which needs the source text. The digests were already checked by
    ``bound_sources`` on the trust-audit path; reading them here repeats the
    check so a verdict never rests on bytes this call did not verify.
    """
    texts: dict[str, str] = {}
    for source in manifest.sources:
        data = read_artefact(root, source.path, source.sha256, "source")
        if isinstance(data, MissingEvidence):
            return data
        texts[source.path] = data.decode("utf-8", errors="replace")
    return texts


def _first_mismatch(record: Mapping[str, object]) -> str | None:
    """Name the first field whose shape this adapter cannot bind."""
    source = record["verdict_source"]
    log = source["log"] if isinstance(source, Mapping) else None
    method = record["method"]
    problem = _source_problem(source)
    if problem is not None:
        return problem
    problem = _tool_problem(method)
    if problem is not None:
        return problem
    problem = _log_problem(log)
    if problem is not None:
        return problem
    return _artefact_problem(record)


def _source_problem(source: object) -> str | None:
    """Return why the verdict source is not a parsed-log claim, if it is not."""
    if not isinstance(source, Mapping):
        return "the record does not claim a parsed verdict"
    if source.get("kind") != "log-parser":
        return "the record does not claim a parsed verdict"
    return None


def _tool_problem(method: Mapping[str, object]) -> str | None:
    """Return why the named tool is not one this adapter reads, if so."""
    if str(method["tool"]) not in TOOL_ALIASES:
        return (
            f'the record names tool {method["tool"]!r}, which this adapter does '
            "not read"
        )
    return None


def _log_problem(log: object) -> str | None:
    """Return why the log citation names no path and digest, if it does not."""
    if _has_text_fields(log, ("path", "sha256")):
        return None
    return "the record names no log path and digest"


def _has_text_fields(entry: object, keys: tuple[str, ...]) -> bool:
    """Return whether ``entry`` is a mapping whose keys all hold strings."""
    if not isinstance(entry, Mapping):
        return False
    return all(isinstance(entry.get(key), str) for key in keys)


def _artefact_problem(record: Mapping[str, object]) -> str | None:
    """Return why the bound result artefact is not one path-and-digest citation."""
    artefacts = record.get("result_artefacts") or ()
    if not isinstance(artefacts, Sequence) or len(artefacts) != 1:
        return ONE_ARTEFACT
    if _has_text_fields(artefacts[0], ("path", "sha256")):
        return None
    return "the bound result artefact names no path and digest"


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


def _result(identity: ResultIdentity) -> VerifiedLogResult:
    """Render one decision in the shape the gate compares with the record."""
    decision = identity.decision
    return VerifiedLogResult(
        tool=VERUS,
        log_path=identity.log_path,
        log_sha256=identity.log_sha256,
        manifest_path=identity.manifest_path,
        manifest_sha256=identity.manifest_sha256,
        outcome=decision.outcome,
        bounds=decision.bounds,
        witness_statuses=decision.witness_statuses,
        negative_controls=decision.negative_controls,
        run_mode=decision.run_mode,
    )