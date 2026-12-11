#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = [
#     "cyclopts==5.2.0",
#     "jsonschema>=4,<5",
# ]
# ///
"""Transcribe hosted formal-verification measurements into acceptance records.

AC-01 and AC-02 are measured on the GitHub-hosted runner named in the controls,
never on the shared development host (decision D11). The measurement jobs write
raw wrapper records and verifier logs; this script turns them into a
``spec/measurement-record.schema.json`` record and decides the outcome against
the frozen thresholds.

A run that exceeded a budget keeps its record: the outcome says
``budget-exceeded`` or ``resource-exhausted``, never ``missing``. A missing
record is reserved for a harness the job never ran.

The per-function rlimit and timing facts come from the Verus JSON, and the Kani
covers from the Kani log parser, so the transcription reuses the same readers
the evidence tooling uses rather than regexing a second time.

For example, the hosted job runs::

    uv run --script scripts/formal_measurement.py \\
        --raw formal-raw --date 2026-12-11 --write
"""

from __future__ import annotations

import json
import re
import statistics
import sys
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter
from jsonschema import validate

sys.path.insert(0, str(Path(__file__).resolve().parent))

from docs_validation.kani_log import parse as parse_kani
from docs_validation.verus_log import parse as parse_verus

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = ROOT / "spec/measurement-record.schema.json"
MEASUREMENTS = ROOT / "spec/measurements"

# The frozen thresholds of AC-01 and AC-02 (acceptance-controls revision 0.2).
AC01 = {
    "rlimit_per_function": 300_000,
    "wall_seconds": 10,
    "memory_mib": 320,
    "hard_timeout_seconds": 30,
}
AC02 = {"harness_seconds": 10, "job_seconds": 100, "memory_mib": 128}

# Kani prints its verification time on its own line; the parser records that it
# saw one but not the value, so it is read here.
KANI_TIME = re.compile(r"(?m)^Verification Time: (?P<seconds>\d+(?:\.\d+)?)s$")
MIB = 1024 * 1024

app = App(help="Transcribe AC-01 and AC-02 raw measurements into records.")


def ac01_record(raw: Path, metadata: dict, recorded_on: str) -> dict:
    """Build the AC-01 record and outcome from one raw run directory."""
    wrapper = json.loads((raw / "ac01.json").read_text(encoding="utf-8"))
    text = _log(raw / "ac01.log")
    parsed = parse_verus(text)
    functions = parsed.functions
    rlimits = [result.rlimit for result in functions] or [0]
    peak = _mib(wrapper.get("peak_rss_bytes"))
    wall = float(wrapper["wall_seconds"])
    outcome = _ac01_outcome(wrapper, parsed, wall, max(rlimits), peak, metadata)
    return _record(
        identifier=f"ac-01-verus-{recorded_on}",
        control="AC-01",
        recorded_on=recorded_on,
        metadata=metadata,
        outcome=outcome,
        workloads=[
            _workload(
                "verus-wall",
                "Wall time of the whole pinned Verus invocation on the cardinality root",
                " ".join(wrapper["command"]),
                "wall time",
                "s",
                [wall],
            ),
            _workload(
                "verus-rlimit-max-function",
                "Largest per-function SMT rlimit reported by Verus",
                "verus --output-json --time-expanded, function-breakdown",
                "rlimit",
                "rlimit units",
                [float(max(rlimits))],
            ),
            _workload(
                "verus-rlimit-total",
                "Total SMT rlimit reported by Verus",
                "verus --output-json --time-expanded, smt.rlimit-run",
                "rlimit",
                "rlimit units",
                [float(sum(rlimits))],
            ),
            _workload(
                "verus-memory-peak",
                "Peak resident memory of the Verus process tree",
                "GNU time -v, Maximum resident set size",
                "peak memory",
                "MiB",
                [peak],
            ),
        ],
        conditions=(
            "GitHub-hosted runner; one run per candidate; the timed region is "
            "the whole Verus invocation; no verification cache."
        ),
    )


