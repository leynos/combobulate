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

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured
from verus_identity_controls import INHERITED_VARIABLES, Run, summaries, verify_manifest
from verus_identity_scratch import (
    CONSUMER,
    CONSUMER_LOCK,
    CONSUMER_SOURCE,
    PRODUCER,
    ROOT,
    compiler_artifacts,
    consumer_externs,
    disposable_tree,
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


def _producer_artifacts(output: str) -> tuple[Path | None, Path | None]:
    """Return the producer ``.rmeta`` and sibling ``.vir`` named by this build."""
    libraries = [
        Path(name)
        for artifact in compiler_artifacts(output, "combobulate_identity")
        for name in artifact.get("filenames", [])
        if name.endswith(".rmeta")
    ]
    if len(libraries) != 1:
        return None, None
    library = libraries[0].resolve()
    return library, library.with_suffix(".vir")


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


def _tool_evidence(environment: dict[str, str]) -> dict[str, object]:
    """Return revision, target, versions and flags for the manifest."""
    cargo_verbose = _version_output(["cargo", "-vV"], environment)
    lines = cargo_verbose.splitlines()
    host = next(
        (line.split(":", 1)[1].strip() for line in lines if line.startswith("host:")),
        "",
    )
    rustc_release = next(
        (line.split(":", 1)[1].strip() for line in lines if line.startswith("release:")),
        "",
    )
    revision = run_captured(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, env=environment
    ).output.strip()
    return {
        "revision": revision,
        "target": {"triple": host, "profile": "dev"},
        "tool_versions": {
            "verus": (ROOT / "tools/verus/VERSION").read_text(encoding="utf-8").strip(),
            "rustc": rustc_release,
            "cargo": lines[0] if lines else "",
            "z3": _version_output([environment["VERUS_Z3_PATH"], "--version"], environment),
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


def _build_evidence(
    run: Run,
    scratch_producer: Path,
    scratch_consumer_manifest: Path,
    environment: dict[str, str],
) -> tuple[bool, dict[str, object]]:
    """Validate one verbose build and assemble its evidence record."""
    library, metadata = _producer_artifacts(run.output)
    artifact = _producer_artifact(run.output)
    bindings = consumer_externs(run.output)
    named = [path for name, path in bindings if name == "combobulate_identity"]
    found = summaries(run.output)
    producer_and_consumer = len(found) >= 2 and found[-2:] == [(12, 0), (6, 0)]
    copied_manifest = scratch_consumer_manifest.read_bytes() == (
        CONSUMER / "Cargo.toml"
    ).read_bytes()
    copied_producer = all(
        (scratch_producer / entry["path"].removeprefix("crates/combobulate-identity/")).read_bytes()
        == (ROOT / entry["path"]).read_bytes()
        for entry in _sources()
    )
    actual_import = (
        len(named) == 1
        and library is not None
        and named[0].resolve() == library
    )
    ok = (
        run.exit_code == 0
        and run.errors == 0
        and producer_and_consumer
        and all(errors == 0 for _, errors in found)
        and library is not None
        and metadata is not None
        and metadata.exists()
        and artifact is not None
        and actual_import
        and copied_manifest
        and copied_producer
    )
    package = tomllib.loads((PRODUCER / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    evidence = _tool_evidence(environment)
    record: dict[str, object] = {
        **evidence,
        "package": {
            "name": package["name"],
            "version": package["version"],
            "manifest": _entry(PRODUCER / "Cargo.toml"),
        },
        "producer_sources": _sources(),
        "features": artifact.get("features", []) if artifact else [],
        "artefacts": {
            "library": _entry(library) if library else None,
            "metadata": _entry(metadata) if metadata else None,
        },
        "consumer": {
            **_consumer_evidence(),
            "imports": [
                {"name": name, "path": _record_path(path), "sha256": _digest(path)}
                for name, path in bindings
                if path.exists()
            ],
            "actual_import_matches_library": actual_import,
            "copied_manifest_matches": copied_manifest,
            "copied_producer_matches": copied_producer,
        },
        "verification": {
            "exit_code": run.exit_code,
            "summaries": found,
            "verified": run.verified,
            "errors": run.errors,
        },
    }
    return ok, record


def artefact_manifest(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Build into a fresh scratch tree and publish evidence only after validation."""
    evidence = log.parent / "identity-artefacts.json"
    evidence.unlink(missing_ok=True)
    with disposable_tree() as scratch:
        run = verify_manifest(
            cargo,
            scratch.consumer_manifest,
            environment,
            refresh_source=scratch.producer_source,
            verbose=True,
        )
        log.write_text(run.output, encoding="utf-8")
        ok, record = _build_evidence(
            run, scratch.producer, scratch.consumer_manifest, environment
        )
    if ok:
        evidence.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    artefacts = record.get("artefacts", {})
    return ok, (
        f"exit {run.exit_code}, {run.verified} verified, library "
        f"{artefacts.get('library')}, metadata {artefacts.get('metadata')}"
    )
