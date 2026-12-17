#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14"
# dependencies = ["cyclopts==5.2.0", "cuprum==0.1.0"]
# ///
"""Prove the identity producer, its external consumer, and every control.

The producer is ``crates/combobulate-identity``, a verified package whose
exported contracts a consumer is allowed to rely on. The consumer is
``tools/verifier-fixtures/identity-consumer``, a separate binary crate that
depends on the producer by path and calls only its public names. This script
runs eight steps in order and refuses to report success unless each yields its
intended outcome:

1. **Positive.** The consumer verifies, which requires the producer's bodies to
   verify first: ``cargo-verus`` checks the dependency chain before the
   consumer's proof.
2. **Artefacts.** The producer's library and verification metadata are bound to
   the source, lock and pinned-tool identity in ``identity-artefacts.json``.
3. **Negative.** One expected value in a scratch copy of the consumer is
   changed; the copy must fail with exactly one consumer error.
4. **Restored positive.** The original verifies again.
5. **Changed producer.** A weakened producer contract must be rejected in the
   producer's own source.
6. **Wrong cells.** A ``read_i64`` body that returns the first cell must fail
   its postcondition.
7. **Missing library.** Deleting the producer artefacts must force a clean
   rebuild, not a cached success.
8. **Final positive.** The producer and consumer verify cleanly once more.

The steps themselves live in ``verus_identity_controls``; this file is the
pipeline and command-line entry point. Every step's raw status and output are
kept beside the run so a reader can re-derive the verdict.

Run it from the repository root with the pinned Verus installed: ``make
verus-identity`` does.
"""

from __future__ import annotations

import os
import sys
import tempfile
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_artefacts import artefact_manifest, missing_library
from verus_identity_controls import (
    _scratch_parent,
    negative,
    positive,
    stale_metadata,
    wrong_cells,
)

ROOT = Path(__file__).resolve().parents[1]

app = App(help="Prove the identity producer and its external consumer.")




@app.default
def main(
    *,
    cargo_verus_binary: Annotated[str, Parameter(env_var="CARGO_VERUS")] = "",
    z3: Annotated[Path | None, Parameter(env_var="VERUS_Z3_PATH")] = None,
    output: Path | None = None,
) -> int:
    """Run the eight steps and report each one's intended outcome.

    Parameters
    ----------
    cargo_verus_binary
        The installed release's ``cargo-verus``; required, because nothing here
        installs a verifier.
    z3
        The Z3 binary, read from ``VERUS_Z3_PATH``.
    output
        Directory to keep the logs in; a temporary one when omitted.
    """
    if not cargo_verus_binary:
        raise SystemExit("set CARGO_VERUS to the installed cargo-verus")
    if z3 is None:
        raise SystemExit("set VERUS_Z3_PATH or pass --z3")
    # A dedicated target directory keeps a proof run from queueing behind an
    # editor's `cargo check`, and gives every step the same fresh build to
    # compare against. The Verus release directory is put on `PATH`: `cargo-verus`
    # locates the `verus` binary by name, and a hosted runner does not have that
    # directory on `PATH` (the install action reports the binary path instead of
    # exporting `PATH`), so without this every `cargo-verus` call fails at once
    # with `env: 'verus': No such file or directory`.
    verus_dir = str(Path(cargo_verus_binary).resolve().parent)
    environment = {
        "VERUS_Z3_PATH": str(z3.resolve()),
        "CARGO_TARGET_DIR": str(ROOT / "target/verus-identity"),
        "PATH": _with_prefix(verus_dir),
        # Replace the repository's rustflags outright, as `verus_probe.py` and
        # `verus_kernel.py` do. The repository `.cargo/config.toml` selects the
        # `native-clang-linker.sh` wrapper with `-fuse-ld=mold`; the Verus job on
        # the hosted runner has no `mold`, so every build script's link failed.
        # Assigning `RUSTFLAGS` displaces those defaults, and Verus's own
        # toolchain links with its bundled lld.
        "RUSTFLAGS": "-D warnings",
        "CARGO_ENCODED_RUSTFLAGS": "-D\x1fwarnings",
        "CARGO_PROFILE_DEV_CODEGEN_BACKEND": "llvm",
    }
    logs: Path
    if output is None:
        logs = Path(tempfile.mkdtemp(dir=_scratch_parent()))
    else:
        logs = output
        logs.mkdir(parents=True, exist_ok=True)
    steps = [
        ("positive", logs / "positive.log",
         positive(environment, cargo_verus_binary, logs / "positive.log")),
        ("artefacts", logs / "artefacts.log",
         artefact_manifest(environment, cargo_verus_binary, logs / "artefacts.log")),
        ("negative", logs / "negative.log",
         negative(environment, cargo_verus_binary, logs / "negative.log")),
        ("restored-positive", logs / "restored.log",
         positive(environment, cargo_verus_binary, logs / "restored.log")),
        (
            "changed-producer", logs / "changed-producer.log",
            stale_metadata(environment, cargo_verus_binary, logs / "changed-producer.log"),
        ),
        (
            "wrong-cells", logs / "wrong-cells.log",
            wrong_cells(environment, cargo_verus_binary, logs / "wrong-cells.log"),
        ),
        (
            "missing-library", logs / "missing-library.log",
            missing_library(environment, cargo_verus_binary, logs / "missing-library.log"),
        ),
        # Restore the positive after the artefact and rebuild controls, so the
        # last observed state is a clean producer.
        ("final-positive", logs / "final.log",
         positive(environment, cargo_verus_binary, logs / "final.log")),
    ]
    failures = 0
    for name, step_log, (ok, detail) in steps:
        print(f"{name}: {'ok' if ok else 'FAILED'} ({detail})", flush=True)
        if not ok and step_log.exists():
            # A failed step must name why in the step's own output: the hosted
            # job log is the only place a reader can see it, and the per-step
            # file otherwise disappears with the temporary directory.
            print(_tail(step_log), flush=True)
        failures += not ok
    print(f"{len(steps) - failures} steps matched, {failures} did not", flush=True)
    return 1 if failures else 0


def _tail(log: Path, lines: int = 20) -> str:
    """Return the last ``lines`` of a step log, bounded for a job transcript."""
    text = log.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(text[-lines:])


def _with_prefix(directory: str) -> str:
    """Return ``PATH`` with ``directory`` first, preserving the existing entries.

    ``cargo-verus`` finds its sibling ``verus`` binary on ``PATH``; putting the
    release directory first guarantees that lookup succeeds on a runner whose
    ``PATH`` never named it.
    """
    current = os.environ.get("PATH", "")
    return directory if not current else f"{directory}{os.pathsep}{current}"


if __name__ == "__main__":
    sys.exit(app())