def ac02_record(raw: Path, metadata: dict, recorded_on: str) -> dict:
    """Build the AC-02 record from one raw run directory."""
    harnesses = sorted(raw.glob("ac02-*.json"))
    if not harnesses:
        return _record(
            identifier=f"ac-02-kani-{recorded_on}",
            control="AC-02",
            recorded_on=recorded_on,
            metadata=metadata,
            outcome="missing",
            workloads=[
                _workload(
                    "kani-job",
                    "Whole cargo kani invocation",
                    "cargo-kani kani",
                    "wall time",
                    "s",
                    [float(metadata.get("job_seconds", 0))],
                )
            ],
            conditions="No harness record was produced.",
        )
    samples = []
    failures = []
    for path in harnesses:
        wrapper = json.loads(path.read_text(encoding="utf-8"))
        name = path.stem.removeprefix("ac02-")
        seconds = _kani_seconds(_log(raw / f"{path.stem}.log"), wrapper)
        samples.append(_harness_workload(name, wrapper, seconds))
        failures.extend(_harness_failures(name, raw / f"{path.stem}.log", wrapper, seconds))
    outcome = _ac02_outcome(metadata, failures)
    return _record(
        identifier=f"ac-02-kani-{recorded_on}",
        control="AC-02",
        recorded_on=recorded_on,
        metadata=metadata,
        outcome=outcome,
        workloads=[
            *samples,
            _workload(
                "kani-job",
                "Whole cargo kani invocation over every kernel harness",
                "cargo-kani kani (per-harness)",
                "wall time",
                "s",
                [float(metadata.get("job_seconds", 0))],
            ),
        ],
        conditions=(
            "GitHub-hosted runner; each harness run alone with unwinding "
            "assertions on; every named cover must be satisfied."
        ),
    )


def _ac01_outcome(
    wrapper: dict, parsed, wall: float, rlimit: int, peak: float, metadata: dict
) -> str:
    """Decide AC-01's outcome; a budget overrun is not a pass."""
    if wrapper.get("timed_out") or wrapper.get("exit_code", 0) not in (0, 1):
        return "resource-exhausted"
    expected = int(metadata.get("expected_verified", 0))
    summary = parsed.summary
    if summary is None or summary.errors or summary.partial:
        return "fail"
    if expected and summary.verified != expected:
        return "fail"
    if (
        wall > AC01["wall_seconds"]
        or rlimit > AC01["rlimit_per_function"]
        or peak > AC01["memory_mib"]
    ):
        return "budget-exceeded"
    return "pass"


def _ac02_outcome(metadata: dict, failures: list[str]) -> str:
    """Decide AC-02's outcome from the per-harness failures and job time.

    A budget overrun and a wrong verdict are different findings: the first is
    the owner's scope decision (OD-4), the second is a defect. The outcome keeps
    them apart so a record never turns one into the other.
    """
    if any("timed out" in failure for failure in failures):
        return "resource-exhausted"
    if any("exceeded" in failure for failure in failures):
        return "budget-exceeded"
    if failures:
        return "fail"
    if float(metadata.get("job_seconds", 0)) > AC02["job_seconds"]:
        return "budget-exceeded"
    return "pass"


def _harness_failures(
    name: str, log_path: Path, wrapper: dict, seconds: float
) -> list[str]:
    """Return the reasons one harness record does not pass AC-02."""
    failures = []
    if wrapper.get("timed_out"):
        failures.append(f"{name} timed out")
    if seconds > AC02["harness_seconds"]:
        failures.append(f"{name} exceeded {AC02['harness_seconds']} s")
    if _mib(wrapper.get("peak_rss_bytes")) > AC02["memory_mib"]:
        failures.append(f"{name} exceeded {AC02['memory_mib']} MiB")
    try:
        log = parse_kani(_log(log_path))
    except ValueError as error:
        failures.append(f"{name} log could not be parsed: {error}")
        return failures
    for block in log.blocks:
        if not block.succeeded:
            failures.append(f"{name} did not verify")
        if any(cover.status != "SATISFIED" for cover in block.covers):
            failures.append(f"{name} left a cover unsatisfied")
    return failures


