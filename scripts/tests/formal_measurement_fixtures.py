"""Load the acceptance transcriber with a fixture harness manifest.

The positive and negative acceptance cases share one fixture harness manifest,
one raw-directory builder and one manifest-restoring mixin. Keeping them here
means each case file states only what it asserts, and the binding that a failed
test must undo lives in one place.

Nothing in this module measures anything: ``measurement`` loads the transcriber
by path, and ``RawDirectory`` copies committed fixtures into a scratch
directory. The binding is restored by ``ManifestBinding.tearDown`` on success
and failure alike.
"""

from __future__ import annotations

import importlib.util
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

FIXTURES = SCRIPTS / "tests/fixtures/formal_measurements"

# The production manifest path, captured once before any test overrides it.
_ORIGINAL_MANIFEST = None


def measurement(manifest: str = "harness-manifest.json"):
    """Load the transcription script and bind a fixture harness manifest.

    The binder records the production path the first time it runs so the
    per-test ``tearDown`` can restore it; every test that loads the transcriber
    runs inside a ``ManifestBinding`` that restores the path afterwards.
    """
    global _ORIGINAL_MANIFEST
    spec = importlib.util.spec_from_file_location(
        "formal_measurement", SCRIPTS / "formal_measurement.py"
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules["formal_measurement"] = module
    spec.loader.exec_module(module)
    import measurement_model

    if _ORIGINAL_MANIFEST is None:
        _ORIGINAL_MANIFEST = measurement_model.HARNESS_MANIFEST
    measurement_model.HARNESS_MANIFEST = FIXTURES / manifest
    return module


class ManifestBinding(unittest.TestCase):
    """Restore the production harness manifest after each test.

    A module-level ``tearDownModule`` runs once for the whole module, so a
    failed test could leave the fixture binding in force for the next one. This
    base restores it in ``tearDown`` on success and failure alike.
    """

    def tearDown(self) -> None:
        """Restore the manifest binding the test installed."""
        if _ORIGINAL_MANIFEST is not None:
            import measurement_model

            measurement_model.HARNESS_MANIFEST = _ORIGINAL_MANIFEST
        super().tearDown()


def metadata() -> dict:
    """Return the fixture metadata."""
    return json.loads((FIXTURES / "metadata.json").read_text(encoding="utf-8"))


class RawDirectory:
    """A temporary raw directory holding selected fixture files."""

    def __init__(self, *names: str) -> None:
        """Copy the metadata and the named fixture files into a scratch directory."""
        self._directory = tempfile.TemporaryDirectory()
        self.path = Path(self._directory.name)
        for name in ("metadata.json", *names):
            shutil.copy(FIXTURES / name, self.path / name)

    def replace(self, name: str, **changes: object) -> "RawDirectory":
        """Change fields of one copied wrapper record, returning self."""
        document = json.loads((self.path / name).read_text(encoding="utf-8"))
        document.update(changes)
        (self.path / name).write_text(json.dumps(document, indent=2), encoding="utf-8")
        return self

    def __enter__(self) -> "RawDirectory":
        """Return the scratch directory handle for a ``with`` block."""
        return self

    def __exit__(self, *_exc: object) -> None:
        """Remove the scratch directory when the block ends."""
        self._directory.cleanup()
