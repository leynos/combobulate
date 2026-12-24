#!/usr/bin/env python3
"""Bind the identity proof's actual imported artefacts to the source evidence.

The manifest records the producer ``.rmeta`` and sibling ``.vir`` that the
consumer's rustc command actually named with ``--extern``, together with the
producer and consumer source digests, consumer lockfile, revision, features,
target, tool versions and flags. It is written only after the build and every
binding check pass; a failed or inconsistent run leaves no manifest behind.
"""

from __future__ import annotations

import hashlib
import json
import sys
import tomllib
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured
from verus_identity_controls import (
    INHERITED_VARIABLES,
    Run,
    summaries,
    verify_manifest_verbose,
)
from verus_identity_scratch import (
    CONSUMER,
    CONSUMER_LOCK,
    CONSUMER_SOURCE,
    PRODUCER,
    ROOT,
    compiler_artifacts,
    consumer_externs,
    disposable_tree,
    producer_artifacts,
)


def _digest(path: Path) -> str:
    """Return the SHA-256 hex digest of one file."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _record_path(path: Path) -> str:
    """Return ``path`` relative to the repository when it lies inside it."""
    resolved = path.resolve()
    try:
        return str(resolved.relative_to(ROOT))
    except ValueError:
        return str(resolved)


def _entry(path: Path) -> dict[str, str]:
    """Return one file's repository-relative path and SHA-256 digest."""
    return {"path": _record_path(path), "sha256": _digest(path)}


def _producer_artifact(output: str) -> dict[str, object] | None:
    """Return the fresh producer compiler-artifact JSON message, if any."""
    candidates = [
        item
        for item in compiler_artifacts(output, "combobulate_identity")
        if item.get("fresh") is False and "verus" in item.get("features", [])
    ]
    return candidates[0] if len(candidates) == 1 else None


def _version_output(argv: list[str], environment: dict[str, str]) -> str:
    """Run one version query with Verus's inherited variables removed."""
    unset = [flag for name in INHERITED_VARIABLES for flag in ("-u", name)]
    return run_captured(["env", *unset, *argv], cwd=ROOT, env=environment).output.strip()


def _version_lines(argv: list[str], environment: dict[str, str]) -> list[str]:
    """Run a version query and return its lines, or none when it has no output."""
    try:
        output = _version_output(argv, environment)
    except OSError:
        return []
    return output.splitlines()


def _field(lines: list[str], name: str) -> str:
    """Return the value of one ``name: value`` version line."""
    prefix = f"{name}:"
    return next(
        (line.split(":", 1)[1].strip() for line in lines if line.startswith(prefix)),
        "",
    )


def _release_metadata(cargo: str) -> dict[str, object]:
    """Return the selected Verus installation's ``verus`` metadata object."""
    try:
        document = json.loads(
            (Path(cargo).resolve().parent / "version.json").read_text(encoding="utf-8")
        )
    except (OSError, ValueError):
        return {}
    verus = document.get("verus")
    return verus if isinstance(verus, dict) else {}


def _verus_toolchain(cargo: str) -> str:
    """Return the first toolchain token named by Verus's release metadata."""
    toolchain = _release_metadata(cargo).get("toolchain")
    if not isinstance(toolchain, str):
        return ""
    tokens = toolchain.split()
    return tokens[0] if tokens else ""


def _verus_version(cargo: str) -> str:
    """Return the Verus version reported by the selected installation."""
    version = _release_metadata(cargo).get("version")
    return version if isinstance(version, str) else ""


def _verus_pin() -> str:
    """Return the repository's pinned Verus release version."""
    return (ROOT / "tools/verus/VERSION").read_text(encoding="utf-8").strip()


class _VersionFacts(NamedTuple):
    """The compiler and Cargo facts reported by the verification toolchain."""

    rustc: str
    rustc_release: str
    host: str
    cargo: str


def _version_facts(
    rustc_lines: list[str], cargo_lines: list[str]
) -> _VersionFacts:
    """Read compiler facts from ``rustc -vV`` and the Cargo line separately."""
    rustc = next((line for line in rustc_lines if line.startswith("rustc ")), "")
    cargo = next((line for line in cargo_lines if line.startswith("cargo ")), "")
    return _VersionFacts(
        rustc=rustc,
        rustc_release=_field(rustc_lines, "release"),
        host=_field(rustc_lines, "host"),
        cargo=cargo,
    )


