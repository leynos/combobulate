"""Check retained evidence, tool provenance and preflight refusals.

The identity proof's verdict rests not only on the summary counts but on the
compiler provenance recorded for the artefact manifest, the raw logs retained
beside each run, and the digest preflight that stops missing or changed
producer artefacts before consumer verification. These cases pin those pure
helpers without running an installed verifier.
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from collections.abc import Generator
from contextlib import contextmanager
from pathlib import Path
from types import SimpleNamespace
from typing import NamedTuple, cast
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import verus_identity_controls
from verus_identity import Step, _clear_previous, _write_status
from verus_identity_artefacts import _verus_toolchain, _version_facts
from verus_identity_controls import (
    ArtefactBinding,
    Run,
    preflight_refusal,
    positive,
    verify_bound_manifest,
)


class ToolProvenanceTests(unittest.TestCase):
    """Require the artefact manifest to record the actual verification compiler."""

    def test_rustc_facts_are_read_from_rustc_not_cargo(self) -> None:
        """Cargo's release must not be mistaken for the Rust compiler version."""
        rustc = [
            'rustc 1.98.0 (88d9e12ae 2026-08-18)',
            'binary: rustc',
            'host: x86_64-unknown-linux-gnu',
            'release: 1.98.0',
        ]
        cargo = [
            'cargo 1.101.0-nightly (3c747ea3e 2026-11-03)',
            'release: 1.101.0-nightly',
            'host: x86_64-unknown-linux-gnu',
        ]
        facts = _version_facts(rustc, cargo)
        self.assertEqual(facts.rustc, rustc[0], 'the rustc line must come from rustc -vV')
        self.assertEqual(facts.rustc_release, '1.98.0', 'the release must be rustc 1.98.0')
        self.assertEqual(facts.cargo, cargo[0], 'the Cargo line must remain distinct')
        self.assertNotIn('1.101', facts.rustc, 'Cargo nightly must not label the compiler')

    def test_the_verus_toolchain_is_read_from_release_metadata(self) -> None:
        """The sibling version.json names the toolchain that runs Verus."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            cargo = release / 'cargo-verus'
            cargo.write_text('', encoding='utf-8')
            (release / 'version.json').write_text(
                json.dumps(
                    {
                        'verus': {
                            'toolchain': (
                                '1.98.0-x86_64-unknown-linux-gnu '
                                '(overridden by environment variable RUSTUP_TOOLCHAIN)'
                            )
                        }
                    }
                ),
                encoding='utf-8',
            )
            self.assertEqual(
                _verus_toolchain(str(cargo)),
                '1.98.0-x86_64-unknown-linux-gnu',
                'the toolchain token must precede the override note',
            )

    def test_missing_release_metadata_yields_no_toolchain(self) -> None:
        """An absent version.json must fail the provenance check, not invent one."""
        with tempfile.TemporaryDirectory() as directory:
            cargo = Path(directory) / 'cargo-verus'
            cargo.write_text('', encoding='utf-8')
            self.assertEqual(
                _verus_toolchain(str(cargo)),
                '',
                'missing release metadata must yield the empty toolchain',
            )


class RetainedStatusTests(unittest.TestCase):
    """Require the Verus driver to leave a status manifest beside its logs."""

    def test_status_manifest_records_failure_and_skipped_steps(self) -> None:
        """A failed step must leave its detail and name the skipped remainder."""
        step = cast(Step, lambda *_: (True, "unused"))

        with tempfile.TemporaryDirectory() as directory:
            logs = Path(directory)
            plan: list[tuple[str, str, Step]] = [
                ("positive", "positive.log", step),
                ("negative", "negative.log", step),
            ]
            (logs / "negative.log").write_text("stale log\n", encoding="utf-8")
            (logs / "identity-status.json").write_text("{}\n", encoding="utf-8")
            _clear_previous(logs, plan)
            self.assertFalse(
                (logs / "negative.log").exists(), "a stale later-step log must be removed"
            )
            self.assertFalse(
                (logs / "identity-status.json").exists(), "a stale status must be removed"
            )
            positive_log = logs / "positive.log"
            positive_log.write_text("raw positive output\n", encoding="utf-8")
            _write_status(plan, [("positive", positive_log, (False, "seeded failure"))], logs)
            status = json.loads((logs / "identity-status.json").read_text(encoding="utf-8"))
        self.assertEqual(status["matched"], 0, "no step matched after a failure")
        self.assertEqual(status["did_not_match"], 2, "the failure and skipped step both count")
        self.assertEqual(status["skipped"], ["negative"], "the skipped step must be named")
        self.assertEqual(
            status["steps"],
            [
                {
                    "name": "positive",
                    "ok": False,
                    "detail": "seeded failure",
                    "log": "positive.log",
                    "log_exists": True,
                }
            ],
            "the failed step must retain its detail and log name",
        )


class PreflightRefusalTests(unittest.TestCase):
    """Require missing or changed producer artefacts to stop before verification."""

    def test_matching_artefacts_pass_and_changed_ones_are_refused(self) -> None:
        """A digest change must refuse the pair before any consumer verification."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            library = release / 'libcombobulate_identity.rmeta'
            metadata = release / 'libcombobulate_identity.vir'
            library.write_bytes(b'library')
            metadata.write_bytes(b'metadata')
            expected = ArtefactBinding.from_paths(library, metadata)
            self.assertIsNone(
                preflight_refusal(expected),
                'matching library and metadata digests must be admitted',
            )
            metadata.write_bytes(b'changed metadata')
            refusal = preflight_refusal(expected)
            self.assertIsNotNone(refusal, 'changed metadata must be refused')
            self.assertIn(
                'metadata digest changed', refusal or '', 'the refusal must name metadata'
            )
            library.unlink()
            refusal = preflight_refusal(expected)
            self.assertIsNotNone(refusal, 'a missing library must be refused')
            self.assertIn(
                'missing producer library',
                refusal or '',
                'the refusal must name the missing library',
            )

    def test_perturbed_verification_refuses_before_the_verifier_runs(self) -> None:
        """A digest failure must return a refusal without invoking the verifier."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            library = release / 'libcombobulate_identity.rmeta'
            metadata = release / 'libcombobulate_identity.vir'
            library.write_bytes(b'library')
            metadata.write_bytes(b'metadata')
            expected = ArtefactBinding.from_paths(library, metadata)
            library.unlink()
            scratch = SimpleNamespace(
                consumer_manifest=release / 'Cargo.toml',
                consumer_source=release / 'src/main.rs',
            )
            with patch.object(
                verus_identity_controls,
                'verify_manifest',
                side_effect=AssertionError('the verifier must not run'),
            ) as verifier:
                run = verify_bound_manifest({}, 'unused-cargo', scratch, expected)
            verifier.assert_not_called()
        self.assertEqual(
            run.exit_code, 2, 'a preflight refusal must be distinguishable'
        )
        self.assertIn(
            'missing producer library',
            run.output,
            'the refusal must name the missing library',
        )


class PositiveFixture(NamedTuple):
    """The scratch namespace and bound pair one positive-route test needs."""

    scratch: SimpleNamespace
    expected: ArtefactBinding
    build: Run


def _positive_build() -> Run:
    """Return a clean build run reporting the producer and consumer tail."""
    return Run(
        0,
        18,
        0,
        'verification results:: 12 verified, 0 errors\n'
        'verification results:: 6 verified, 0 errors\n',
    )


def _positive_fixture(release: Path, *, perturb_metadata: bool = False) -> PositiveFixture:
    """Build a scratch namespace and bounded pair for a positive-route test."""
    library = release / 'libcombobulate_identity.rmeta'
    metadata = release / 'libcombobulate_identity.vir'
    library.write_bytes(b'library')
    metadata.write_bytes(b'metadata')
    expected = ArtefactBinding.from_paths(library, metadata)
    if perturb_metadata:
        metadata.write_bytes(b'changed metadata')
    scratch = SimpleNamespace(
        consumer_manifest=release / 'consumer/Cargo.toml',
        producer_source=release / 'producer/src/i64_vector.rs',
        consumer_source=release / 'consumer/src/main.rs',
    )
    return PositiveFixture(scratch, expected, _positive_build())


@contextmanager
def _positive_patches(fixture: PositiveFixture) -> Generator[None]:
    """Patch the build, binding and tree factories to the given fixture."""

    @contextmanager
    def fake_tree():
        """Yield the prepared scratch namespace for this test."""
        yield fixture.scratch

    with (
        patch.object(verus_identity_controls, 'disposable_tree', fake_tree),
        patch.object(
            verus_identity_controls,
            'verify_manifest_verbose',
            return_value=fixture.build,
        ),
        patch.object(
            verus_identity_controls,
            '_binding_from_build',
            return_value=fixture.expected,
        ),
    ):
        yield


class PositiveRouteTests(unittest.TestCase):
    """Require the normal positive route to consume its pair through the guard."""

    def test_positive_verifies_its_bound_pair_through_the_guarded_route(self) -> None:
        """The positive step must call verify_bound_manifest with the pair it built."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            fixture = _positive_fixture(release)
            bound = Run(0, 6, 0, 'verification results:: 6 verified, 0 errors\n')
            with (
                _positive_patches(fixture),
                patch.object(
                    verus_identity_controls,
                    'verify_bound_manifest',
                    return_value=bound,
                ) as guarded,
            ):
                ok, detail = positive({}, 'unused-cargo', release / 'positive.log')
            guarded.assert_called_once_with({}, 'unused-cargo', fixture.scratch, fixture.expected)
        self.assertTrue(ok, f'the guarded positive run must pass: {detail}')

    def test_positive_refuses_a_perturbed_pair_before_the_verifier_runs(self) -> None:
        """The positive route's guard must stop a changed pair before verification."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            fixture = _positive_fixture(release, perturb_metadata=True)
            with (
                _positive_patches(fixture),
                patch.object(
                    verus_identity_controls,
                    'verify_manifest',
                    side_effect=AssertionError('the verifier must not run'),
                ) as verifier,
            ):
                ok, detail = positive({}, 'unused-cargo', release / 'positive.log')
            verifier.assert_not_called()
        self.assertFalse(ok, f'a perturbed pair must fail the positive step: {detail}')
        self.assertIn(
            'refused before consumer verification',
            detail,
            'the positive detail must name the preflight refusal',
        )

    def test_positive_fails_when_the_guarded_consumer_run_is_refused(self) -> None:
        """A preflight refusal on the bound pair must fail the positive step."""
        with tempfile.TemporaryDirectory() as directory:
            release = Path(directory)
            fixture = _positive_fixture(release)
            refused = Run(2, 0, 0, 'refused before consumer verification\n')
            with (
                _positive_patches(fixture),
                patch.object(
                    verus_identity_controls,
                    'verify_bound_manifest',
                    return_value=refused,
                ),
            ):
                ok, _ = positive({}, 'unused-cargo', release / 'positive.log')
        self.assertFalse(ok, 'a guarded consumer refusal must fail the positive step')


if __name__ == '__main__':
    unittest.main()