def _harness_workload(name: str, wrapper: dict, seconds: float) -> dict:
    """Render one harness's measured time."""
    return _workload(
        f"kani-{name}",
        f"CBMC verification time of harness {name}",
        " ".join(wrapper["command"]),
        "harness time",
        "s",
        [seconds],
    )


def _kani_seconds(text: str, wrapper: dict) -> float:
    """Return Kani's reported verification time, else the wrapper's wall time."""
    match = KANI_TIME.search(text)
    return float(match["seconds"]) if match else float(wrapper["wall_seconds"])


def _record(
    *,
    identifier: str,
    control: str,
    recorded_on: str,
    metadata: dict,
    outcome: str,
    workloads: list[dict],
    conditions: str,
) -> dict:
    """Render one acceptance record in the schema's shape."""
    return {
        "id": identifier,
        "purpose": "acceptance",
        "control_ids": [control],
        "recorded_on": recorded_on,
        "outcome": outcome,
        "runner_image": "ubuntu-24.04",
        "runner_metadata": {
            "image_os": str(metadata["image_os"]),
            "image_version": str(metadata["image_version"]),
        },
        "hardware": {
            "class": "github-hosted-runner",
            "cpu_model": str(metadata["cpu_model"]),
            "cores": int(metadata["cores"]),
            "threads": 4,
            "vcpus": 4,
            "memory_gib": 16,
            "architecture": "x64",
            "os_family": "Ubuntu 24.04",
            "kernel_major": int(metadata["kernel_major"]),
        },
        "toolchains": metadata["toolchains"],
        "conditions": conditions,
        "workloads": workloads,
    }


def _workload(
    identifier: str,
    description: str,
    command: str,
    metric: str,
    unit: str,
    samples: list[float],
) -> dict:
    """Render one measured workload, with its median."""
    return {
        "id": identifier,
        "description": description,
        "command": command,
        "metric": metric,
        "unit": unit,
        "samples": samples,
        "median": statistics.median(samples),
    }


def _log(path: Path) -> str:
    """Read one captured log as text."""
    return path.read_text(encoding="utf-8", errors="replace")


def _mib(bytes_: int | None) -> float:
    """Convert a byte count to MiB, treating an absent observation as zero."""
    return round((bytes_ or 0) / MIB, 3)


@app.default
def main(
    *,
    raw: Annotated[Path, Parameter(help="Directory holding the raw artefacts")],
    date: Annotated[str, Parameter(help="Acceptance measurement date (YYYY-MM-DD)")],
    output: Annotated[Path, Parameter(help="Directory for the records")] = MEASUREMENTS,
    write: Annotated[bool, Parameter(help="Write the records")] = False,
) -> None:
    """Build and validate both acceptance records.

    Raises
    ------
    jsonschema.ValidationError
        When a record does not satisfy the measurement schema.
    """
    metadata = json.loads((raw / "metadata.json").read_text(encoding="utf-8"))
    records = []
    if (raw / "ac01.json").is_file():
        records.append(ac01_record(raw, metadata, date))
    if list(raw.glob("ac02-*.json")):
        records.append(ac02_record(raw, metadata, date))
    if not records:
        raise SystemExit(f"{raw} holds neither an AC-01 nor an AC-02 measurement")
    schema = json.loads(SCHEMA.read_text(encoding="utf-8"))
    for record in records:
        validate(record, schema)
        if write:
            output.mkdir(parents=True, exist_ok=True)
            (output / f"{record['id']}.json").write_text(
                json.dumps(record, indent=2) + "\n", encoding="utf-8"
            )
        print(json.dumps(record, indent=2))


if __name__ == "__main__":
    app()