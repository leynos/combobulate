"""Require identity closure evidence to refuse a changed bound source.

The record's ``source_revision`` names the commit the proof ran at. Closure is
protected by content binding: every manifest source is re-read from the
Git-tracked checkout and its digest compared with the manifest, so a later
commit that changes a producer source refuses the record and reopens the
component, while a test-only commit leaves the proof bound.
"""

from __future__ import annotations

import datetime
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from docs_validation.evidence_binding import (
    Refusal,
    checked_inputs,
    log_result,
)
from docs_validation.evidence_gate import (
    Admission,
    AdmissionContext,
    Level,
    admit_evidence,
)
from docs_validation.evidence_records import closure_evidence
from docs_validation.roadmap_status import component_failure
from git_fixtures import run_git

ROOT = Path(__file__).resolve().parents[2]
IDENTITY_MANIFEST = ROOT / "tools/verifier-fixtures/identity-consumer/verus/manifest.json"
IDENTITY_RECORD = ROOT / "spec/evidence/EV-0003.json"
IDENTITY_BINDINGS = ROOT / "spec/evidence-bindings.json"
IDENTITY_PARSERS = frozenset({"verus"})
IDENTITY_COMPONENT = {
    "id": "PF12.proof@1.2.5",
    "method": "proof",
    "task": "1.2.5",
    "accepts": ["proof"],
    "evidence_source": "record",
    "evidence": [],
}


class BoundSourceClosureTests(unittest.TestCase):
    """Require identity closure evidence to refuse a changed bound source."""

    def setUp(self) -> None:
        """Copy the manifest-bound identity evidence into a scratch checkout."""
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        document = json.loads(IDENTITY_MANIFEST.read_text(encoding="utf-8"))
        bound = [source["path"] for source in document["sources"]]
        bound.append(document["positive"]["path"])
        bound.extend(control["log"]["path"] for control in document["controls"])
        bound.append("tools/verifier-fixtures/identity-consumer/verus/manifest.json")
        self.test_file = "crates/combobulate-identity/tests/collection_identity/cases.rs"
        for relative in (*bound, self.test_file):
            destination = self.root / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / relative, destination)
        run_git(self.root, "init", "-q")
        self._commit("Create identity binding fixture")

    def _commit(self, message: str) -> None:
        """Commit the current scratch checkout state."""
        run_git(self.root, "add", "-A")
        run_git(self.root, "commit", "-q", "-m", message)

    def _record(self) -> dict:
        """Return the identity evidence record parsed from the repository."""
        return json.loads(IDENTITY_RECORD.read_text(encoding="utf-8"))

    def _admission(self) -> tuple[dict, Admission]:
        """Admit the committed identity record through its real binding seam."""
        record = self._record()
        logs, audits = checked_inputs(self.root, [record], IDENTITY_PARSERS).pair()
        context = AdmissionContext(
            exceptions={},
            bindings=json.loads(IDENTITY_BINDINGS.read_text(encoding="utf-8")),
            as_of=datetime.date(2026, 12, 24),
            log_parsers=IDENTITY_PARSERS,
            verified_log_results=logs,
            verified_trust_audits=audits,
        )
        return record, admit_evidence(record, context)

    def _closure_failure(self, record: dict, admission: Admission) -> str | None:
        """Return why the PF12 component is unsatisfied, or None when satisfied."""
        facts = closure_evidence(record, admission)
        component_id = str(IDENTITY_COMPONENT["id"])
        return component_failure(
            IDENTITY_COMPONENT, (), {component_id: [facts]}, "current-head"
        )

    def test_unchanged_checkout_admits_the_identity_proof(self) -> None:
        """The committed bound sources satisfy the PF12 proof component."""
        record, admission = self._admission()
        self.assertEqual(
            (admission.level, admission.reasons),
            (Level.PROOF, ()),
            "the bound identity evidence must reach proof admission",
        )
        self.assertIsNone(
            self._closure_failure(record, admission),
            "the current binding must satisfy the PF12 component",
        )

    def test_a_changed_producer_source_refuses_the_evidence_and_reopens_closure(self) -> None:
        """Any later change to a manifest source must stop closure accepting the proof."""
        source = self.root / "crates/combobulate-identity/src/i64_vector.rs"
        source.write_text(
            source.read_text(encoding="utf-8") + "\n// later edit\n", encoding="utf-8"
        )
        self._commit("Change a bound producer source")
        record = self._record()
        refused = log_result(self.root, record, IDENTITY_PARSERS)
        self.assertIsInstance(
            refused,
            Refusal,
            "a changed manifest source must refuse the Verus binding",
        )
        self.assertIn(
            "i64_vector.rs",
            str(refused),
            "the refusal must name the changed producer source",
        )
        _, admission = self._admission()
        self.assertEqual(
            admission.level,
            Level.REJECTED,
            "a changed bound source must reject the proof record",
        )
        self.assertIn(
            "verdict-self-reported",
            admission.reasons,
            "an unbound verdict must fall back to self-reported",
        )
        self.assertIn(
            "trust-unaudited",
            admission.reasons,
            "an unbound audit must fall back to unaudited",
        )
        failure = self._closure_failure(record, admission)
        self.assertIsNotNone(
            failure, "changing a bound source must reopen the PF12 component"
        )
        self.assertIn(
            "PF12.proof@1.2.5",
            failure or "",
            "the closure failure must name the reopened component",
        )

    def test_a_test_only_change_keeps_the_proof_bound(self) -> None:
        """A change outside the manifest sources must not invalidate the proof."""
        target = self.root / self.test_file
        target.write_text(
            target.read_text(encoding="utf-8") + "\n// test-only edit\n", encoding="utf-8"
        )
        self._commit("Change an unbound test file")
        _, admission = self._admission()
        self.assertEqual(
            (admission.level, admission.reasons),
            (Level.PROOF, ()),
            "an unbound test change must leave the proof admitted",
        )


if __name__ == "__main__":
    unittest.main()
