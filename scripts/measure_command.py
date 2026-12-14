#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = ["cyclopts==5.2.0"]
# ///
"""Run one command under a wall, memory and timeout wrapper.

The acceptance controls measure a verifier run, and a run that is killed by a
budget must still leave a record: a missing record would read as "not run"
rather than "exceeded". This wrapper therefore writes one JSON record whatever
happens, including a hard kill, and captures the log beside it.

Wall time is measured around the child. Peak memory is the child's maximum
resident set as reported by ``/usr/bin/time -v``; the cgroup's ``memory.peak``
is recorded beside it as a secondary observation of the same run.

A timeout is only safe when the measured process group is confirmed stopped: a
surviving verifier would contaminate the next harness's measurement. The record
therefore carries ``cleanup_confirmed``, and the process exits with
:data:`CLEANUP_FAILURE_STATUS` when cleanup could not be confirmed. That status
is distinct from an ordinary verification failure so a caller can stop rather
than treat a leaked workload as a measured result.

For example, the hosted measurement jobs run one Verus root as::

    scripts/measure_command.py --record raw/ac-01-run.json --timeout 30 -- \\
        prover-tools verus run --repo-root . --proof-file crates/.../cardinality.rs
"""

from __future__ import annotations

import json
import os
import resource
import shutil
import signal
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

TIME = "/usr/bin/time"

# The status a measurement exits with when its process group could not be
# confirmed stopped. 125 is outside the range a signal-killed child produces
# (128 + signal), so a caller can stop the measurement loop on a leaked
# workload without mistaking it for a verifier's own failure.
CLEANUP_FAILURE_STATUS = 125
# The cgroup the wrapper records as a secondary memory observation.
CGROUP_PEAK = Path("/sys/fs/cgroup/memory.peak")


class RecordWriteError(OSError):
    """The run finished but its record could not be written.

    A start failure raises ``OSError`` before the process exists; this one is
    raised after it has exited and carries the facts that could not be stored,
    so the caller can still tell an unconfirmed cleanup from a confirmed one.
    """

    def __init__(self, record: dict, error: OSError) -> None:
        """Retain the record whose write failed and the underlying error."""
        super().__init__(str(error))
        self.record = record
        self.error = error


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


def cgroup_peak(path: Path = CGROUP_PEAK) -> int | None:
    """Return the memory peak recorded at ``path`` in bytes, when readable.

    ``path`` is a parameter so a test can hand in a file rather than depend on
    the host's cgroup layout.

    Examples
    --------
    A path that does not exist yields ``None`` rather than raising.
    """
    try:
        return int(path.read_text().strip())
    except (OSError, ValueError):
        return None


def resolve_time() -> str | None:
    """Return the timing tool to run, or ``None`` when it is not installed.

    ``TIME`` is module-scoped so a test can substitute a stand-in. An absolute
    path is used when it exists, whether or not it is executable on the host,
    so a deliberately absent tool is refused here rather than at the spawn.
    """
    if os.path.isabs(TIME) and os.path.exists(TIME):
        return TIME
    return shutil.which(TIME)


def limit_memory(limit_bytes: int | None):
    """Return a pre-exec hook applying an address-space limit, or None."""
    if limit_bytes is None:
        return None

    def apply() -> None:
        """Apply the address-space limit in the child before it execs."""
        resource.setrlimit(resource.RLIMIT_AS, (limit_bytes, limit_bytes))

    return apply


def terminate(process: subprocess.Popen, grace_seconds: float = 5.0) -> bool:
    """Kill the measured process group and confirm that it has stopped.

    ``/usr/bin/time`` forks the measured command, so killing the wrapper alone
    leaves the verifier and its solver children running and writing the log.
    The child is a session leader, which makes its process group the unit that
    bounds the measurement.

    The grace period bounds the whole cleanup, not only the polling: reaping the
    direct child and observing the group are both charged to the same deadline.
    Returns whether the group is gone before that deadline expires.
    """
    deadline = time.monotonic() + grace_seconds
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    # Reap the leader first. A zombie remains a member of its process group, so
    # polling before reaping would wait out the grace on a group that is
    # already dead.
    try:
        process.wait(timeout=max(deadline - time.monotonic(), 0.0))
    except subprocess.TimeoutExpired:
        return False
    while time.monotonic() < deadline:
        try:
            os.killpg(process.pid, 0)
        except ProcessLookupError:
            return True
        time.sleep(0.05)
    return False


def run(request: RunRequest, *, time_command: str | None = None) -> dict:
    """Run ``request.command`` and write the record, even when it is killed.

    A timeout whose process group cannot be confirmed stopped still writes its
    record: the timeout, the failed cleanup and the observations made so far
    are facts transcription should see. ``cleanup_confirmed`` distinguishes
    confirmed termination from failed cleanup, and the caller decides whether a
    leaked group aborts the surrounding measurement.

    Raises
    ------
    OSError
        When the command cannot be started; the error is recorded before it is
        re-raised so a missing tool is not mistaken for a failed run.
    """
    # ``time_command`` is a parameter rather than a default bound here, so a
    # caller that substitutes the tool after import is honoured.
    time_command = time_command or resolve_time()
    time_path = request.record_path.with_suffix(".time")
    time_path.parent.mkdir(parents=True, exist_ok=True)
    request.log_path.parent.mkdir(parents=True, exist_ok=True)
    # A re-run with the same record path would otherwise read the previous
    # run's report: a killed run writes no new one, because ``time`` dies with
    # the group. Removing it makes an absent report mean "this run observed
    # nothing" rather than "the last run's peak belongs to this one".
    time_path.unlink(missing_ok=True)
    argv = [time_command, "-v", "-o", str(time_path), *request.command]
    started = time.monotonic()
    timed_out = False
    cleanup_confirmed = True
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
            cleanup_confirmed = terminate(process)
            if process.returncode is not None:
                exit_code = process.returncode
            else:
                # The group outlived the grace, so the leader never exited on
                # its own. Report the signal that was sent rather than zero.
                exit_code = -signal.SIGKILL
            timed_out = True
    wall_seconds = round(time.monotonic() - started, 3)
    facts = parse_time_report(time_path)
    record = {
        "command": request.command,
        "exit_code": exit_code,
        "timed_out": timed_out,
        "cleanup_confirmed": cleanup_confirmed,
        "wall_seconds": wall_seconds,
        "memory_limit_bytes": request.memory_limit_bytes,
        "peak_rss_bytes": facts.get("peak_rss_bytes"),
        "cgroup_peak_bytes": cgroup_peak(),
        "log": str(request.log_path),
    }
    try:
        request.record_path.write_text(
            json.dumps(record, indent=2) + "\n", encoding="utf-8"
        )
    except OSError as error:
        # The run happened; only its record is missing. Distinguishing this from
        # a start failure keeps the caller from treating an unconfirmed cleanup
        # as a launch problem and continuing beside a leaked process group.
        raise RecordWriteError(record, error) from error
    return record


