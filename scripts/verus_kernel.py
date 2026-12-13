#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = [
#     "cyclopts==5.2.0",
#     "cuprum==0.1.0",
#     "tree-sitter==0.25.2",
#     "tree-sitter-rust==0.24.2",
# ]
# ///
"""Verify each shipped kernel against its contract and reject its mutants.

The kernels are described by :mod:`verus_kernel_table`: one entry per kernel,
naming its positive and mutant roots, its contract and shipped body, the
mutants it owes and the clauses each must fail. Each positive root includes the
production file by ``#[path]`` and must report exactly its pinned ``N verified,
0 errors`` with no partial-verification suffix. Each mutant runs alone with
``--verify-root --verify-function=<name>``.

A body-tier mutant per kernel is produced by copying the production file into
a scratch directory under ``target/`` and replacing the checked operation with
a wrapping one. It must fail an obligation located in its own annotations,
which is what shows a shipped body's own annotation catches a wrong body rather
than only a wrong wrapper.

This module is the pipeline: it builds each helper argv, captures the log and
writes the record. What counts as a verdict is decided in
``verus_kernel_verdicts``, which reads a log and nothing else.

The observations, their digests and the pinned tool identities are committed
under ``tools/verifier-fixtures/verus-kernel/``. The add kernel's record is a
development artefact whose admission belongs to PF05.proof@2.3.5 (DL-1); each
kernel entry states its own admission in ``provenance.json``.

The solver arrives as ``VERUS_Z3_PATH``, which ``make verus-kernel`` exports
and the shared install-prover-tools action sets on the hosted runners. Nothing
here resolves or installs a prover: a missing solver is reported as itself.

For example, ``make verus-kernel`` runs every kernel's roots and prints one
line per verdict.
"""

from __future__ import annotations

import shlex
import shutil
import sys
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured
from kernel_record import (
    ROOT,
    exact_digest,
    portable_argument,
    portable_log,
)
from verus_kernel_body import MUTATIONS
from verus_kernel_record import write_record
from verus_kernel_table import ADD, KERNELS, KernelProof, by_name
from verus_kernel_verdicts import (
    MutantRequest,
    _qualify_body,
    _qualify_mutant,
    _qualify_positive,
)

