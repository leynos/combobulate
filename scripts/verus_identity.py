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
runs these steps in order and refuses to report success unless each yields its
intended outcome:

1. **Positive.** The consumer verifies, which requires the producer's bodies to
   verify first.
2. **Artefacts.** The actual imported producer ``.rmeta`` and sibling ``.vir``
   are bound to the source, consumer lockfile, revision, features, target and
   tool identity in ``identity-artefacts.json``, published only on success.
3. **Ordinary.** The verifier-free consumer builds, runs and prints ``-3``,
   with a graph carrying only the consumer and the producer.
4. **Negative.** One expected value in a scratch copy of the consumer is
   changed; the copy must fail at exactly that assertion line.
5. **Restored positive.** The original verifies again.
6. **Changed producer.** A weakened producer contract must fail exactly its two
   witness assertions in the producer's own contract module.
7. **Identity preservation.** An empty identity body must fail the identity
   postcondition at its exact line.
8. **Wrong cells.** A read body returning the first cell must fail its
   postcondition at its exact contract line.
9. **Route reversal.** Mutating the ordinary consumer's route expectation to a
   reversed non-palindrome must fail the binary.
10. **Swapped metadata.** Metadata from the changed producer copied over a
    fresh positive build must be refused by the digest preflight before the
    consumer is verified.
11. **Missing metadata.** Deleting the producer's ``.vir`` must refuse before
    any consumer verification summary.
12. **Missing library.** Deleting the producer's library must be refused by
    the digest preflight before the consumer is verified.
13. **Failed rebuild.** Breaking the producer source must fail the rebuild at
    that scratch source with old outputs present and no verification summary.
14. **Final positive.** The producer and consumer verify cleanly once more.

The steps live in the role-split ``verus_identity_*`` modules; this file is
the pipeline and command-line entry point. Every step's raw status and output
are kept beside the run, with an ``identity-status.json`` summary of which
steps ran, which were skipped and why each failed, so a reader can re-derive
the verdict.

Run it from the repository root with the pinned Verus installed: ``make
verus-identity`` does.
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

sys.path.insert(0, str(Path(__file__).resolve().parent))

from verus_identity_artefacts import artefact_manifest
from verus_identity_controls import negative, positive
from verus_identity_mutations import (
    identity_preservation,
    route_reversal,
    stale_metadata,
    wrong_cells,
)
from verus_identity_ordinary import ordinary_check
from verus_identity_rebuild import (
    failed_rebuild,
    missing_library,
    missing_metadata,
    swapped_metadata,
)
from verus_identity_scratch import ROOT, scratch_parent

app = App(help="Prove the identity producer and its external consumer.")

Step = Callable[[dict[str, str], str, Path], tuple[bool, str]]