def startup_failure(
    command: list[str], log_path: Path, memory_limit: int | None, error: OSError
) -> dict:
    """Render the record a command that could not start leaves behind.

    The transcription reads ``wall_seconds`` and ``exit_code`` from every
    wrapper record, so the failure record carries the same shape with the
    facts it has: no observation was made, and the exit status is 127.
    """
    return {
        "command": command,
        "error": str(error),
        "exit_code": 127,
        "timed_out": False,
        "cleanup_confirmed": True,
        "wall_seconds": 0.0,
        "memory_limit_bytes": memory_limit,
        "peak_rss_bytes": None,
        "cgroup_peak_bytes": None,
        "log": str(log_path),
    }


def measure(
    command: list[str],
    *,
    record: Path,
    timeout: float,
    log: Path | None = None,
    memory_limit: int | None = None,
) -> int:
    """Run one measured command and return its exit status.

    A command that cannot start still leaves a record, so the transcription
    reports a launch failure instead of losing the run. A timeout whose process
    group could not be confirmed stopped also leaves its record, and returns
    :data:`CLEANUP_FAILURE_STATUS` so the caller stops rather than measuring
    the next workload beside a leaked one.
    """
    log_path = log or record.with_suffix(".log")
    # A launch failure still has to leave a readable record, so the record's
    # directory is created here rather than only inside run(). Otherwise the
    # missing-timing-tool branch below would fail with FileNotFoundError on
    # `--record raw/ac08.json` and publish nothing at all.
    record.parent.mkdir(parents=True, exist_ok=True)
    log_path.parent.mkdir(parents=True, exist_ok=True)
    # The wrapper starts `time`, not the command. A launch failure therefore
    # means the timing tool is missing, while a command that cannot start is
    # `time` reporting status 127. Both have to leave a readable record.
    # ``TIME`` is module-scoped so a test can substitute a stand-in tool. An
    # absolute path is used as given when it exists, whether or not it is
    # executable, so a deliberately absent tool is refused here.
    installed = resolve_time()
    if installed is None:
        failure = startup_failure(
            command, log_path, memory_limit, FileNotFoundError(TIME)
        )
        record.write_text(json.dumps(failure, indent=2) + "\n", encoding="utf-8")
        print(f"could not start {TIME!r}: it is not installed", file=sys.stderr)
        return 127
    try:
        result = run(
            RunRequest(
                command=command,
                record_path=record,
                log_path=log_path,
                timeout_seconds=timeout,
                memory_limit_bytes=memory_limit,
            ),
            time_command=installed,
        )
    except RecordWriteError as error:
        # The run finished but its record could not be stored. The cleanup
        # status is the fact the caller acts on: an unconfirmed cleanup must
        # still stop the loop, and a confirmed one must not be read as a start
        # failure (127) whose zero wall time would look like "never ran".
        if not error.record.get("cleanup_confirmed", True):
            print(
                f"the measured process group did not stop and its record could "
                f"not be written to {record}: {error.error}",
                file=sys.stderr,
            )
            return CLEANUP_FAILURE_STATUS
        print(
            f"the run finished but its record could not be written to {record}: "
            f"{error.error}",
            file=sys.stderr,
        )
        return 1
    except OSError as error:
        failure = startup_failure(command, log_path, memory_limit, error)
        record.write_text(json.dumps(failure, indent=2) + "\n", encoding="utf-8")
        print(f"could not start {installed!r}: {error}", file=sys.stderr)
        return 127
    print(json.dumps(result, indent=2))
    if not result["cleanup_confirmed"]:
        print(
            f"the measured process group did not stop; {record} records the "
            "timeout and the failed cleanup",
            file=sys.stderr,
        )
        return CLEANUP_FAILURE_STATUS
    return int(result["exit_code"])


app = App(help=__doc__)


@app.default
def main(
    command: Annotated[list[str], Parameter(allow_leading_hyphen=True)],
    *,
    record: Annotated[Path, Parameter(name="--record")],
    timeout: Annotated[float, Parameter(name="--timeout")],
    log: Annotated[Path | None, Parameter(name="--log")] = None,
    memory_limit: Annotated[int | None, Parameter(name="--memory-limit")] = None,
) -> None:
    """Run one measured command; its exit status becomes this process's status."""
    sys.exit(
        measure(
            command,
            record=record,
            timeout=timeout,
            log=log,
            memory_limit=memory_limit,
        )
    )


if __name__ == "__main__":
    app()