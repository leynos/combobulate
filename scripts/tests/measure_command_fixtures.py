"""Shared fixtures for the measurement-wrapper tests.

The wrapper is a ``uv run --script`` file, so a test loads it by path rather
than importing it. Both the timeout cases and the cleanup-I/O cases need that
loader, a stand-in for ``/usr/bin/time`` and a liveness check, so they live
here once rather than being copied with slightly different signatures.
"""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))


def measurement():
    """Load the measurement wrapper by path, as the uv script it is."""
    spec = importlib.util.spec_from_file_location(
        "measure_command", SCRIPTS / "measure_command.py"
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules["measure_command"] = module
    spec.loader.exec_module(module)
    return module


def stand_in_time(directory: Path, report: str = "") -> Path:
    """Write a tiny stand-in for ``/usr/bin/time`` that execs its command.

    ``report`` is written to the ``-o`` path before the command runs, so a
    test can exercise the parser without depending on GNU time being installed.
    The wrapper invokes ``time -v -o <path> <command>``, so the stand-in drops
    the first three arguments and execs the rest.
    """
    path = directory / "time"
    lines = ["#!/bin/sh"]
    if report:
        payload = directory / "time.report"
        payload.write_text(report, encoding="utf-8")
        lines.append('cat "' + str(payload) + '" > "$3"')
    lines.extend(["shift 3", 'exec "$@"'])
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    path.chmod(0o755)
    return path


def is_running(pid: int) -> bool:
    """Report whether ``pid`` is a live process rather than a zombie.

    A host without ``/proc`` cannot answer the question, so it fails loudly
    instead of reporting every process as gone: a silent ``False`` would let
    the timeout test pass on a platform where it never observed anything.
    """
    proc = Path("/proc")
    if not proc.is_dir():
        raise RuntimeError(
            "this test reads /proc to check a child has stopped; it cannot "
            "run on a host without procfs"
        )
    try:
        state = (proc / str(pid) / "stat").read_text(encoding="utf-8").split()[2]
    except (FileNotFoundError, IndexError, ProcessLookupError):
        return False
    return state != "Z"
