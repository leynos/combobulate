"""Hold the acceptance-record value types and shared manifest reads.

The AC-08 and AC-02 transcribers share one record shape, one schema and one
authoritative harness manifest. Keeping those here means neither transcriber
can invent a different record shape or a narrower inventory.
"""

from __future__ import annotations

import json
import re
import statistics
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = ROOT / "spec/measurement-record.schema.json"
MEASUREMENTS = ROOT / "spec/measurements"
# The authoritative harness inventory, required coverage and host job. The
# metadata a run writes must agree with this file rather than narrowing it.
HARNESS_MANIFEST = ROOT / "tools/verifier-fixtures/kani-kernel/harness-manifest.json"

# The frozen thresholds of AC-08 and AC-02 (acceptance-controls revision 0.2).
AC08 = {
    "rlimit_per_function": 300_000,
    "wall_seconds": 27,
    "memory_mib": 896,
    "hard_timeout_seconds": 30,
}
AC02 = {"harness_seconds": 10, "job_seconds": 100, "memory_mib": 128}

# The registered runner class the frozen budgets were calibrated against. The
# workflow records the observed thread count, so a record that claims this
# class while its run observed a different one is refused rather than rendered
# with the class constants. Memory and architecture are fixed by the runner
# image label ("ubuntu-24.04"), which the workflow does not sample.
REGISTERED_THREADS = 4

# Kani prints its verification time on its own line; the parser records that it
# saw one but not the value, so it is read here.
KANI_TIME = re.compile(r"(?m)^Verification Time: (?P<seconds>\d+(?:\.\d+)?)s$")
MIB = 1024 * 1024


class MeasurementInputError(ValueError):
    """A raw measurement or its metadata cannot support the record it claims."""


@dataclass(frozen=True, slots=True)
class RecordContext:
    """The identity and runner metadata every acceptance record repeats."""

    identifier: str
    control: str
    recorded_on: str
    metadata: dict


@dataclass(frozen=True, slots=True)
class Workload:
    """One measured workload and the facts its record carries."""

    identifier: str
    description: str
    command: str
    metric: str
    unit: str
    samples: list[float | str]

    def median(self) -> float | str:
        """Return the sample median, or the one non-numeric observation.

        A record can state that an observation is absent (for example, an
        interrupted job's wall time) rather than inventing a zero. Such a
        sample has no median, so it is carried through unchanged.
        """
        if all(isinstance(sample, (int, float)) for sample in self.samples):
            return statistics.median(self.samples)
        return self.samples[0]

    def record(self) -> dict:
        """Render the workload in the schema's shape, with its median."""
        return {
            "id": self.identifier,
            "description": self.description,
            "command": self.command,
            "metric": self.metric,
            "unit": self.unit,
            "samples": self.samples,
            "median": self.median(),
        }


def _record(context: RecordContext, outcome: str, workloads: list[dict], conditions: str) -> dict:
    """Render one acceptance record in the schema's shape.

    The observed thread count is checked against the registered runner class
    before the class constants are written: a run that observed a different
    machine cannot claim the budgets were calibrated for this one.
    """
    _require_registered_runner(context.metadata)
    return {
        "id": context.identifier,
        "purpose": "acceptance",
        "control_ids": [context.control],
        "recorded_on": context.recorded_on,
        "outcome": outcome,
        "runner_image": "ubuntu-24.04",
        "runner_metadata": {
            "image_os": str(context.metadata["image_os"]),
            "image_version": str(context.metadata["image_version"]),
        },
        "hardware": {
            "class": "github-hosted-runner",
            "cpu_model": str(context.metadata["cpu_model"]),
            "cores": int(context.metadata["cores"]),
            "threads": 4,
            "vcpus": 4,
            "memory_gib": 16,
            "architecture": "x64",
            "os_family": "Ubuntu 24.04",
            "kernel_major": int(context.metadata["kernel_major"]),
        },
        "toolchains": context.metadata["toolchains"],
        "conditions": conditions,
        "workloads": workloads,
    }


def _require_registered_runner(metadata: dict) -> None:
    """Refuse a run whose observed thread count is not the registered class.

    The record renders the class constants, so an unobserved or different
    thread count must fail closed rather than be described as the calibrated
    machine it was not measured on.
    """
    observed = metadata.get("threads")
    if isinstance(observed, bool) or not isinstance(observed, int):
        raise MeasurementInputError("the runner metadata records no observed thread count")
    if observed != REGISTERED_THREADS:
        raise MeasurementInputError(
            f"the run observed {observed} threads, but the accepted runner class "
            f"has {REGISTERED_THREADS}"
        )


def _manifest_harnesses() -> dict[str, list[str]]:
    """Return each required harness and its declared covers from the manifest."""
    manifest = json.loads(HARNESS_MANIFEST.read_text(encoding="utf-8"))
    harnesses = {
        str(harness["name"]).removeprefix("verification::"): [
            str(cover) for cover in harness.get("covers", [])
        ]
        for harness in manifest.get("harnesses", [])
    }
    if not harnesses:
        raise MeasurementInputError("AC-02 has no required harness inventory")
    return harnesses


def _inventory(metadata: dict) -> list[str]:
    """Return the required harness inventory, refusing a narrowed one.

    The manifest is authoritative. A metadata document may repeat the list it
    used, but it may not omit a required harness: a subset would make the
    outcome a pass over fewer records than the control names.
    """
    required = _manifest_harnesses()
    declared = metadata.get("expected_harnesses")
    if declared and set(map(str, declared)) != set(required):
        raise MeasurementInputError("AC-02 metadata does not name the manifest's harnesses")
    return sorted(required)


def _job_seconds(metadata: dict) -> float | None:
    """Return the measured job wall time, or ``None`` when it was not observed.

    A missing job time is not zero: the per-job budget would then pass without
    a measurement, which is the fail-open direction AC-02 exists to prevent.
    The transcriber turns ``None`` into a failed record rather than aborting,
    so an interrupted job still leaves the harness observations beside it.
    """
    value = metadata.get("job_seconds")
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value < 0:
        return None
    return float(value)


def _expected_covers(metadata: dict, name: str) -> list[str]:
    """Return the covers ``name`` must satisfy, refusing a narrowed set.

    The manifest is authoritative. Metadata may repeat a harness's covers, but
    it may not declare a different set: a run cannot pass by dropping a cover
    the control requires.
    """
    required = _manifest_harnesses()[name]
    declared = (metadata.get("expected_covers") or {}).get(name)
    if declared is not None and set(map(str, declared)) != set(required):
        raise MeasurementInputError(f"AC-02 metadata does not name {name}'s manifest covers")
    return required


def _log(path: Path) -> str:
    """Read one captured log as text."""
    return path.read_text(encoding="utf-8", errors="replace")


def _mib(bytes_: int | None) -> float:
    """Convert a byte count to MiB, treating an absent observation as zero."""
    return round((bytes_ or 0) / MIB, 3)
