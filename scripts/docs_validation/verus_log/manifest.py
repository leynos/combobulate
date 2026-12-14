"""The committed result manifest a Verus verdict is decided against.

A Verus proof spans several runs: one positive root, one log per negative
control, and the sources the trust audit scans. The evidence schema accepts one
result artefact per record, so the manifest is that artefact: it names every
log and source by path and SHA-256, and the adapter reads the logs it names.

The witnesses are the functions the proof claims will verify. The controls are
the wrong bodies each negative control log must reject. Both are checked
against the per-function results Verus prints, so a manifest cannot claim a
witness a log did not verify.
"""

from __future__ import annotations

import re
from collections.abc import Mapping
from dataclasses import dataclass
from typing import Any

DIGEST = re.compile(r"^[0-9a-f]{64}$")


@dataclass(frozen=True, slots=True)
class Artefact:
    """One file the manifest binds by path and SHA-256."""

    path: str
    sha256: str


@dataclass(frozen=True, slots=True)
class Witness:
    """A function the proof claims is verified.

    ``function`` is the name Verus prints in its per-function results, with the
    crate-relative module path but no leading crate name, for example
    ``cardinality::exec_witness_scalar``.
    """

    function: str
    description: str


@dataclass(frozen=True, slots=True)
class Control:
    """A wrong body one control log must reject, and the log that shows it.

    ``expected_failure`` is the diagnostic text the control's own log must
    contain for the named function; the description alone is not evidence.
    """

    function: str
    log: Artefact
    description: str
    expected_failure: str


@dataclass(frozen=True, slots=True)
class Manifest:
    """The parsed result manifest."""

    revision: str
    description: str
    positive: Artefact
    witnesses: tuple[Witness, ...]
    controls: tuple[Control, ...]
    sources: tuple[Artefact, ...]


def manifest_from_document(document: Mapping[str, Any]) -> Manifest:
    """Validate one manifest document.

    Raises
    ------
    ValueError
        When a required field is missing, a digest is malformed, a witness or
        control name is empty or repeated, or the positive log is not an
        artefact.
    """
    witnesses = tuple(_witness(entry) for entry in _list(document, "witnesses"))
    controls = tuple(_control(entry) for entry in _list(document, "controls"))
    if not controls:
        raise ValueError("the manifest must name at least one negative control")
    _unique("witness", [witness.function for witness in witnesses])
    _unique("control", [control.function for control in controls])
    sources = tuple(_artefact(entry) for entry in _list(document, "sources"))
    if not sources:
        raise ValueError("the manifest must name at least one source")
    return Manifest(
        revision=str(document.get("revision", "")),
        description=str(document.get("description", "")),
        positive=_artefact(_mapping(document, "positive")),
        witnesses=witnesses,
        controls=controls,
        sources=sources,
    )


def _entry(entry: Any, kind: str) -> tuple[str, str]:
    """Read the function and description shared by a witness and a control."""
    if not isinstance(entry, Mapping):
        raise ValueError(f"a {kind} must be an object")
    function = entry.get("function")
    if not isinstance(function, str) or not function:
        raise ValueError(f"a {kind} must name its function")
    return function, str(entry.get("description", ""))


def _witness(entry: Any) -> Witness:
    """Read one witness entry."""
    function, description = _entry(entry, "witness")
    return Witness(function=function, description=description)


def _control(entry: Any) -> Control:
    """Read one control entry, including the failure it must demonstrate."""
    function, description = _entry(entry, "control")
    expected_failure = entry.get("expected_failure")
    if not isinstance(expected_failure, str) or not expected_failure:
        raise ValueError("a control must name the failure it must demonstrate")
    return Control(
        function=function,
        log=_artefact(_mapping(entry, "log")),
        description=description,
        expected_failure=expected_failure,
    )


def _artefact(entry: Any) -> Artefact:
    """Read one artefact entry, requiring a plain lowercase SHA-256."""
    if not isinstance(entry, Mapping):
        raise ValueError("an artefact must be an object")
    path = _artefact_path(entry)
    return Artefact(path=path, sha256=_artefact_digest(entry, path))


def _artefact_path(entry: Mapping[str, Any]) -> str:
    """Return an artefact's non-empty path."""
    path = entry.get("path")
    if not isinstance(path, str) or not path:
        raise ValueError("an artefact must name its path")
    return path


def _artefact_digest(entry: Mapping[str, Any], path: str) -> str:
    """Return an artefact's lowercase SHA-256 digest."""
    digest = entry.get("sha256")
    if not isinstance(digest, str) or DIGEST.match(digest) is None:
        raise ValueError(f"{path}: an artefact must carry a lowercase SHA-256")
    return digest


def _mapping(document: Mapping[str, Any], key: str) -> Mapping[str, Any]:
    """Return the object at ``key``, or raise for a missing one."""
    value = document.get(key)
    if not isinstance(value, Mapping):
        raise ValueError(f"the manifest must hold an object at {key!r}")
    return value


def _list(document: Mapping[str, Any], key: str) -> list[Any]:
    """Return the list at ``key``, or raise for a missing one."""
    value = document.get(key)
    if not isinstance(value, list):
        raise ValueError(f"the manifest must hold a list at {key!r}")
    return value


def _unique(kind: str, names: list[str]) -> None:
    """Refuse a repeated witness or control name.

    Two entries with one name would compare against one result, so a manifest
    could claim two obligations while showing one.
    """
    repeated = sorted({name for name in names if names.count(name) > 1})
    if repeated:
        raise ValueError(f"the manifest repeats the {kind} {repeated[0]!r}")