class _ToolEvidence(NamedTuple):
    """The manifest's version section and whether verification evidence was found."""

    record: dict[str, object]
    ok: bool


def _tool_evidence(environment: dict[str, str], cargo: str) -> _ToolEvidence:
    """Return revision, target, versions and flags for the manifest.

    ``cargo -vV`` reports the host Cargo's release, not the compiler Verus
    actually invokes. The verification toolchain is taken from the release's
    sibling ``version.json`` and queried through ``rustup run`` so ``rustc``
    records the compiler that checked the proof.
    """
    toolchain = _verus_toolchain(cargo)
    verus_version = _verus_version(cargo)
    pin = _verus_pin()
    rustc_lines = (
        _version_lines(["rustup", "run", toolchain, "rustc", "-vV"], environment)
        if toolchain
        else []
    )
    cargo_lines = (
        _version_lines(["rustup", "run", toolchain, "cargo", "-vV"], environment)
        if toolchain
        else []
    )
    facts = _version_facts(rustc_lines, cargo_lines)
    revision = run_captured(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, env=environment
    ).output.strip()
    z3_path = environment.get("VERUS_Z3_PATH", "")
    z3 = _version_output([z3_path, "--version"], environment) if z3_path else ""
    record: dict[str, object] = {
        "revision": revision,
        "target": {"triple": facts.host, "profile": "dev"},
        "tool_versions": {
            "verus": verus_version,
            "rustc": facts.rustc or facts.rustc_release,
            "rustc_release": facts.rustc_release,
            "rustc_toolchain": toolchain,
            "cargo": facts.cargo,
            "z3": z3,
        },
        "flags": {
            "RUSTFLAGS": environment.get("RUSTFLAGS", ""),
            "CARGO_ENCODED_RUSTFLAGS": environment.get("CARGO_ENCODED_RUSTFLAGS", ""),
            "CARGO_PROFILE_DEV_CODEGEN_BACKEND": environment.get(
                "CARGO_PROFILE_DEV_CODEGEN_BACKEND", ""
            ),
            "features": ["verus"],
        },
    }
    ok = bool(
        toolchain
        and verus_version
        and verus_version == pin
        and facts.rustc
        and facts.rustc_release
        and facts.host
        and facts.cargo
    )
    return _ToolEvidence(record=record, ok=ok)


def _sources() -> list[dict[str, str]]:
    """Return every tracked producer source file's digest, sorted by path."""
    paths = [PRODUCER / "Cargo.toml", *sorted((PRODUCER / "src").rglob("*.rs"))]
    return [_entry(path) for path in paths]


def _consumer_evidence() -> dict[str, object]:
    """Return the consumer manifest, source and lockfile digests."""
    return {
        "manifest": _entry(CONSUMER / "Cargo.toml"),
        "source": _entry(CONSUMER_SOURCE),
        "lock": _entry(CONSUMER_LOCK),
        "package": tomllib.loads((CONSUMER / "Cargo.toml").read_text(encoding="utf-8"))["package"],
    }


class _BuildFacts(NamedTuple):
    """The facts read from one verbose consumer build and its scratch copy."""

    run: Run
    bindings: list[tuple[str, Path]]
    named: list[Path]
    found: list[tuple[int, int]]
    library: Path | None
    metadata: Path | None
    artifact: dict[str, object] | None
    actual_import: bool
    copied_manifest: bool
    copied_producer: bool


def _copied_manifest_matches(scratch_manifest: Path) -> bool:
    """Report whether the scratch consumer manifest matches the tracked one."""
    return scratch_manifest.read_bytes() == (CONSUMER / "Cargo.toml").read_bytes()


def _copied_producer_matches(scratch_producer: Path) -> bool:
    """Report whether the scratch producer's tracked files match the tree."""
    return all(
        (
            scratch_producer
            / entry["path"].removeprefix("crates/combobulate-identity/")
        ).read_bytes()
        == (ROOT / entry["path"]).read_bytes()
        for entry in _sources()
    )


