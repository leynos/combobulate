"""Transcribe an AC-08 raw Verus run into an acceptance record.

The wrapper's facts and the verifier's log are read together: a killed run still
has wall and memory observations, while a completed run must report the
per-function rlimits the budget is about.
"""

from __future__ import annotations

import json
from pathlib import Path

from docs_validation.verus_log import VerusLog, parse as parse_verus

from measurement_model import (
    AC08,
    RecordContext,
    Workload,
    _log,
    _mib,
    _record,
)

def ac08_record(raw: Path, metadata: dict, recorded_on: str) -> dict:
    """Build the AC-08 record and outcome from one raw run directory.

    A hard timeout leaves an empty or truncated log. That run is still a
    measured outcome, ``resource-exhausted``, so its wrapper facts are recorded
    without requiring the verifier to have printed a summary. A run that
    completed must report per-function rlimits; without them the rlimit claim
    has no measurement and the run is a failure rather than a zero. A wrapper
    that never started (its record carries ``error``) wrote no log and observed
    no wall time, so the launch failure is recorded as an absent sample and the
    outcome is a failure.
    """
    wrapper = json.loads((raw / "ac08.json").read_text(encoding="utf-8"))
    context = RecordContext(
        identifier=f"ac-08-verus-{recorded_on}",
        control="AC-08",
        recorded_on=recorded_on,
        metadata=metadata,
    )
    if "error" in wrapper:
        # The timing tool never started, so no wall time was observed and the
        # wrapper wrote no log. Recording its zero would invent a measurement;
        # the launch failure is carried in its place instead.
        return _record(
            context,
            "fail",
            _ac08_startup_workloads(wrapper),
            conditions=_ac08_conditions(),
        )
    parsed = _ac08_log(raw / "ac08.log")
    return _record(
        context,
        _ac08_outcome(wrapper, parsed, metadata),
        _ac08_workloads(wrapper, parsed),
        conditions=_ac08_conditions(),
    )


def _ac08_conditions() -> str:
    """The fixed conditions every AC-08 record repeats."""
    return (
        "GitHub-hosted runner; one run per candidate; the timed region is "
        "the whole Verus invocation; no verification cache."
    )


def _ac08_startup_workloads(wrapper: dict) -> list[dict]:
    """Render an AC-08 run whose verifier never started as an absent sample.

    The wrapper's launch failure means no wall time was observed. The record
    names the failure instead of publishing an invented zero-second run.
    """
    error = str(wrapper.get("error", "unknown error"))
    return [
        Workload(
            "verus-wall",
            f"Wall time of the whole pinned Verus invocation: launch failed: {error}",
            " ".join(wrapper.get("command", [])),
            "wall time",
            "s",
            ["not-recorded"],
        ).record()
    ]


def _ac08_workloads(wrapper: dict, parsed: VerusLog) -> list[dict]:
    """Render the wall, rlimit and memory observations one run produced.

    An observation that was not made is omitted rather than recorded as zero:
    a killed run reports no per-function rlimits, and no peak memory is
    indistinguishable from a measured zero once written into a sample.
    """
    workloads = [
        Workload(
            "verus-wall",
            "Wall time of the whole pinned Verus invocation on the cardinality root",
            " ".join(wrapper["command"]), "wall time", "s",
            [float(wrapper["wall_seconds"])],
        ).record()
    ]
    if parsed.functions:
        rlimits = [result.rlimit for result in parsed.functions]
        workloads.append(
            Workload(
                "verus-rlimit-max-function",
                "Largest per-function SMT rlimit reported by Verus",
                "verus --output-json --time-expanded, function-breakdown",
                "rlimit", "rlimit units", [float(max(rlimits))],
            ).record()
        )
        workloads.append(
            Workload(
                "verus-rlimit-total",
                "Total SMT rlimit reported by Verus",
                "verus --output-json --time-expanded, smt.rlimit-run",
                "rlimit", "rlimit units", [float(sum(rlimits))],
            ).record()
        )
    if wrapper.get("peak_rss_bytes") is not None:
        workloads.append(
            Workload(
                "verus-memory-peak",
                "Peak resident memory of the Verus process tree",
                "GNU time -v, Maximum resident set size",
                "peak memory", "MiB", [_mib(wrapper["peak_rss_bytes"])],
            ).record()
        )
    return workloads


def _ac08_log(path: Path) -> VerusLog:
    """Parse AC-08's log, keeping a record even when it cannot be parsed.

    A kill can leave no Verus output at all. Raising here would lose the
    wrapper's wall, memory and exit facts, so an unparsable or absent log
    becomes an empty result and the outcome logic records the failure.
    """
    try:
        return parse_verus(_log(path))
    except (OSError, ValueError):
        return VerusLog(None, (), (), None, None, False)



def _ac08_outcome(wrapper: dict, log: VerusLog, metadata: dict) -> str:
    """Decide AC-08's outcome; a budget overrun is not a pass."""
    if _ac08_resource_exhausted(wrapper):
        return "resource-exhausted"
    if wrapper.get("exit_code") != 0:
        return "fail"
    if wrapper.get("peak_rss_bytes") is None:
        return "fail"
    expected = int(metadata.get("expected_verified", 0))
    if _ac08_summary_failed(log, expected):
        return "fail"
    if not log.functions:
        return "fail"
    if _ac08_over_budget(wrapper, log):
        return "budget-exceeded"
    return "pass"


def _ac08_resource_exhausted(wrapper: dict) -> bool:
    """Return whether the wrapper reports a kill, not a launch failure.

    ``/usr/bin/time`` exits 125 to 127 for its own failures (127 when the
    measured command cannot start, 126 when it is not executable, 125 when
    ``time`` itself fails), so those are launch failures, not a budget hit.
    A signal death (negative status) or any other non-zero status is a kill.
    """
    if wrapper.get("timed_out"):
        return True
    code = wrapper.get("exit_code", 0)
    if isinstance(code, int) and 125 <= code <= 127:
        return False
    return code not in (0, 1)


def _ac08_summary_failed(log: VerusLog, expected: int) -> bool:
    """Return whether the summary is missing, failed, partial or short."""
    summary = log.summary
    if summary is None:
        return True
    if summary.errors:
        return True
    if summary.partial:
        return True
    if expected and summary.verified != expected:
        return True
    return False


def _ac08_over_budget(wrapper: dict, log: VerusLog) -> bool:
    """Return whether any measured budget exceeds its AC-08 threshold."""
    if float(wrapper["wall_seconds"]) > AC08["wall_seconds"]:
        return True
    rlimits = [result.rlimit for result in log.functions]
    if rlimits and max(rlimits) > AC08["rlimit_per_function"]:
        return True
    return _mib(wrapper.get("peak_rss_bytes")) > AC08["memory_mib"]
