#!/usr/bin/env python3
"""Disposable identity fixtures and paired diagnostics for proof controls.

Every mutation control copies the producer and the external consumer into a
temporary workspace under ``target/`` before changing a source file. The
tracked files are never edited, so an interrupted run cannot leave a mutant in
the checkout. The helpers also pair each Verus diagnostic with the source line
it names, because an assertion kind or a file name alone does not prove which
obligation failed.

Nothing here installs a verifier or decides whether a run passed; those rules
belong to the control modules and ``scripts/verus_identity.py``.
"""

from __future__ import annotations

import json
import re
import shutil
import tempfile
from collections.abc import Generator
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from verus_kernel_diagnostic import diagnostics

ROOT = Path(__file__).resolve().parents[1]
PRODUCER = ROOT / "crates/combobulate-identity"
CONSUMER = ROOT / "tools/verifier-fixtures/identity-consumer"
PRODUCER_SOURCE = PRODUCER / "src/i64_vector.rs"
PRODUCER_CONTRACT = PRODUCER / "src/i64_vector_contract.rs"
CONSUMER_SOURCE = CONSUMER / "src/main.rs"
CONSUMER_LOCK = CONSUMER / "Cargo.lock"

# The consumer has its own lockfile, so the scratch copy needs the workspace
# metadata its producer manifest inherits (`edition.workspace`,
# `repository.workspace` and `[lints] workspace = true`). The consumer keeps its
# own `[workspace]` table and resolves the producer by the same relative path as
# the tracked fixture.
_SCRATCH_MANIFEST = """[workspace]
members = ["crates/combobulate-identity"]
resolver = "3"

[workspace.package]
edition = "2024"
repository = "https://github.com/leynos/combobulate"

[workspace.lints.rust]
unexpected_cfgs = { level = "deny", check-cfg = ['cfg(kani)', 'cfg(verus_keep_ghost)'] }
unknown_lints = "deny"
renamed_and_removed_lints = "deny"
unsafe_code = "forbid"
missing_docs = "deny"
"""

_RUNNING = re.compile(r"^\s*Running `(?P<command>[^`]*)`$")
_EXTERN = re.compile(r"--extern\s+(?P<name>[^\s=]+)=(?P<path>[^\s`]+)")
_OUT_DIR = re.compile(r"--out-dir\s+(?P<path>[^\s`]+)")
_EXTRA_FILENAME = re.compile(r"-C\s+extra-filename=(?P<suffix>[^\s`]+)")


@dataclass(frozen=True)
class Scratch:
    """A disposable copy of the producer and consumer under ``target/``."""

    root: Path

    @property
    def producer(self) -> Path:
        """Return the scratch producer crate directory."""
        return self.root / "crates/combobulate-identity"

    @property
    def consumer(self) -> Path:
        """Return the scratch consumer crate directory."""
        return self.root / "tools/verifier-fixtures/identity-consumer"

    @property
    def producer_source(self) -> Path:
        """Return the scratch producer's certified-operations source."""
        return self.producer / "src/i64_vector.rs"

    @property
    def producer_contract(self) -> Path:
        """Return the scratch producer's exported-contract source."""
        return self.producer / "src/i64_vector_contract.rs"

    @property
    def consumer_source(self) -> Path:
        """Return the scratch consumer's main source."""
        return self.consumer / "src/main.rs"

    @property
    def consumer_manifest(self) -> Path:
        """Return the scratch consumer's manifest."""
        return self.consumer / "Cargo.toml"


def scratch_parent() -> Path:
    """Return the ``target`` directory scratch trees live under, creating it."""
    parent = ROOT / "target"
    parent.mkdir(parents=True, exist_ok=True)
    return parent


@contextmanager
def disposable_tree() -> Generator[Scratch]:
    """Yield a disposable producer and consumer copy, removing it on exit."""
    with tempfile.TemporaryDirectory(prefix="identity-", dir=scratch_parent()) as directory:
        scratch = Scratch(Path(directory))
        scratch.producer.mkdir(parents=True)
        shutil.copy2(PRODUCER / "Cargo.toml", scratch.producer / "Cargo.toml")
        shutil.copytree(PRODUCER / "src", scratch.producer / "src")
        scratch.consumer.mkdir(parents=True)
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copy2(CONSUMER / name, scratch.consumer / name)
        shutil.copytree(CONSUMER / "src", scratch.consumer / "src")
        (scratch.root / "Cargo.toml").write_text(_SCRATCH_MANIFEST, encoding="utf-8")
        yield scratch