def _import_matches(named: list[Path], library: Path | None) -> bool:
    """Report whether exactly one imported producer library matches the build."""
    if len(named) != 1:
        return False
    if library is None:
        return False
    return named[0].resolve() == library


def _build_facts(
    run: Run, scratch_producer: Path, scratch_consumer_manifest: Path
) -> _BuildFacts:
    """Read the producer, consumer and binding facts from one build."""
    bindings = consumer_externs(run.output)
    library, metadata = producer_artifacts(run.output)
    named = [path for name, path in bindings if name == "combobulate_identity"]
    return _BuildFacts(
        run=run,
        bindings=bindings,
        named=named,
        found=summaries(run.output),
        library=library,
        metadata=metadata,
        artifact=_producer_artifact(run.output),
        actual_import=_import_matches(named, library),
        copied_manifest=_copied_manifest_matches(scratch_consumer_manifest),
        copied_producer=_copied_producer_matches(scratch_producer),
    )


def _metadata_ready(metadata: Path | None) -> bool:
    """Report whether the metadata path was found and still exists."""
    return metadata is not None and metadata.exists()


def _summaries_match(found: list[tuple[int, int]]) -> bool:
    """Report whether the producer and consumer summaries are the clean tail."""
    return len(found) >= 2 and found[-2:] == [(12, 0), (6, 0)]


def _build_ok(facts: _BuildFacts) -> bool:
    """Report whether every binding and verification requirement passed."""
    return all((
        facts.run.exit_code == 0,
        facts.run.errors == 0,
        _summaries_match(facts.found),
        all(errors == 0 for _, errors in facts.found),
        facts.library is not None,
        _metadata_ready(facts.metadata),
        facts.artifact is not None,
        facts.actual_import,
        facts.copied_manifest,
        facts.copied_producer,
    ))


def _evidence_record(
    facts: _BuildFacts, environment: dict[str, str], cargo: str
) -> tuple[dict[str, object], bool]:
    """Assemble the evidence record and report whether tool provenance was found."""
    package = tomllib.loads((PRODUCER / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    tools = _tool_evidence(environment, cargo)
    record: dict[str, object] = {
        **tools.record,
        "package": {
            "name": package["name"],
            "version": package["version"],
            "manifest": _entry(PRODUCER / "Cargo.toml"),
        },
        "producer_sources": _sources(),
        "features": facts.artifact.get("features", []) if facts.artifact else [],
        "artefacts": {
            "library": _entry(facts.library) if facts.library else None,
            "metadata": _entry(facts.metadata) if facts.metadata else None,
        },
        "consumer": {
            **_consumer_evidence(),
            "imports": [
                {"name": name, "path": _record_path(path), "sha256": _digest(path)}
                for name, path in facts.bindings
                if path.exists()
            ],
            "actual_import_matches_library": facts.actual_import,
            "copied_manifest_matches": facts.copied_manifest,
            "copied_producer_matches": facts.copied_producer,
        },
        "verification": {
            "exit_code": facts.run.exit_code,
            "summaries": facts.found,
            "verified": facts.run.verified,
            "errors": facts.run.errors,
        },
    }
    return record, tools.ok


def _build_evidence(
    facts: _BuildFacts, environment: dict[str, str], cargo: str
) -> tuple[bool, dict[str, object]]:
    """Validate one verbose build and assemble its evidence record."""
    record, tools_ok = _evidence_record(facts, environment, cargo)
    return _build_ok(facts) and tools_ok, record


def artefact_manifest(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Build into a fresh scratch tree and publish evidence only after validation."""
    evidence = log.parent / "identity-artefacts.json"
    evidence.unlink(missing_ok=True)
    with disposable_tree() as scratch:
        run = verify_manifest_verbose(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
        )
        log.write_text(run.output, encoding="utf-8")
        facts = _build_facts(run, scratch.producer, scratch.consumer_manifest)
        ok, record = _build_evidence(facts, environment, cargo)
    if ok:
        evidence.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    artefacts = record.get("artefacts")
    if isinstance(artefacts, dict):
        library = artefacts.get("library")
        metadata = artefacts.get("metadata")
    else:
        library = metadata = None
    return ok, (
        f"exit {run.exit_code}, {run.verified} verified, library "
        f"{library}, metadata {metadata}"
    )