def _verus_environment(cargo_verus_binary: str, z3: Path) -> dict[str, str]:
    """Return the environment that isolates and provisions one Verus run.

    A dedicated target directory keeps a proof run from queueing behind an
    editor's `cargo check`, and gives every step the same fresh build to
    compare against. The Verus release directory is put on `PATH`: `cargo-verus`
    locates the `verus` binary by name, and a hosted runner does not have that
    directory on `PATH` (the install action reports the binary path instead of
    exporting `PATH`), so without this every `cargo-verus` call fails at once
    with `env: 'verus': No such file or directory`.
    """
    verus_dir = str(Path(cargo_verus_binary).resolve().parent)
    return {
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


def _log_directory(output: Path | None) -> Path:
    """Return the directory that receives each step's raw log."""
    if output is None:
        return Path(tempfile.mkdtemp(dir=scratch_parent()))
    output.mkdir(parents=True, exist_ok=True)
    return output


def _step_plan() -> list[tuple[str, str, Step]]:
    """Return the ordered proof steps and the log file each writes."""
    return [
        ("positive", "positive.log", positive),
        ("artefacts", "artefacts.log", artefact_manifest),
        ("ordinary", "ordinary.log", ordinary_check),
        ("negative", "negative.log", negative),
        ("restored-positive", "restored.log", positive),
        ("changed-producer", "changed-producer.log", stale_metadata),
        ("identity-preservation", "identity-preservation.log", identity_preservation),
        ("wrong-cells", "wrong-cells.log", wrong_cells),
        ("route-reversal", "route-reversal.log", route_reversal),
        ("swapped-metadata", "swapped-metadata.log", swapped_metadata),
        ("missing-metadata", "missing-metadata.log", missing_metadata),
        ("missing-library", "missing-library.log", missing_library),
        ("failed-rebuild", "failed-rebuild.log", failed_rebuild),
        # Restore the positive after the artefact and rebuild controls, so the
        # last observed state is a clean producer.
        ("final-positive", "final.log", positive),
    ]


def _run_plan(
    plan: list[tuple[str, str, Step]],
    environment: dict[str, str],
    cargo_verus_binary: str,
    logs: Path,
) -> list[tuple[str, Path, tuple[bool, str]]]:
    """Run steps in order and stop at the first one that misses its outcome."""
    steps = []
    for name, filename, step in plan:
        step_log = logs / filename
        # Each step runs only after the previous one matched, so a failed control
        # stops the run rather than letting later steps look like success.
        outcome = step(environment, cargo_verus_binary, step_log)
        steps.append((name, step_log, outcome))
        if not outcome[0]:
            break
    return steps


def _clear_previous(logs: Path, plan: list[tuple[str, str, Step]]) -> None:
    """Remove this driver's earlier files so a failed run leaves no stale log."""
    names = [filename for _, filename, _ in plan] + [
        "identity-status.json",
        "identity-artefacts.json",
        "identity-ordinary.json",
    ]
    for name in names:
        (logs / name).unlink(missing_ok=True)


def _write_status(
    plan: list[tuple[str, str, Step]],
    steps: list[tuple[str, Path, tuple[bool, str]]],
    logs: Path,
) -> None:
    """Write the retained status manifest for the steps that ran and were skipped."""
    entries = [
        {
            "name": name,
            "ok": ok,
            "detail": detail,
            "log": step_log.name,
            "log_exists": step_log.exists(),
        }
        for name, step_log, (ok, detail) in steps
    ]
    skipped = [name for name, _, _ in plan[len(steps):]]
    failures = sum(not ok for _, _, (ok, _) in steps)
    document = {
        "schema_version": 1,
        "steps": entries,
        "skipped": skipped,
        "matched": len(steps) - failures,
        "did_not_match": failures + len(skipped),
    }
    (logs / "identity-status.json").write_text(
        json.dumps(document, indent=2) + "\n", encoding="utf-8"
    )


def _report(
    plan: list[tuple[str, str, Step]],
    steps: list[tuple[str, Path, tuple[bool, str]]],
) -> int:
    """Print each step's result and return the pipeline's exit status."""
    failures = 0
    for name, step_log, (ok, detail) in steps:
        print(f"{name}: {'ok' if ok else 'FAILED'} ({detail})", flush=True)
        if not ok and step_log.exists():
            # A failed step must name why in the step's own output: the hosted
            # job log is the only place a reader can see it, and the per-step
            # file otherwise disappears with the temporary directory.
            print(_tail(step_log), flush=True)
        failures += not ok
    skipped = len(plan) - len(steps)
    if skipped:
        print(f"{skipped} steps skipped after a failed step", flush=True)
    print(f"{len(steps) - failures} steps matched, {failures + skipped} did not", flush=True)
    return 1 if failures or skipped else 0


@app.default
def main(
    *,
    cargo_verus_binary: Annotated[str, Parameter(env_var="CARGO_VERUS")] = "",
    z3: Annotated[Path | None, Parameter(env_var="VERUS_Z3_PATH")] = None,
    output: Path | None = None,
) -> int:
    """Run the identity steps and report each one's intended outcome.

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
    environment = _verus_environment(cargo_verus_binary, z3)
    logs = _log_directory(output)
    plan = _step_plan()
    _clear_previous(logs, plan)
    steps = _run_plan(plan, environment, cargo_verus_binary, logs)
    _write_status(plan, steps, logs)
    return _report(plan, steps)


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
