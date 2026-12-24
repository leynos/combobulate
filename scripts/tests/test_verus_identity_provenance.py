"""Require selected Verus provenance and retained rebuild evidence.

The identity proof must name the Verus release that actually ran, not copy the
repository pin, and each rebuild control must keep its setup or changed-producer
build output beside the final invocation so a reader can re-derive the verdict.
These tests exercise those pure seams without installing a verifier.
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from contextlib import contextmanager
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from captured_command import CapturedResult
import verus_identity_artefacts
import verus_identity_rebuild
from verus_identity_artefacts import _tool_evidence, _verus_version
from verus_identity_controls import Run
from verus_identity_rebuild import (
    ChangedMetadata,
    PositiveSetup,
    _write_log,
    failed_rebuild,
    missing_library,
    missing_metadata,
    swapped_metadata,
)

ROOT = Path(__file__).resolve().parents[2]
PIN = (ROOT / "tools/verus/VERSION").read_text(encoding="utf-8").strip()


def _release(directory: str, version: str) -> Path:
    """Write a minimal Verus release metadata file beside a fake cargo-verus."""
    release = Path(directory)
    cargo = release / "cargo-verus"
    cargo.write_text("", encoding="utf-8")
    (release / "version.json").write_text(
        json.dumps(
            {
                "verus": {
                    "version": version,
                    "toolchain": (
                        "test-toolchain-x86_64-unknown-linux-gnu "
                        "(overridden by environment variable RUSTUP_TOOLCHAIN)"
                    ),
                }
            }
        ),
        encoding="utf-8",
    )
    return cargo


def _version_lines(argv: list[str], _environment: dict[str, str]) -> list[str]:
    """Return compiler facts for either rustup version query."""
    if "rustc" in argv:
        return [
            "rustc 0.0.0 (0000000 2026-01-01)",
            "host: x86_64-unknown-linux-gnu",
            "release: 0.0.0",
        ]
    return ["cargo 0.0.0 (0000000 2026-01-01)"]


def _tool_evidence_for(directory: str, version: str):
    """Query tool evidence for one fake installation version."""
    cargo = _release(directory, version)
    with (
        patch.object(
            verus_identity_artefacts, "_version_lines", side_effect=_version_lines
        ),
        patch.object(
            verus_identity_artefacts, "_version_output", return_value="test-solver"
        ),
        patch.object(
            verus_identity_artefacts,
            "run_captured",
            return_value=CapturedResult(0, "abc123\n"),
        ),
    ):
        return _tool_evidence({"VERUS_Z3_PATH": "/z3"}, str(cargo))


@contextmanager
def _fake_tree():
    """Yield a scratch namespace sufficient for rebuild early-return paths."""
    yield SimpleNamespace(
        consumer_manifest=Path("/scratch/consumer/Cargo.toml"),
        producer_source=Path("/scratch/producer/src/i64_vector.rs"),
    )


def _setup_run() -> Run:
    """Return a clean positive setup run."""
    return Run(
        0,
        18,
        0,
        "verification results:: 12 verified, 0 errors\n"
        "verification results:: 6 verified, 0 errors\n",
    )


class VerusVersionTests(unittest.TestCase):
    """The manifest records the selected installation's Verus version."""

    def test_version_comes_from_the_selected_release_metadata(self) -> None:
        """The installation's version.json, not the pin file, is copied."""
        with tempfile.TemporaryDirectory() as directory:
            cargo = _release(directory, "0.2026.99.99.deadbee")
            self.assertEqual(
                _verus_version(str(cargo)),
                "0.2026.99.99.deadbee",
                "the version must come from the selected installation metadata",
            )

    def test_missing_metadata_yields_no_version(self) -> None:
        """A release without version.json must not invent a Verus version."""
        with tempfile.TemporaryDirectory() as directory:
            cargo = Path(directory) / "cargo-verus"
            cargo.write_text("", encoding="utf-8")
            self.assertEqual(
                _verus_version(str(cargo)),
                "",
                "missing release metadata must yield an empty version",
            )

    def test_matching_installed_version_passes_the_tool_provenance_check(self) -> None:
        """A selected installation matching the pin must keep the success path."""
        with tempfile.TemporaryDirectory() as directory:
            evidence = _tool_evidence_for(directory, PIN)
            self.assertTrue(
                evidence.ok, "a matching installation and complete facts must pass provenance"
            )
            versions = evidence.record["tool_versions"]
            self.assertEqual(
                versions["verus"],
                PIN,
                "the manifest must record the selected installation's matching version",
            )

    def test_mismatched_installed_version_rejects_the_evidence_build(self) -> None:
        """A selected installation differing from the pin must fail the step."""
        with tempfile.TemporaryDirectory() as directory:
            evidence = _tool_evidence_for(directory, "0.2026.99.99.deadbee")
            self.assertFalse(
                evidence.ok, "a version mismatch must reject the evidence build"
            )
            versions = evidence.record["tool_versions"]
            self.assertEqual(
                versions["verus"],
                "0.2026.99.99.deadbee",
                "the manifest must name the version that actually ran",
            )
            self.assertNotEqual(
                versions["verus"],
                PIN,
                "the manifest must not copy the repository pin on a mismatch",
            )


