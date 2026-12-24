#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14"
# dependencies = ["cyclopts==5.2.0", "cuprum==0.1.0"]
# ///
"""Run the identity proof subject's Kani harnesses and decide each one from its log.

The subject ``tools/verifier-fixtures/kani-identity`` mixes three claim
harnesses with one control harness that fails on purpose, so a green exit
status says nothing here. Each harness is run on its own and decided with the
same Kani log parser the evidence gate uses, against the committed harness
manifest in that directory: a claim must verify with every declared cover
satisfied, and the control must fail exactly the assertion it seeds.

A run that fails for an unrelated reason — a missing import, an unsupported
operation, a failed unwinding check, a solver timeout — is reported as itself
rather than counted as the control's intended rejection. Exit status is checked
too, because a claim that exits non-zero has not verified.

Each harness's raw log and status JSON are retained in the output directory
(``target/kani-identity-logs`` by default) so a reviewer can inspect the exact
hosted or local diagnostics, not only the printed decision summary.

Run it from the repository root with the pinned Kani installed: ``make
kani-identity`` does.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path
from typing import Annotated, NamedTuple

import cyclopts
from cyclopts import App, Parameter

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import run_captured
from docs_validation.kani_log import (
    BOUNDS,
    FOCUSED,
    TOOL_ERROR,
    KaniLogError,
    REJECTED_AS_INTENDED,
    SATISFIED,
    VERIFIED,
    Decision,
    decide,
    from_error,
    manifest_from_document,
    parse,
)

ROOT = Path(__file__).resolve().parents[1]
SUBJECT = ROOT / "tools/verifier-fixtures/kani-identity"
MANIFEST = SUBJECT / "harness-manifest.json"
HARNESS_FLAG = "--harness"
DEFAULT_LOG_DIR = ROOT / "target/kani-identity-logs"

def decide_log(text: str, requested: str) -> object:
    """Decide one harness log against the subject's own manifest.

    The manifest is narrowed to the harness *this script asked* Kani to run, not
    the one the log happens to report: a log that reports a different harness —
    a stale build, a selection that did not take — must not be judged against
    another harness's covers and role. Selecting by the requested name turns
    that mismatch into the structural error ``select`` raises, rather than a
    silent pass against the wrong entry.
    """
    document = json.loads(MANIFEST.read_text(encoding="utf-8"))
    manifest = manifest_from_document(document)
    try:
        log = parse(text)
    except KaniLogError as error:
        return from_error(error)
    return decide(log, manifest.select((requested,)))


def kani_executable() -> str:
    """Return the configured Kani front-end used for the runs."""
    return os.environ.get("KANI", "cargo-kani")


def run_harness(name: str) -> tuple[int, str]:
    """Run one harness in the subject crate and return its status and output."""
    result = run_captured(
        [
            kani_executable(),
            "kani",
            HARNESS_FLAG,
            name,
            "--exact",
        ],
        cwd=SUBJECT,
    )
    return result.exit_code, result.output


def describe_decision(decision: object) -> str:
    """Render a decision's outcome and its negative controls compactly."""
    outcome = getattr(decision, "outcome", "tool-error")
    controls = getattr(decision, "negative_controls", ())
    rendered = ", ".join(f"{'ok' if passed else 'failed'}:{state}" for passed, state in controls)
    return outcome if not rendered else f"{outcome} [{rendered}]"


def _claim_problems(status: int, decision: object, entry: dict) -> list[str]:
    """Return the ways a claim harness failed to verify cleanly.

    A claim passes only when Kani exits zero, the decision is ``verified``, and
    every cover the manifest declares for it is ``satisfied``. An unsatisfied
    cover means a case the claim exists to reach was never reached, so a
    ``verified`` outcome alone does not clear the claim.
    """
    outcome = getattr(decision, "outcome", "tool-error")
    problems = []
    if status != 0:
        problems.append(f"exit status {status}, expected 0 for a claim")
    if outcome != VERIFIED:
        problems.append(f"decided {describe_decision(decision)}, expected verified")
    # ``witness_statuses`` holds one state per cover the manifest declared for
    # this claim. Every one must be ``satisfied``: a cover left unsatisfied is a
    # case the claim exists to reach that the run never exercised.
    covers = tuple(entry.get("covers", ()))
    statuses = tuple(getattr(decision, "witness_statuses", ()))
    if statuses != (SATISFIED,) * len(covers):
        problems.append(
            f"covers {covers} were not all satisfied: reported {statuses}"
        )
    return problems


