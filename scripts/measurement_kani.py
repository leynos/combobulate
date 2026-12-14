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
    job = _job_workload(metadata)
    if not harnesses:
        return _record(
            RecordContext(
                identifier=f"ac-02-kani-{recorded_on}",
                control="AC-02",
                recorded_on=recorded_on,
                metadata=metadata,
            ),
            "missing",
            [job],
            "No harness record was produced.",
        )
    observed = {path.stem.removeprefix("ac02-") for path in harnesses}
    required = _inventory(metadata)
    if expected_harnesses is not None and set(expected_harnesses) != set(required):
        raise MeasurementInputError("AC-02 inventory disagrees with the manifest")
    missing = sorted(set(required) - observed)
    samples = []
    failures = []
    # Verdict failures carry a parser's text, so they are never scanned for a
    # budget verb; they force a plain `fail`. Launch failures are separate for
    # the same reason: an arbitrary error message must not decide an outcome.
    verdict_failures = []
    launch_failures = []
    for path in harnesses:
        wrapper = json.loads(path.read_text(encoding="utf-8"))
        name = path.stem.removeprefix("ac02-")
        if name not in required:
            # A stray record whose name the manifest does not list cannot be
            # transcribed: `_expected_covers` would raise `KeyError`, aborting
            # the always-running step. It is also not one of the harnesses the
            # control counts, so it is recorded as an unexplained extra rather
            # than silently ignored.
            failures.append(f"{name} is not a harness the manifest requires")
            continue
        if "error" in wrapper:
            # A wrapper that could not start its timing tool made no
            # observation; publishing its zero wall time as a harness-time
            # sample would invent a measurement. Record the launch failure
            # instead and fail the harness.
            samples.extend(_startup_workloads(name, wrapper))
            launch_failures.append(f"{name} could not start: {wrapper['error']}")
            continue
        log_path = raw / f"{path.stem}.log"
        if not log_path.is_file():
            # A wrapper record with no launch error but no log either made no
            # observation the transcriber can trust. The always-running step
            # must not crash on it: record the absence and fail the harness.
            samples.extend(
                _unobserved_workloads(name, wrapper, "its log was not written")
            )
            launch_failures.append(f"{name} has no log record")
            continue
        seconds = _kani_seconds(_log(log_path), wrapper)
        samples.extend(_harness_workloads(name, wrapper, seconds))
        # Budget failures are our own fixed strings, so scanning them for a
        # verb is sound. Verdict failures include a parse error's text, which
        # is the log parser's, so they are kept apart and force a plain `fail`
        # rather than being read for "exceeded" or "timed out".
        failures.extend(_harness_budget_failures(name, wrapper, seconds))
        verdict_failures.extend(
            _harness_verdict_failures(
                name,
                raw / f"{path.stem}.log",
                _expected_covers(metadata, name),
                require_unwinding=True,
            )
        )
    outcome = _ac02_outcome(metadata, failures, verdict_failures, launch_failures)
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
        [*samples, job],
        conditions=(
            "GitHub-hosted runner; each harness run alone with unwinding "
            "assertions on; every named cover must be satisfied."
        ),
    )



def _job_workload(metadata: dict) -> dict:
    """Render the whole-job wall time, or the record of an unobserved one.

    An interrupted job has no measured time. That is not a pass and not a
    silent zero: the workload says the observation is absent, and the outcome
    is decided by :func:`_ac02_outcome` from that same absence.
    """
    seconds = _job_seconds(metadata)
    if seconds is None:
        return Workload(
            "kani-job",
            "Whole cargo kani invocation: no job time was recorded",
            "cargo-kani kani (per-harness)",
            "wall time", "s", ["not-recorded"],
        ).record()
    return Workload(
        "kani-job",
        "Whole cargo kani invocation over every kernel harness",
        "cargo-kani kani (per-harness)",
        "wall time", "s", [seconds],
    ).record()


def _ac02_outcome(
    metadata: dict,
    failures: list[str],
    verdict_failures: list[str] | None = None,
    launch_failures: list[str] | None = None,
) -> str:
    """Decide AC-02's outcome from the per-harness failures and job time.

    A budget overrun and a wrong verdict are different findings: the first is
    the owner's scope decision (OD-4), the second is a defect. The outcome keeps
    them apart so a record never turns one into the other. An unobserved job
    time fails the record: the per-job budget cannot pass without a
    measurement.

    Only ``failures`` (our own fixed budget strings) is scanned for a verb.
    ``verdict_failures`` carries a log parser's message and ``launch_failures``
    a tool's, so either could contain "timed out" or "exceeded" by accident;
    both force a plain ``fail`` instead.
    """
    if any("process group running" in failure for failure in failures):
        return "resource-exhausted"
    if any("timed out" in failure for failure in failures):
        return "resource-exhausted"
    if any("exceeded" in failure for failure in failures):
        return "budget-exceeded"
    if failures or verdict_failures or launch_failures:
        return "fail"
    seconds = _job_seconds(metadata)
    if seconds is None:
        return "missing"
    if seconds > AC02["job_seconds"]:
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
    if wrapper.get("cleanup_confirmed") is False:
        # A verifier that outlived its timeout may still have been writing
        # while this harness was measured, so no observation here is sound.
        failures.append(f"{name} left its measured process group running")
    if wrapper.get("timed_out"):
        failures.append(f"{name} timed out")
    elif wrapper.get("exit_code") != 0:
        failures.append(f"{name} exited with status {wrapper.get('exit_code')}")
    if seconds > AC02["harness_seconds"]:
        failures.append(f"{name} exceeded {AC02['harness_seconds']} s")
    if wrapper.get("peak_rss_bytes") is None:
        failures.append(f"{name} has no peak memory record")
    elif _mib(wrapper.get("peak_rss_bytes")) > AC02["memory_mib"]:
        # OD-9: the registered threshold is measured against the GNU time
        # maximum RSS estimator the owner accepted, not an aggregate cgroup
        # peak. ADR-0008's 2026-12-12 amendment records the substitution and
        # the record's own workload names this estimator.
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


def _startup_workloads(name: str, wrapper: dict) -> list[dict]:
    """Render a harness whose timing tool never started as an absent sample.

    No time was observed, so the workload carries the launch error rather than
    a zero. The record then says why the harness is unmeasured instead of
    publishing an invented zero-second sample.
    """
    error = str(wrapper.get("error", "unknown error"))
    return [
        Workload(
            f"kani-{name}",
            f"CBMC verification time of harness {name}: launch failed: {error}",
            " ".join(wrapper.get("command", [])),
            "harness time",
            "s",
            ["not-recorded"],
        ).record()
    ]


def _unobserved_workloads(name: str, wrapper: dict, reason: str) -> list[dict]:
    """Render a harness with no sound observation as an absent sample.

    The wrapper record exists but its log does not, so no time was observed.
    The workload names the reason rather than publishing a zero-second sample.
    """
    return [
        Workload(
            f"kani-{name}",
            f"CBMC verification time of harness {name}: {reason}",
            " ".join(wrapper.get("command", [])),
            "harness time",
            "s",
            ["not-recorded"],
        ).record()
    ]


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
