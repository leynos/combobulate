"""Keep an unconfirmed cleanup distinguishable when the record cannot be written.

The AC-02 loop stops on the wrapper's cleanup-failure status and continues for
an ordinary verification failure. If a write failure after an unconfirmed
cleanup were reported as a start failure (127), the loop would start the next
harness beside a leaked process group. These cases force the record write to
fail and require the cleanup status to survive, beside the write-success cases
in :mod:`test_measure_command`.
"""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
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


def stand_in_time(directory: Path) -> Path:
    """Write a stand-in timing tool that runs its command and exits with it."""
    tool = directory / "time"
    tool.write_text('#!/bin/sh\nshift 3\nexec "$@"\n', encoding="utf-8")
    tool.chmod(0o755)
    return tool


class RecordWriteFailureTests(unittest.TestCase):
    """A record write failure must not erase an unconfirmed cleanup."""

    def test_an_unconfirmed_cleanup_with_a_failed_write_returns_125(self) -> None:
        """The cleanup status outranks the write failure.

        The record write is forced to fail by making the record path a
        directory, so ``write_text`` raises ``IsADirectoryError``. An
        unconfirmed cleanup must still exit with the cleanup status.
        """
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root))
            original_terminate = module.terminate
            # A directory where the record file should be makes the write fail.
            record = root / "record.json"
            record.mkdir()

            def unconfirmed(process: subprocess.Popen, grace_seconds: float = 5.0) -> bool:
                """Stop the group for hygiene but report the confirmation lost."""
                original_terminate(process, grace_seconds)
                return False

            module.terminate = unconfirmed
            try:
                status = module.measure(
                    ["/bin/sh", "-c", "sleep 30"],
                    record=record,
                    timeout=0.5,
                    log=root / "run.log",
                    memory_limit=None,
                )
            finally:
                module.terminate = original_terminate
        self.assertEqual(
            status,
            module.CLEANUP_FAILURE_STATUS,
            "an unconfirmed cleanup must stop the loop even when its record is lost",
        )

    def test_a_confirmed_cleanup_with_a_failed_write_is_not_125(self) -> None:
        """A confirmed cleanup with a lost record is a write failure, not 125."""
        module = measurement()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module.TIME = str(stand_in_time(root))
            record = root / "record.json"
            record.mkdir()
            status = module.measure(
                ["/bin/true"],
                record=record,
                timeout=5,
                log=root / "run.log",
                memory_limit=None,
            )
        self.assertNotEqual(
            status,
            module.CLEANUP_FAILURE_STATUS,
            "a confirmed cleanup must not be reported as a leaked group",
        )
        self.assertNotEqual(
            status,
            127,
            "a lost record after a finished run is not a start failure",
        )


if __name__ == "__main__":
    unittest.main()
