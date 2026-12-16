#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14"
# dependencies = ["cyclopts==5.2.0", "cuprum==0.1.0"]
# ///
"""Prove the identity producer, its external consumer, and both controls.

The producer is ``crates/combobulate-identity``, a verified package whose
exported contracts a consumer is allowed to rely on. The consumer is
``tools/verifier-fixtures/identity-consumer``, a separate binary crate that
depends on the producer by path and calls only its public names. This script
runs the four steps the plan asks for, in this order, and refuses to report
success unless every one yields its intended outcome:

1. **Positive.** The consumer verifies, which requires the producer's bodies to
   verify first: ``cargo-verus`` checks the dependency chain before the
   consumer's proof. Both summaries must report zero errors.
2. **Negative.** One expected value in a scratch copy of the consumer is
   changed, and the copy must fail with exactly one consumer error. A build
   failure or an unsupported operation invalidates the experiment rather than
   counting as the rejection.
3. **Restored positive.** The original verifies again, so the substitution is
   the only thing that changed the outcome.
4. **Changed producer.** A weakened producer contract must make the consumer's
   proof fail. A run that reports success for both would mean the verifier read
   an older library.

Every step's raw status and output are kept beside the run so a reader can
re-derive the verdict rather than trust the summary line.

Run it from the repository root with the pinned Verus installed: ``make
verus-identity`` does.
"""

from __future__ import annotations

import re
import shutil
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured

ROOT = Path(__file__).resolve().parents[1]
PRODUCER = ROOT / "crates/combobulate-identity"
CONSUMER = ROOT / "tools/verifier-fixtures/identity-consumer"
# The one value the negative control changes: the proof at this assertion is the
# claim that identity kept the witness's second cell, so changing it must be the
# only difference between the two runs.
SEEDED_EXPECTATION = "assert(read == Some(-3i64));"
SEEDED_REPLACEMENT = "assert(read == Some(7i64));"
# The summary line every verifying run prints, e.g. "verification results:: 4
# verified, 0 errors". The counts are read from it rather than from the exit
# status, because the consumer's proof and a mutant's rejection both exit
# non-zero for reasons an exit status cannot tell apart.
SUMMARY = re.compile(r"verification results:: (?P<verified>\d+) verified, (?P<errors>\d+) errors")
# Variables Verus must not inherit: it sets its own toolchain and refuses to sit
# behind a compiler wrapper such as sccache.
INHERITED_VARIABLES = ("RUSTUP_TOOLCHAIN", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER")

app = App(help="Prove the identity producer and its external consumer.")


@dataclass(frozen=True, slots=True)
class Run:
    """One verifier invocation's captured facts; e.g. ``Run(0, 4, 0)``."""

    exit_code: int
    verified: int
    errors: int
    output: str

    @property
    def succeeded(self) -> bool:
        """Report whether this run verified something with no error."""
        return self.exit_code == 0 and self.verified > 0 and self.errors == 0


def summaries(output: str) -> list[tuple[int, int]]:
    """Return every ``(verified, errors)`` pair the output reported, in order.

    A verifying run prints one summary per crate it checked, so the producer and
    the consumer each contribute one. A run that printed none printed nothing a
    verdict can rest on.

    Examples
    --------
    >>> summaries("verification results:: 7 verified, 0 errors")
    [(7, 0)]
    """
    return [
        (int(match["verified"]), int(match["errors"]))
        for match in SUMMARY.finditer(output)
    ]


def verus(argv: list[str], cwd: Path, environment: dict[str, str]) -> Run:
    """Run one verifier command and capture its status, summaries and output."""
    unset = [flag for name in INHERITED_VARIABLES for flag in ("-u", name)]
    result = run_captured(["env", *unset, *argv], cwd=cwd, env=environment)
    found = summaries(result.output)
    verified = sum(item[0] for item in found)
    errors = sum(item[1] for item in found)
    # The overall run reports zero errors only when every crate did; an error in
    # the producer is an error in the run however the consumer fared.
    return Run(result.exit_code, verified, errors, result.output)


def cargo_verus(cargo: str, manifest: Path) -> list[str]:
    """Return the argv that verifies one manifest's crate and its dependencies."""
    return [
        cargo,
        "verus",
        "verify",
        "--manifest-path",
        str(manifest),
    ]


def _refresh_producer_fingerprint() -> None:
    """Touch the producer's source so the next run re-verifies it.

    ``cargo-verus`` caches a verified dependency, and a cached producer prints no
    ``verification results`` line. A positive run that reported only the
    consumer's summary would say nothing about the producer's bodies, so the
    producer's source is touched before every run that must show both. This is
    the same fingerprint refresh ``scripts/verus_probe.py`` performs, for the
    same reason.
    """
    (PRODUCER / "src/i64_vector.rs").touch()


def verify_manifest(cargo: str, manifest: Path, environment: dict[str, str]) -> Run:
    """Verify ``manifest``'s crate, including its path dependencies.

    The producer is forced to re-verify, so the summaries a caller reads cover
    both crates rather than only the one named by ``manifest``.
    """
    _refresh_producer_fingerprint()
    return verus(cargo_verus(cargo, manifest), ROOT, environment)


def positive(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Run the positive consumer proof and require both crates to verify."""
    run = verify_manifest(cargo, CONSUMER / "Cargo.toml", environment)
    log.write_text(run.output, encoding="utf-8")
    found = summaries(run.output)
    ok = (
        run.exit_code == 0
        and run.errors == 0
        and run.verified > 0
        and len(found) >= 2
        and all(errors == 0 for _, errors in found)
    )
    return ok, f"exit {run.exit_code}, {run.verified} verified over {len(found)} crates"


def negative(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Change one expected value and require exactly that assertion to fail.

    The consumer's source is copied into a scratch tree rather than edited in
    place, so an interrupted run cannot leave the tracked file changed. The copy
    is its own package, named so its own path is what the verifier reports.
    """
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as scratch:
        tree = Path(scratch)
        # Only the manifest and the source are copied: the fixture's own `target`
        # directory would make the copy large, and the lockfile is resolved for
        # the copy's own path dependencies.
        consumer = tree / "consumer"
        consumer.mkdir()
        shutil.copy2(CONSUMER / "Cargo.toml", consumer / "Cargo.toml")
        shutil.copytree(CONSUMER / "src", consumer / "src")
        source = consumer / "src/main.rs"
        original = source.read_text(encoding="utf-8")
        if original.count(SEEDED_EXPECTATION) != 1:
            return False, (
                f"the seeded expectation appears {original.count(SEEDED_EXPECTATION)} times, "
                "so the control could change more than one assertion"
            )
        source.write_text(
            original.replace(SEEDED_EXPECTATION, SEEDED_REPLACEMENT), encoding="utf-8"
        )
        run = verify_manifest(cargo, consumer / "Cargo.toml", environment)
    log.write_text(run.output, encoding="utf-8")
    consumer_errors = run.errors
    located = SEEDED_REPLACEMENT in run.output
    ok = (
        run.exit_code != 0
        and consumer_errors == 1
        and located
    )
    return ok, (
        f"exit {run.exit_code}, {consumer_errors} consumer errors, "
        f"seeded line reported: {located}"
    )


def stale_metadata(environment: dict[str, str], cargo: str, log: Path) -> tuple[bool, str]:
    """Require a changed producer to stop the consumer from verifying.

    The consumer reuses its target directory, so a producer change forces a
    rebuild of both crates. A run that reports success for the consumer after
    the producer's contract changed would mean the verifier read an older
    library, which is the stale-metadata failure the plan names. The changed
    producer's source is restored whether or not the run behaves.
    """
    source = PRODUCER / "src/i64_vector.rs"
    original = source.read_text(encoding="utf-8")
    # Weakening the identity contract is the smallest change that must break a
    # consumer relying on it: the proof's assertion that the cells are preserved
    # would no longer be derivable.
    changed = original.replace(
        "#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@ == view@))]\npub const fn identity_i64",
        "#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@.len() == view@.len()))]\npub const fn identity_i64",
    )
    if changed == original:
        return False, "the stale-metadata substitution did not apply"
    try:
        source.write_text(changed, encoding="utf-8")
        run = verify_manifest(cargo, CONSUMER / "Cargo.toml", environment)
    finally:
        source.write_text(original, encoding="utf-8")
    log.write_text(run.output, encoding="utf-8")
    ok = run.exit_code != 0 and run.errors > 0
    return ok, f"exit {run.exit_code}, {run.errors} errors after a weakened producer contract"


@app.default
def main(
    *,
    cargo_verus_binary: Annotated[str, Parameter(env_var="CARGO_VERUS")] = "",
    z3: Annotated[Path | None, Parameter(env_var="VERUS_Z3_PATH")] = None,
    output: Path | None = None,
) -> int:
    """Run the positive, negative and restored controls and report each one.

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
    # compare against. The plan's "fresh directory per candidate" is what makes
    # the negative and restored runs evidence about the substitution rather than
    # about a cached verdict.
    environment = {
        "VERUS_Z3_PATH": str(z3.resolve()),
        "CARGO_TARGET_DIR": str(ROOT / "target/verus-identity"),
    }
    logs: Path
    if output is None:
        logs = Path(tempfile.mkdtemp(dir=ROOT / "target"))
    else:
        logs = output
        logs.mkdir(parents=True, exist_ok=True)
    steps = [
        ("positive", positive(environment, cargo_verus_binary, logs / "positive.log")),
        ("negative", negative(environment, cargo_verus_binary, logs / "negative.log")),
        ("restored-positive", positive(environment, cargo_verus_binary, logs / "restored.log")),
        (
            "changed-producer",
            stale_metadata(environment, cargo_verus_binary, logs / "changed-producer.log"),
        ),
    ]
    failures = 0
    for name, (ok, detail) in steps:
        print(f"{name}: {'ok' if ok else 'FAILED'} ({detail})", flush=True)
        failures += not ok
    print(f"{len(steps) - failures} steps matched, {failures} did not", flush=True)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(app())