# Variables the verifier must not inherit. Verus sets its own toolchain, and a
# compiler wrapper such as sccache would sit in front of it; Verus refuses to
# start behind one. cuprum overlays variables and cannot unset one, so each
# command runs through `env -u`.
INHERITED_VARIABLES = ("RUSTUP_TOOLCHAIN", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER")

app = App(help="Verify the shipped kernels and reject their seeded mutants.")


@app.default
def main(
    *,
    prover_tools: Annotated[str, Parameter(env_var="PROVER_TOOLS")] = "prover-tools",
    output_dir: Path | None = None,
    verus_installation: Path | None = None,
    z3: Annotated[Path | None, Parameter(env_var="VERUS_Z3_PATH")] = None,
) -> None:
    """Run every kernel's roots and print one line per verdict.

    Parameters
    ----------
    prover_tools
        Command prefix that invokes the pinned prover helper.
    output_dir
        Directory receiving the logs; defaults to each kernel's committed
        observations. When supplied, each kernel writes beneath its own name so
        one kernel's logs cannot replace another's.
    verus_installation
        Installed Verus release; the pin under ``tools/verus/VERSION`` when
        omitted.
    z3
        The Z3 binary; read from ``VERUS_Z3_PATH``, which the shared install
        action sets.
    """
    if z3 is None:
        raise SystemExit("set VERUS_Z3_PATH or pass --z3")
    version = (ROOT / "tools/verus/VERSION").read_text().strip()
    installation = verus_installation or ROOT / ".verus" / version / "verus"
    solver = z3.resolve()
    environment = _verus_environment(solver)
    invocation = _Invocation(prover_tools, installation)
    for entry in KERNELS:
        output = (output_dir / entry.name).resolve() if output_dir else entry.observations
        observations = _run_kernel(entry, _Context(invocation, output, environment))
        if output_dir is None and entry.write_record:
            write_record(entry, version, solver, observations)


class _Invocation:
    """One pinned-helper invocation, holding the two settings every run shares.

    Running through ``prover-tools verus run`` rather than the Verus binary
    directly is what makes the Make target's contract meaningful: the argument
    vector the helper receives is the one a real run uses.
    """

    def __init__(self, prover_tools: str, installation: Path) -> None:
        """Split the pinned helper command and remember the Verus binary.

        The pin arrives as one shell-quoted string, so it is split rather than
        passed whole: the helper has to see its own arguments separately, as
        ``uv tool run --from … prover-tools`` does.
        """
        self._prefix = shlex.split(prover_tools)
        self._installation = installation

    def command(self, proof_file: Path, *selection: str) -> list[str]:
        """Return the helper argv for one proof root and its function selection."""
        return [
            *self._prefix,
            "verus", "run",
            "--repo-root", str(ROOT),
            "--proof-file", str(proof_file),
            "--verus-bin", str(self._installation),
            "--extra-arg=--crate-type=lib",
            "--extra-arg=--edition=2024",
            *selection,
        ]


class _Context:
    """The settings every observation in one kernel run shares.

    They are fixed for the whole run and meaningless apart — an output
    directory without the environment that decides which solver those logs
    describe is not a context. Bundling them keeps each builder's own
    parameter, its kernel entry, readable without a trailing list of constants.
    """

    def __init__(
        self, invocation: _Invocation, output: Path, environment: dict[str, str]
    ) -> None:
        """Remember the invocation, where logs go, and the overlaid environment."""
        self.invocation = invocation
        self.output = output
        self.environment = environment


def _run_kernel(entry: KernelProof, context: _Context) -> list[dict]:
    """Run one kernel's candidates and print its verdict lines."""
    observations = [_positive(entry, context)]
    for name, clauses in entry.mutants.items():
        observations.append(_mutant(entry, context, name, clauses))
    body = _body_mutant(entry, context)
    if body is not None:
        observations.append(body)
    _report(entry, observations)
    return observations


def _portable_path(path: Path) -> str:
    """Render a path relative to the repository when it is inside it.

    A log under the repository is recorded relative to ``ROOT``, which is what
    a reader comparing the record against the tree expects. A path outside it
    — an external ``--output-dir``, or a working directory the caller supplied
    — cannot be relative, so it is rendered with the stable markers instead of
    raising from ``relative_to``.
    """
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return portable_argument(str(path))


def _verus_environment(z3_path: Path) -> dict[str, str]:
    """Return the variables overlaid on every child environment.

    They bind the solver, carry the warnings-as-errors policy through both
    spellings, and name LLVM for any dev-profile backend an opt-in selects.
    """
    return {
        "VERUS_Z3_PATH": str(z3_path),
        "RUSTFLAGS": "-D warnings",
        "CARGO_ENCODED_RUSTFLAGS": "-D\x1fwarnings",
        "CARGO_PROFILE_DEV_CODEGEN_BACKEND": "llvm",
    }


def _without_inherited_variables(argv: list[str]) -> list[str]:
    """Return ``argv`` run through ``env -u`` for every inherited variable."""
    unset = [flag for name in INHERITED_VARIABLES for flag in ("-u", name)]
    return ["env", *unset, *argv]


def _capture(
    argv: list[str], cwd: Path, output: Path, environment: dict[str, str]
) -> dict:
    """Capture one run, with the committed log stripped of host-bound noise.

    Verus prints absolute source paths in its diagnostics, and the shared
    helper prints an install line whenever it has just built its environment.
    Committing either would bind the record to one worktree and one cache
    state, so both are removed from the copy that is written. The execution is
    unaffected: only the copy that is read back and committed is rewritten.

    Raises
    ------
    OSError
        When the log cannot be written after capture.
    """
    result = run_captured(
        _without_inherited_variables(argv), cwd=cwd, env=environment
    )
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(portable_log(result.output), encoding="utf-8")
    print(f"{output.name}: exit {result.exit_code}", flush=True)
    # The digest must bind the committed bytes, not the pre-sanitisation ones,
    # or a reader checking the record against the file would see a mismatch.
    return {
        "command": [portable_argument(argument) for argument in argv],
        "cwd": str(_portable_path(cwd)),
        "exit_code": result.exit_code,
        "log": str(_portable_path(output)),
        "sha256": exact_digest(output),
    }


def _positive(entry: KernelProof, context: _Context) -> dict:
    """Run the positive root and qualify its exact verified count."""
    log = context.output / "positive.log"
    record = _capture(
        context.invocation.command(entry.positive_root), ROOT, log, context.environment
    )
    record["candidate"] = "positive"
    record["verdict"] = _qualify_positive(
        log.read_text(), record["exit_code"], entry.positive_verified
    )
    return record


def _mutant(
    entry: KernelProof, context: _Context, name: str, clauses: tuple[str, ...]
) -> dict:
    """Run one seeded mutant and qualify its rejection."""
    argv = context.invocation.command(
        entry.mutant_root,
        "--extra-arg=--verify-root",
        f"--extra-arg=--verify-function={name}",
        *entry.mutant_arguments,
    )
    log = context.output / f"{name}.log"
    record = _capture(argv, ROOT, log, context.environment)
    record["candidate"] = name
    request = MutantRequest(
        name, list(clauses), entry.mutant_root, entry.clause_pattern
    )
    record["verdict"] = _qualify_mutant(log.read_text(), record["exit_code"], request)
    return record


def wrap_body(entry: KernelProof) -> Path:
    """Return the scratch copy of ``entry``'s body the wrap root compiles.

    Raises
    ------
    RuntimeError
        When the kernel states no body-tier mutation.
    """
    if entry.body_mutation is None:
        raise RuntimeError(f"{entry.name} states no body-tier mutation")
    mutation = MUTATIONS[entry.body_mutation]
    return ROOT / mutation.scratch / mutation.source_name


def _body_mutant(entry: KernelProof, context: _Context) -> dict | None:
    """Verify a wrapping copy of the shipped body and require a body failure.

    The copy lives under ``target/`` so it is never built by an ordinary Cargo
    invocation, and it is recreated on every run. A kernel that has no body
    yet returns ``None``: its mutant tier is not evidence about a body.
    """
    if entry.body_mutation is None:
        return None
    mutation = MUTATIONS[entry.body_mutation]
    scratch = ROOT / mutation.scratch
    shutil.rmtree(scratch, ignore_errors=True)
    scratch.mkdir(parents=True)
    shipped = entry.production.read_text(encoding="utf-8")
    mutated = mutation.mutate(shipped)
    wrap_body_path = wrap_body(entry)
    wrap_body_path.write_text(mutated, encoding="utf-8")
    contract = scratch / "contract.rs"
    contract.write_text(entry.contract.read_text(encoding="utf-8"), encoding="utf-8")
    root = scratch / mutation.root_name
    root.write_text(mutation.root, encoding="utf-8")
    log = context.output / f"{mutation.candidate}.log"
    record = _capture(
        context.invocation.command(root), ROOT, log, context.environment
    )
    record["candidate"] = mutation.candidate
    record["verdict"] = _qualify_body(
        log.read_text(), record["exit_code"], wrap_body_path
    )
    return record


def _report(entry: KernelProof, observations: list[dict]) -> None:
    """Print one acceptance line per observation.

    A kernel other than the add kernel prefixes its lines with its name, so a
    reader can tell which proof a verdict belongs to. The add kernel keeps its
    established lines unchanged.

    Raises
    ------
    RuntimeError
        When any observation lacks a verdict; a run that produced a log but no
        verdict is not evidence of anything.
    """
    prefix = "" if entry.name == ADD else f"{entry.name} "
    for record in observations:
        verdict = record.get("verdict")
        if verdict is None:
            raise RuntimeError(f"{record['candidate']}: no verdict was reached")
        if verdict["kind"] == "positive":
            print(
                f"{prefix}positive: verification results:: "
                f"{verdict['verified']} verified, 0 errors"
            )
        elif verdict["kind"] == "mutant":
            lines = ", ".join(
                f"{clause} ({entry.mutant_root.name}:{line})"
                for line, clause in sorted(verdict["lines"].items())
            )
            print(f"{prefix}mutant {record['candidate']}: rejected at {lines}")
        else:
            print(f"{prefix}body mutant {record['candidate']}: rejected at loop invariant")


if __name__ == "__main__":
    app()