@dataclass(frozen=True)
class ConsumerCopy:
    """A disposable copy of the external consumer whose path stays under target."""

    root: Path

    @property
    def manifest(self) -> Path:
        """Return the copied consumer's manifest."""
        return self.root / "Cargo.toml"

    @property
    def source(self) -> Path:
        """Return the copied consumer's main source."""
        return self.root / "src/main.rs"


@contextmanager
def disposable_consumer() -> Generator[ConsumerCopy]:
    """Yield a consumer-only copy whose relative producer path reaches the repository.

    A temporary directory directly under ``target/`` is three levels below the
    repository root, which is the same depth as
    ``tools/verifier-fixtures/identity-consumer``, so the fixture's
    ``../../../crates/combobulate-identity`` path resolves unchanged.
    """
    with tempfile.TemporaryDirectory(prefix="consumer-", dir=scratch_parent()) as directory:
        copy = ConsumerCopy(Path(directory) / "consumer")
        copy.root.mkdir(parents=True)
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copy2(CONSUMER / name, copy.root / name)
        shutil.copytree(CONSUMER / "src", copy.root / "src")
        yield copy


def replace_once(path: Path, original: str, replacement: str) -> bool:
    """Replace the one occurrence of ``original`` in ``path``, or report refusal.

    A substitution that matches zero times or more than once is refused: a
    control that silently changed nothing, or changed more than the one site it
    intended, would not be evidence about the obligation under test.
    """
    text = path.read_text(encoding="utf-8")
    if text.count(original) != 1:
        return False
    path.write_text(text.replace(original, replacement, 1), encoding="utf-8")
    return True


def line_containing(path: Path, needle: str) -> int | None:
    """Return the unique one-based line containing ``needle``, or ``None``."""
    matches = [index for index, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
               if needle in line]
    return matches[0] if len(matches) == 1 else None


def lines_containing(path: Path, needle: str) -> tuple[int, ...]:
    """Return every one-based line containing ``needle``, in file order."""
    return tuple(index for index, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
                 if needle in line)


def located_diagnostics(output: str, base: Path) -> list[tuple[str, Path, int]]:
    """Return every located Verus error as ``(text, resolved path, line)``.

    ``verus_kernel_diagnostic.diagnostics`` pairs an ``error:`` line with the
    first ``-->`` location that follows it. Relative paths are resolved against
    ``base`` because the consumer is compiled with ``src/main.rs`` while the
    producer is reported with its absolute path.
    """
    found = []
    for item in diagnostics(output):
        if item.path is None or item.line is None:
            continue
        path = item.path if item.path.is_absolute() else base / item.path
        found.append((item.text, path.resolve(), item.line))
    return found


def running_commands(output: str) -> list[str]:
    """Return every Cargo ``Running `` command line in ``output``, in order."""
    commands = []
    for line in output.splitlines():
        match = _RUNNING.match(line)
        if match is not None:
            commands.append(match["command"])
    return commands


def compiler_artifacts(output: str, target: str) -> list[dict[str, Any]]:
    """Return Cargo JSON ``compiler-artifact`` messages for ``target``."""
    found: list[dict[str, Any]] = []
    for line in output.splitlines():
        if not line.startswith("{"):
            continue
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if message.get("reason") != "compiler-artifact":
            continue
        if message.get("target", {}).get("name") == target:
            found.append(message)
    return found


def producer_artifacts(output: str) -> tuple[Path | None, Path | None]:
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


def consumer_externs(output: str) -> list[tuple[str, Path]]:
    """Return every ``--extern`` binding on the consumer's ``rustc`` command."""
    bindings: list[tuple[str, Path]] = []
    for command in running_commands(output):
        if "--crate-name identity_consumer" not in command:
            continue
        for match in _EXTERN.finditer(command):
            bindings.append((match["name"], Path(match["path"])))
    return bindings


def producer_running_vir(output: str) -> Path | None:
    """Derive the producer's emitted ``.vir`` path from its ``Running`` line.

    A failed producer build emits no Cargo JSON artifact, but Verus still writes
    the changed metadata. Its path is ``<out-dir>/libcombobulate_identity<suffix>.vir``
    where ``suffix`` is the compiler's ``-C extra-filename`` value.
    """
    matches = []
    for command in running_commands(output):
        if "--crate-name combobulate_identity" not in command:
            continue
        out_dir = _OUT_DIR.search(command)
        extra = _EXTRA_FILENAME.search(command)
        if out_dir is not None and extra is not None:
            matches.append(Path(out_dir["path"]) /
                           f"libcombobulate_identity{extra['suffix']}.vir")
    return matches[-1] if matches else None
