"""Check the proof-dependency allowlist over Cargo metadata (ADR-0010 step 5).

ADR-0010 admits the ``kani`` crate "in proof-kani subjects only, never in the
kernel". The sentence is about dependency *edges*, not source text: the kernel
may be compiled by a proof subject, but no edge may carry a verifier into the
kernel's own closure, and the shipped facade must not depend on one either.

The check reads ``cargo metadata --no-deps`` for three manifests — the root
workspace, the kernel, and each proof subject — and decides the allowlist as
plain data. The parsing and the decision are separate so the rule can be tested
without Cargo.

Examples
--------
>>> problems([], ('combobulate-kernel',), ()) == []
True
>>> problems((Dependency('kani', 'normal'),), ('combobulate-kernel',), ())
["the kernel depends on 'kani' (normal)"]
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

from captured_command import run_captured

from .context import ValidationContext, require

# The verifier and solver crates that must never enter the kernel's closure.
FORBIDDEN = frozenset({"kani", "verus", "vstd", "z3"})

# Proof subjects and the packages each may depend on, beyond std.
SUBJECTS = {
    "tools/verifier-fixtures/kani-kernel": frozenset(
        {"combobulate-kernel"}
    ),
}

KERNEL_PACKAGE = "combobulate-kernel"
KERNEL_MANIFEST = "crates/combobulate-kernel/Cargo.toml"
ROOT_PACKAGE = "combobulate"


@dataclass(frozen=True, slots=True)
class Dependency:
    """One declared dependency edge, by package name and kind."""

    name: str
    kind: str


def problems(
    kernel: Iterable[Dependency],
    subject_packages: Iterable[str],
    root: Iterable[Dependency],
) -> list[str]:
    """Return every allowlist violation, as sentences a reader can act on.

    Parameters
    ----------
    kernel
        The kernel package's declared dependencies.
    subject_packages
        The dependency names a proof subject declares.
    root
        The facade package's declared dependencies.
    """
    found = [
        f"the kernel depends on {item.name!r} ({item.kind})" for item in kernel
    ]
    found.extend(
        f"the facade depends on {item.name!r} ({item.kind})"
        for item in root
        if item.name in FORBIDDEN
    )
    allowed = SUBJECTS["tools/verifier-fixtures/kani-kernel"]
    found.extend(
        f"a proof subject depends on {name!r}, which is outside its allowlist {sorted(allowed)}"
        for name in subject_packages
        if name not in allowed
    )
    return found


def check_proof_dependencies(context: ValidationContext) -> None:
    """Record the proof-dependency check for the repository in ``context``.

    Raises
    ------
    AssertionError
        When Cargo cannot report a manifest or a dependency violates the list.
    """
    kernel = _dependencies(context.root, KERNEL_MANIFEST, KERNEL_PACKAGE)
    root = _dependencies(context.root, "Cargo.toml", ROOT_PACKAGE)
    subject_packages: list[str] = []
    for relative in SUBJECTS:
        subject_packages.extend(_package_dependencies(context.root, f"{relative}/Cargo.toml"))
    found = problems(kernel, subject_packages, root)
    require(not found, "; ".join(found))
    context.record(
        "proof-dependencies",
        "The kernel's closure is dependency-free, the facade does not depend on a verifier, and each proof subject stays inside its allowlist.",
        len(SUBJECTS) + 2,
    )


def _dependencies(root: Path, manifest: str, package: str) -> tuple[Dependency, ...]:
    """Return the declared dependencies of ``package`` in ``manifest``'s workspace."""
    document = _metadata(root, manifest)
    for entry in document.get("packages", []):
        if not isinstance(entry, dict) or entry.get("name") != package:
            continue
        return tuple(
            Dependency(str(dependency.get("name")), str(dependency.get("kind", "normal")))
            for dependency in entry.get("dependencies", [])
            if isinstance(dependency, dict)
        )
    raise AssertionError(f"{manifest} does not define the package {package!r}")


def _package_dependencies(root: Path, manifest: str) -> tuple[str, ...]:
    """Return every package name a subject manifest declares, deduplicated."""
    document = _metadata(root, manifest)
    names = set()
    for entry in document.get("packages", []):
        names.update(_entry_dependencies(entry))
    return tuple(sorted(names))


def _entry_dependencies(entry: object) -> set[str]:
    """Return the dependency names one Cargo metadata package entry declares."""
    if not isinstance(entry, dict):
        return set()
    declared = (_dependency_name(item) for item in entry.get("dependencies", []))
    return {name for name in declared if name is not None}


def _dependency_name(dependency: object) -> str | None:
    """Return a declared dependency's package name, or None when malformed."""
    if not isinstance(dependency, dict):
        return None
    name = dependency.get("name")
    return name if isinstance(name, str) else None


def _metadata(root: Path, manifest: str) -> dict:
    """Run ``cargo metadata --no-deps`` for one manifest and parse it.

    Raises
    ------
    AssertionError
        When Cargo cannot report the manifest.
    """
    completed = run_captured(
        [
            "cargo",
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
            str(root / manifest),
        ]
    )
    if completed.exit_code != 0:
        raise AssertionError(
            f"cargo metadata failed for {manifest}: {completed.output.strip()}"
        )
    # Cargo writes its JSON document to standard output and any warning or
    # progress line to standard error. The captured result interleaves them, so
    # the document is decoded from the first JSON object rather than assuming
    # the stream starts at byte zero.
    return _json_document(completed.output, manifest)


def _json_document(output: str, manifest: str) -> dict:
    """Decode the JSON object in ``output``, ignoring surrounding text.

    Cargo's progress and warnings are written to standard error and the capture
    concatenates both streams, so a warning may precede the object. A document
    that cannot be found is a failed check, not an empty dependency set.

    Raises
    ------
    AssertionError
        When ``output`` carries no JSON object.

    Examples
    --------
    A leading warning does not hide the document::

        >>> _json_document('warning: x\n{"packages": []}', 'Cargo.toml')
        {'packages': []}
    """
    decoder = json.JSONDecoder()
    start = output.find("{")
    while start != -1:
        try:
            document, _ = decoder.raw_decode(output[start:])
        except json.JSONDecodeError:
            start = output.find("{", start + 1)
            continue
        if isinstance(document, dict):
            return document
        start = output.find("{", start + 1)
    raise AssertionError(f"cargo metadata for {manifest} returned no JSON document")