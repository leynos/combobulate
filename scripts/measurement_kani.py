"""Transcribe AC-02 raw Kani runs into an acceptance record.

Each harness record is checked against the authoritative manifest before the
outcome is decided: the inventory, the declared covers, unwinding evidence, the
process exit and the job time all have to be present and agreeing.
"""

from __future__ import annotations

import json
from pathlib import Path

from docs_validation.kani_log import parse as parse_kani
from docs_validation.kani_log.extract import unwinding_checks_enabled

from measurement_model import (
    AC02,
    KANI_TIME,
    MeasurementInputError,
    RecordContext,
    Workload,
    _expected_covers,
    _inventory,
    _job_seconds,
    _log,
    _mib,
    _record,
)

def ac02_record(
    raw: Path,
    metadata: dict,
    recorded_on: str,
    expected_harnesses: list[str] | None = None,
) -> dict:
    """Build the AC-02 record from one raw run directory.

    ``expected_harnesses`` is the subject's required inventory. A raw
    directory that omits any named harness produces a ``missing`` record, not
    a pass over the subset it happens to hold.
    """
    harnesses = sorted(raw.glob("ac02-*.json"))
    if not harnesses:
        return _record(
            RecordContext(
                identifier=f"ac-02-kani-{recorded_on}",
                control="AC-02",
                recorded_on=recorded_on,
                metadata=metadata,
            ),
            "missing",
            [
                Workload(
                    "kani-job",
                    "Whole cargo kani invocation",
                    "cargo-kani kani",
                    "wall time", "s", [_job_seconds(metadata)],
                ).record()
            ],
            "No harness record was produced.",
        )
    observed = {path.stem.removeprefix("ac02-") for path in harnesses}
    required = _inventory(metadata)
    if expected_harnesses is not None and set(expected_harnesses) != set(required):
        raise MeasurementInputError("AC-02 inventory disagrees with the manifest")
    missing = sorted(set(required) - observed)
    samples = []
    failures = []
    for path in harnesses:
        wrapper = json.loads(path.read_text(encoding="utf-8"))
        name = path.stem.removeprefix("ac02-")
        seconds = _kani_seconds(_log(raw / f"{path.stem}.log"), wrapper)
        samples.extend(_harness_workloads(name, wrapper, seconds))
        failures.extend(
            _harness_failures(
                name,
                raw / f"{path.stem}.log",
                wrapper,
                seconds,
                expected_covers=_expected_covers(metadata, name),
                require_unwinding=True,
            )
        )
    outcome = _ac02_outcome(metadata, failures)
    if missing:
        # A missing harness does not erase what the others measured: a timeout
        # or budget overrun among the records that do exist is the more
        # specific finding, and the record must retain it.
        samples.append(
            Workload(
                "kani-missing",
                "Required harnesses with no raw record",
                "cargo-kani kani (per-harness)",
                "harness count", "count", [float(len(missing))],
            ).record()
        )
        if outcome == "pass":
            outcome = "missing"
    return _record(
        RecordContext(
            identifier=f"ac-02-kani-{recorded_on}",
            control="AC-02",
            recorded_on=recorded_on,
            metadata=metadata,
        ),
        outcome,
        [
            *samples,
            Workload(
                "kani-job",
                "Whole cargo kani invocation over every kernel harness",
                "cargo-kani kani (per-harness)",
                "wall time", "s", [_job_seconds(metadata)],
            ).record(),
        ],
        conditions=(
            "GitHub-hosted runner; each harness run alone with unwinding "
            "assertions on; every named cover must be satisfied."
        ),
    )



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
    if _job_seconds(metadata) > AC02["job_seconds"]:
        return "budget-exceeded"
    return "pass"


def _harness_failures(
    name: str,
    log_path: Path,
    wrapper: dict,
    seconds: float,
    expected_covers: list[str] | None = None,
    require_unwinding: bool = False,
) -> list[str]:
    """Return the reasons one harness record does not pass AC-02."""
    failures = _harness_budget_failures(name, wrapper, seconds)
    return failures + _harness_verdict_failures(
        name, log_path, expected_covers, require_unwinding
    )


def _harness_budget_failures(name: str, wrapper: dict, seconds: float) -> list[str]:
    """Return the AC-02 budget facts one harness record exceeds."""
    failures = []
    if wrapper.get("timed_out"):
        failures.append(f"{name} timed out")
    elif wrapper.get("exit_code") != 0:
        failures.append(f"{name} exited with status {wrapper.get('exit_code')}")
    if seconds > AC02["harness_seconds"]:
        failures.append(f"{name} exceeded {AC02['harness_seconds']} s")
    if wrapper.get("peak_rss_bytes") is None:
        failures.append(f"{name} has no peak memory record")
    elif _mib(wrapper.get("peak_rss_bytes")) > AC02["memory_mib"]:
        failures.append(f"{name} exceeded {AC02['memory_mib']} MiB")
    return failures


def _harness_verdict_failures(
    name: str,
    log_path: Path,
    expected_covers: list[str] | None,
    require_unwinding: bool,
) -> list[str]:
    """Return the verification failures one harness log reports."""
    try:
        log = parse_kani(_log(log_path))
    except ValueError as error:
        return [f"{name} log could not be parsed: {error}"]
    return _harness_block_failures(
        name, log.blocks, expected_covers, require_unwinding
    )


def _harness_block_failures(
    name: str,
    blocks,
    expected_covers: list[str] | None,
    require_unwinding: bool,
) -> list[str]:
    """Return one failure per unverified block, missing cover or unwind gap."""
    failures = []
    if len(blocks) != 1:
        failures.append(f"{name} log reports {len(blocks)} harness blocks")
    elif not _block_names(blocks[0].name, name):
        failures.append(f"{name} log reports no block for that harness")
    for block in blocks:
        if not block.succeeded:
            failures.append(f"{name} did not verify")
        if require_unwinding and unwinding_checks_enabled(block) is not True:
            failures.append(f"{name} did not enable unwinding assertions")
        if any(cover.status != "SATISFIED" for cover in block.covers):
            failures.append(f"{name} left a cover unsatisfied")
        if expected_covers:
            satisfied = {
                cover.description
                for cover in block.covers
                if cover.status == "SATISFIED"
            }
            missing = sorted(set(expected_covers) - satisfied)
            if missing:
                failures.append(
                    f"{name} did not satisfy the declared cover(s): "
                    + ", ".join(missing)
                )
    return failures


def _block_names(candidate: str, name: str) -> bool:
    """Match a harness name with or without its ``verification::`` qualifier."""
    return candidate == name or candidate.endswith(f"::{name}")


def _harness_workloads(name: str, wrapper: dict, seconds: float) -> list[dict]:
    """Render one harness's measured time and, when observed, peak memory."""
    command = " ".join(wrapper["command"])
    workloads = [
        Workload(
            f"kani-{name}",
            f"CBMC verification time of harness {name}",
            command,
            "harness time", "s", [seconds],
        ).record()
    ]
    if wrapper.get("peak_rss_bytes") is not None:
        workloads.append(
            Workload(
                f"kani-{name}-memory",
                f"Peak resident memory of harness {name}",
                "GNU time -v, Maximum resident set size",
                "peak memory", "MiB", [_mib(wrapper["peak_rss_bytes"])],
            ).record()
        )
    return workloads


def _kani_seconds(text: str, wrapper: dict) -> float:
    """Return Kani's reported verification time, else the wrapper's wall time."""
    match = KANI_TIME.search(text)
    return float(match["seconds"]) if match else float(wrapper.get("wall_seconds", 0.0))

