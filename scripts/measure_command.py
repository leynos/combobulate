#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = []
# ///
"""Run one command under a wall, memory and timeout wrapper.

The acceptance controls measure a verifier run, and a run that is killed by a
budget must still leave a record: a missing record would read as "not run"
rather than "exceeded". This wrapper therefore writes one JSON record whatever
happens, including a hard kill, and captures the log beside it.

Wall time is measured around the child. Peak memory is the child's maximum
resident set as reported by ``/usr/bin/time -v``; the cgroup's ``memory.peak``
is recorded beside it as a secondary observation of the same run.

For example, the hosted measurement jobs run one Verus root as::

    scripts/measure_command.py --record raw/ac-01-run.json --timeout 30 -- \\
        prover-tools verus run --repo-root . --proof-file crates/.../cardinality.rs
"""

from __future__ import annotations

import argparse
import json
import os
import resource
import signal
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

TIME = "/usr/bin/time"


@dataclass(frozen=True, slots=True)
class RunRequest:
    """One command and the wrapper settings it runs under."""

    command: list[str]
    record_path: Path
    log_path: Path
    timeout_seconds: float
    memory_limit_bytes: int | None


def parse_time_report(path: Path) -> dict:
    """Read the facts ``GNU time -v`` recorded about one child process.

    A killed child may leave no report; the caller then records the facts it
    has rather than inventing a memory value.

    Examples
    --------
    A missing report yields an empty mapping rather than raising.
    """
    if not path.is_file():
        return {}
    report = {}
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        key, _, value = line.partition(": ")
        stripped = value.strip()
        if key.strip() == "Maximum resident set size (kbytes)":
            report["peak_rss_bytes"] = int(stripped) * 1024
        elif key.strip() == "Elapsed (wall clock) time (h:mm:ss or m:ss)":
            report["time_report_wall"] = stripped
        elif key.strip() == "Exit status":
            report["time_report_exit"] = int(stripped)
    return report


def cgroup_peak() -> int | None:
    """Return the current cgroup's memory peak in bytes, when readable."""
    try:
        return int(Path("/sys/fs/cgroup/memory.peak").read_text().strip())
    except (OSError, ValueError):
        return None


def limit_memory(limit_bytes: int | None):
    """Return a pre-exec hook applying an address-space limit, or None."""
    if limit_bytes is None:
        return None

    def apply() -> None:
        """Apply the address-space limit in the child before it execs."""
        resource.setrlimit(resource.RLIMIT_AS, (limit_bytes, limit_bytes))

    return apply


def terminate(process: subprocess.Popen) -> None:
    """Kill the measured process group, not only the timing wrapper.

    ``/usr/bin/time`` forks the measured command, so killing the wrapper alone
    leaves the verifier and its solver children running and writing the log.
    The child is started as a session leader, which makes its process group the
    unit that bounds the measurement.
    """
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    process.kill()


def run(request: RunRequest) -> dict:
    """Run ``request.command`` and write the record, even when it is killed.

    Raises
    ------
    OSError
        When the command cannot be started; the error is recorded before it is
        re-raised so a missing tool is not mistaken for a failed run.
    """
    time_path = request.record_path.with_suffix(".time")
    time_path.parent.mkdir(parents=True, exist_ok=True)
    request.log_path.parent.mkdir(parents=True, exist_ok=True)
    argv = [TIME, "-v", "-o", str(time_path), *request.command]
    started = time.monotonic()
    timed_out = False
    with request.log_path.open("wb") as log:
        process = subprocess.Popen(
            argv,
            stdout=log,
            stderr=subprocess.STDOUT,
            preexec_fn=limit_memory(request.memory_limit_bytes),
            start_new_session=True,
        )
        try:
            exit_code = process.wait(timeout=request.timeout_seconds)
        except subprocess.TimeoutExpired:
            terminate(process)
            exit_code = process.wait()
            timed_out = True
    wall_seconds = round(time.monotonic() - started, 3)
    facts = parse_time_report(time_path)
    record = {
        "command": request.command,
        "exit_code": exit_code,
        "timed_out": timed_out,
        "wall_seconds": wall_seconds,
        "memory_limit_bytes": request.memory_limit_bytes,
        "peak_rss_bytes": facts.get("peak_rss_bytes"),
        "cgroup_peak_bytes": cgroup_peak(),
        "log": str(request.log_path),
    }
    request.record_path.write_text(
        json.dumps(record, indent=2) + "\n", encoding="utf-8"
    )
    return record


def main(argv: list[str] | None = None) -> int:
    """Run one measured command; the child's exit status is returned."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", required=True, type=Path)
    parser.add_argument("--log", type=Path)
    parser.add_argument("--timeout", required=True, type=float)
    parser.add_argument("--memory-limit", type=int)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    arguments = parser.parse_args(argv)
    command = arguments.command[1:] if arguments.command[:1] == ["--"] else arguments.command
    if not command:
        parser.error("a command is required after --")
    log = arguments.log or arguments.record.with_suffix(".log")
    try:
        record = run(
            RunRequest(
                command=command,
                record_path=arguments.record,
                log_path=log,
                timeout_seconds=arguments.timeout,
                memory_limit_bytes=arguments.memory_limit,
            )
        )
    except OSError as error:
        arguments.record.write_text(
            json.dumps(
                {"command": command, "error": str(error), "timed_out": False},
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        print(f"could not start {command[0]!r}: {error}", file=sys.stderr)
        return 127
    print(json.dumps(record, indent=2))
    return record["exit_code"]


if __name__ == "__main__":
    sys.exit(main())