class RebuildEvidenceTests(unittest.TestCase):
    """Each rebuild control retains setup and final evidence before returning."""

    def test_write_log_keeps_each_stage_with_its_exit_status(self) -> None:
        """Available setup, changed and final outputs remain individually visible."""
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "control.log"
            _write_log(
                log,
                changed=Run(2, 0, 0, "changed build output\n"),
                setup=_setup_run(),
                final=Run(2, 0, 0, "final refusal\n"),
            )
            text = log.read_text(encoding="utf-8")
        for fragment in (
            "=== changed producer build (exit 2) ===\nchanged build output\n",
            "=== positive setup build (exit 0) ===",
            "=== final invocation (exit 2) ===\nfinal refusal\n",
        ):
            self.assertIn(fragment, text, f"the retained log must contain {fragment!r}")

    def test_missing_metadata_retains_setup_evidence_on_early_return(self) -> None:
        """A setup that produces no metadata still writes its build evidence."""
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "missing-metadata.log"
            setup = PositiveSetup(_setup_run(), None, None)
            with (
                patch.object(verus_identity_rebuild, "disposable_tree", _fake_tree),
                patch.object(verus_identity_rebuild, "_positive", return_value=setup),
            ):
                ok, detail = missing_metadata({}, "unused", log)
            text = log.read_text(encoding="utf-8")
        self.assertFalse(ok, f"the control must fail on missing setup metadata: {detail}")
        self.assertIn(
            "=== positive setup build (exit 0) ===",
            text,
            "the setup build status must be retained before the early return",
        )
        self.assertIn(
            "verification results:: 12 verified, 0 errors",
            text,
            "the setup build output must be retained before the early return",
        )

    def test_missing_library_retains_setup_evidence_on_early_return(self) -> None:
        """A setup missing its library still leaves the setup output in the log."""
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "missing-library.log"
            setup = PositiveSetup(_setup_run(), None, None)
            with (
                patch.object(verus_identity_rebuild, "disposable_tree", _fake_tree),
                patch.object(verus_identity_rebuild, "_positive", return_value=setup),
            ):
                ok, detail = missing_library({}, "unused", log)
            text = log.read_text(encoding="utf-8")
        self.assertFalse(ok, f"the control must fail on missing setup library: {detail}")
        self.assertIn(
            "=== positive setup build (exit 0) ===",
            text,
            "the setup build must be retained when no library was found",
        )

    def test_missing_library_retains_setup_and_final_invocation(self) -> None:
        """The guarded refusal and the build that produced its pair both remain."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            library = release / "lib.rmeta"
            metadata = release / "lib.vir"
            library.write_bytes(b"library")
            metadata.write_bytes(b"metadata")
            log = release / "missing-library.log"
            setup = PositiveSetup(_setup_run(), library, metadata)
            final = Run(2, 0, 0, "refused before consumer verification: missing producer library\n")
            with (
                patch.object(verus_identity_rebuild, "disposable_tree", _fake_tree),
                patch.object(verus_identity_rebuild, "_positive", return_value=setup),
                patch.object(
                    verus_identity_rebuild,
                    "verify_bound_manifest",
                    return_value=final,
                ) as guarded,
            ):
                ok, _ = missing_library({}, "unused", log)
            guarded.assert_called_once()
            text = log.read_text(encoding="utf-8")
        self.assertTrue(ok, "the refused pair must make the control succeed")
        self.assertIn("=== positive setup build (exit 0) ===", text, "setup must be retained")
        self.assertIn("=== final invocation (exit 2) ===", text, "final refusal must be retained")
        self.assertIn("missing producer library", text, "the refusal diagnostic must be retained")

    def test_swapped_metadata_retains_changed_build_on_early_return(self) -> None:
        """A changed producer that emits no metadata still retains its build log."""
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "swapped-metadata.log"
            changed = ChangedMetadata(Run(1, 0, 0, "changed build failed\n"), None)
            with (
                patch.object(verus_identity_rebuild, "disposable_tree", _fake_tree),
                patch.object(
                    verus_identity_rebuild, "_changed_metadata", return_value=changed
                ),
            ):
                ok, detail = swapped_metadata({}, "unused", log)
            text = log.read_text(encoding="utf-8")
        self.assertFalse(ok, f"a missing changed producer must fail the control: {detail}")
        self.assertIn(
            "=== changed producer build (exit 1) ===\nchanged build failed\n",
            text,
            "the changed-producer build must be retained before the early return",
        )

    def test_failed_rebuild_retains_setup_evidence_on_early_return(self) -> None:
        """A failed rebuild setup still writes its build status and output."""
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "failed-rebuild.log"
            setup = PositiveSetup(_setup_run(), None, None)
            with (
                patch.object(verus_identity_rebuild, "disposable_tree", _fake_tree),
                patch.object(verus_identity_rebuild, "_positive", return_value=setup),
            ):
                ok, detail = failed_rebuild({}, "unused", log)
            text = log.read_text(encoding="utf-8")
        self.assertFalse(ok, f"the control must fail on missing setup library: {detail}")
        self.assertIn(
            "=== positive setup build (exit 0) ===",
            text,
            "the setup build must be retained before the failed-rebuild early return",
        )


if __name__ == "__main__":
    unittest.main()