def _control_problems(status: int, decision: object) -> list[str]:
    """Return the ways a control harness failed to fail for its seeded check.

    A control passes only when Kani exits non-zero and the decision reports its
    seeded check as rejected-as-intended. ``outcome`` ranks the *claims*, so it
    stays ``verified`` here: the control failed as it was meant to, and nothing
    a claim rests on went wrong. Requiring ``outcome == counterexample`` would
    reject the one combination that is the control's success, but a zero exit
    is always a failure of the control.
    """
    problems = []
    if status == 0:
        problems.append("exit status 0: the control harness passed, so it is no control")
    controls = getattr(decision, "negative_controls", ())
    if len(controls) != 1 or controls[0] != (True, REJECTED_AS_INTENDED):
        problems.append(
            f"decided {describe_decision(decision)}, "
            "expected the seeded assertion to be the sole failure rejected as intended"
        )
    return problems


def _status_record(
    entry: dict,
    status: int,
    decision: object,
    problems: list[str],
) -> dict[str, object]:
    """Return the retained structured status for one decided harness."""
    controls = [
        {"ok": bool(ok), "disposition": state}
        for ok, state in getattr(decision, "negative_controls", ())
    ]
    return {
        "harness": entry["name"],
        "role": entry["role"],
        "exit_code": status,
        "outcome": getattr(decision, "outcome", "tool-error"),
        "witness_statuses": list(getattr(decision, "witness_statuses", ())),
        "negative_controls": controls,
        "problems": list(problems),
    }


class _Retained(NamedTuple):
    """One decided harness's exit status, log, decision and found problems."""

    status: int
    text: str
    decision: object
    problems: list[str]


def _retain(log_dir: Path, entry: dict, retained: _Retained) -> None:
    """Write one harness's raw log and decided status under ``log_dir``."""
    log_dir.mkdir(parents=True, exist_ok=True)
    short = entry["name"].split("::")[-1]
    (log_dir / f"{short}.log").write_text(retained.text, encoding="utf-8")
    record = _status_record(entry, retained.status, retained.decision, retained.problems)
    (log_dir / f"{short}.status.json").write_text(
        json.dumps(record, indent=2) + "\n", encoding="utf-8"
    )


def _clear_previous(log_dir: Path, harnesses: list[dict]) -> None:
    """Remove earlier retained files for the current harnesses only."""
    for entry in harnesses:
        short = entry["name"].split("::")[-1]
        for suffix in ("log", "status.json"):
            (log_dir / f"{short}.{suffix}").unlink(missing_ok=True)


def _startup_failure(
    entry: dict, log_dir: Path, executable: str, error: OSError
) -> list[str]:
    """Retain a tool-error status when the configured Kani cannot start."""
    reason = (
        f"configured Kani executable {executable!r} could not be started: {error}; "
        "install the pinned release with `make install-kani` or set KANI to its path"
    )
    decision = Decision(TOOL_ERROR, BOUNDS, (), (), FOCUSED, reason=reason)
    _retain(log_dir, entry, _Retained(127, reason + "\n", decision, [reason]))
    return [reason]


def check(entry: dict, log_dir: Path) -> list[str]:
    """Run one manifest entry, retain its evidence and return its failures."""
    try:
        status, text = run_harness(entry["name"])
    except OSError as error:
        return _startup_failure(entry, log_dir, kani_executable(), error)
    decision = decide_log(text, entry["name"])
    if entry["role"] == "claim":
        problems = _claim_problems(status, decision, entry)
    else:
        problems = _control_problems(status, decision)
    _retain(log_dir, entry, _Retained(status, text, decision, problems))
    return problems


app = App(
    help=__doc__.splitlines()[0],
    config=cyclopts.config.Env("INPUT_", command=False),
)


@app.default
def main(
    *,
    output: Annotated[
        Path,
        Parameter(
            help="directory that receives each harness's raw log and status",
        ),
    ] = DEFAULT_LOG_DIR,
) -> int:
    """Check every harness, retain each log and report each one."""
    document = json.loads(MANIFEST.read_text(encoding="utf-8"))
    harnesses = document["harnesses"]
    _clear_previous(output, harnesses)
    failures = 0
    for entry in harnesses:
        problems = check(entry, output)
        short = entry["name"].split("::")[-1]
        print(f"{short}: {'ok' if not problems else 'FAILED'}", flush=True)
        for problem in problems:
            print(f"  {problem}", flush=True)
        failures += bool(problems)
    total = len(harnesses)
    print(f"{total - failures} harnesses matched, {failures} did not", flush=True)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(app())
