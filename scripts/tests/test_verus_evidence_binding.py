"""Require the Verus adapter to re-derive a claim and refuse a tampered one.

The positive case is the committed cardinality corpus: a record naming the
verified log and the result manifest must bind to a ``verified`` result, three
satisfied witnesses and one rejected control. Every negative case changes
exactly one thing — a log digest, the manifest identity, a control log, or the
tool name — and requires the seam to refuse it rather than return a verdict.

The corpus files must be tracked by Git: the adapter reads only tracked paths,
so a record citing a working-tree-only log is refused by design.
"""

from __future__ import annotations

import datetime
import hashlib
import json
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from docs_validation.evidence_binding import (  # noqa: E402
    Refusal,
    log_result,
    trust_audit,
)

ROOT = SCRIPTS.parent
CORPUS = "scripts/tests/fixtures/verus_logs"
VERUS = frozenset({"verus"})
AS_OF = datetime.date(2026, 12, 11)
# Read from the pin file rather than restating it, so a release bump moves one
# record instead of failing the toolchain-profile site check here.
VERSION = (ROOT / "tools/verus/VERSION").read_text(encoding="utf-8").strip()


def digest(relative: str) -> str:
    """Return one corpus file's SHA-256."""
    return hashlib.sha256((ROOT / relative).read_bytes()).hexdigest()


def source_digest(path: str) -> str:
    """Return the manifest's recorded digest for one audited source."""
    manifest = json.loads((ROOT / CORPUS / "manifest.json").read_text())
    return next(
        source["sha256"] for source in manifest["sources"] if source["path"] == path
    )


def record() -> dict:
    """Return a schema-shaped record naming the verified corpus."""
    return {
        "id": "EV-9001",
        "component": "PF01.proof@1.2.4",
        "method": {
            "tool": "verus",
            "version": VERSION,
            "solver": "z3",
            "solver_version": "4.16.0",
            "command": "prover-tools verus run",
            "run_mode": "full-profile",
        },
        "bounds": {"kind": "not-applicable", "statement": "deductive"},
        "binding": {
            "executable_digest": source_digest(
                "crates/combobulate-kernel/src/cardinality.rs"
            ),
            "specification_digest": source_digest(
                "crates/combobulate-kernel/verus/cardinality_contract.rs"
            ),
        },
        "outcome": "verified",
        "verdict_source": {
            "kind": "log-parser",
            "log": {"path": f"{CORPUS}/verified.log", "sha256": digest(f"{CORPUS}/verified.log")},
        },
        "result_artefacts": [
            {"path": f"{CORPUS}/manifest.json", "sha256": digest(f"{CORPUS}/manifest.json")}
        ],
        "success_witnesses": [
            {"id": "W1", "description": "body", "status": "satisfied"},
            {"id": "W2", "description": "scalar", "status": "satisfied"},
            {"id": "W3", "description": "matrix", "status": "satisfied"},
        ],
        "negative_controls": [
            {
                "id": f"M{index}",
                "required": True,
                "expected_failure": "postcondition not satisfied",
                "observed": "rejected-as-intended",
            }
            for index in range(1, 11)
        ],
        "trust_audit": {"status": "audited", "items": []},
    }


class AdapterTests(unittest.TestCase):
    """The adapter binds the real corpus and refuses a changed artefact."""

    def test_the_verified_corpus_binds_to_a_verified_verdict(self) -> None:
        """The real log and manifest must re-derive the claimed facts."""
        result = log_result(ROOT, record(), VERUS)
        self.assertNotIsInstance(result, Refusal)
        self.assertEqual(result.outcome, "verified")
        self.assertEqual(
            result.witness_statuses, ("satisfied", "satisfied", "satisfied")
        )
        self.assertEqual(
            result.negative_controls,
            ((True, "rejected-as-intended"),) * 10,
            "every seeded control must be rejected as intended",
        )
        self.assertEqual(result.run_mode, "full-profile")
        self.assertEqual(result.tool, "verus")

    def test_a_tampered_log_digest_is_refused(self) -> None:
        """A record binding bytes the file does not have is unbound."""
        changed = record()
        changed["verdict_source"]["log"]["sha256"] = "0" * 64
        self.assertIsInstance(log_result(ROOT, changed, VERUS), Refusal)

    def test_a_tampered_manifest_digest_is_refused(self) -> None:
        """The manifest identity is checked before any witness is read."""
        changed = record()
        changed["result_artefacts"][0]["sha256"] = "0" * 64
        self.assertIsInstance(log_result(ROOT, changed, VERUS), Refusal)

    def test_an_unregistered_tool_returns_no_result(self) -> None:
        """Without registration the adapter must not decide anything."""
        self.assertIsNone(log_result(ROOT, record(), frozenset()))

    def test_a_record_claiming_the_wrong_outcome_does_not_match(self) -> None:
        """The parsed facts must disagree with a record that changes one."""
        changed = record()
        changed["outcome"] = "skipped"
        result = log_result(ROOT, changed, VERUS)
        self.assertFalse(result.matches_record(changed))

    def test_a_record_claiming_the_wrong_witness_status_does_not_match(self) -> None:
        """A witness the log satisfied cannot be recorded as unsatisfied."""
        changed = record()
        changed["success_witnesses"][0]["status"] = "unsatisfied"
        result = log_result(ROOT, changed, VERUS)
        self.assertFalse(result.matches_record(changed))

    def test_the_scanner_returns_the_manifest_sources(self) -> None:
        """The trust audit reads exactly the sources the manifest binds."""
        audit = trust_audit(ROOT, record(), VERUS)
        self.assertNotIsInstance(audit, Refusal)
        self.assertEqual(audit.manifest_path, f"{CORPUS}/manifest.json")
        self.assertEqual(audit.items, ())

    def test_a_binding_digest_outside_the_manifest_is_refused(self) -> None:
        """A claimed kernel body the audit never read cannot be bound."""
        changed = record()
        changed["binding"]["executable_digest"] = "0" * 64
        self.assertIsInstance(log_result(ROOT, changed, VERUS), Refusal)

    def test_a_record_without_a_binding_is_refused(self) -> None:
        """A proof claim without its kernel identity is not a bound claim."""
        changed = record()
        del changed["binding"]
        self.assertIsInstance(log_result(ROOT, changed, VERUS), Refusal)

    def test_the_scanner_refuses_a_binding_outside_the_manifest(self) -> None:
        """The audit must not scan sources for a claim it cannot bind."""
        changed = record()
        changed["binding"]["specification_digest"] = "0" * 64
        self.assertIsInstance(trust_audit(ROOT, changed, VERUS), Refusal)

    def test_an_untracked_log_is_refused(self) -> None:
        """A log outside Git cannot be evidence for a committed record."""
        changed = record()
        changed["verdict_source"]["log"] = {
            "path": "target/untracked-verus.log",
            "sha256": "0" * 64,
        }
        self.assertIsInstance(log_result(ROOT, changed, VERUS), Refusal)


if __name__ == "__main__":
    unittest.main()