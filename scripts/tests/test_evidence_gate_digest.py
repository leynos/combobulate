"""Keep the admission digest fixture reproducible from the Python gate.

The Rust replay in ``tests/evidence_gate.rs`` reproduces the digest over every
abstract state. That only means something if the digest is derived from the
production gate rather than a second interpreter, so this test re-derives it
with ``scripts/evidence_gate_digest.py`` and requires the committed fixture to
match. A changed rule table, a changed gate, or a hand-edited digest fails here.
"""

from __future__ import annotations

import importlib.util
import json
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from docs_validation.evidence_gate import all_states, is_valid  # noqa: E402

FIXTURE = SCRIPTS / "tests/fixtures/evidence_gate_digest.json"
RULES = SCRIPTS / "tests/fixtures/evidence_gate_rules.json"


def emitter():
    """Load the digest emitter by path, as the uv script it is."""
    spec = importlib.util.spec_from_file_location(
        "evidence_gate_digest", SCRIPTS / "evidence_gate_digest.py"
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules["evidence_gate_digest"] = module
    spec.loader.exec_module(module)
    return module


class DigestFixtureTests(unittest.TestCase):
    """The committed fixture is the gate's own output."""

    def test_the_fixture_matches_a_fresh_derivation(self) -> None:
        """A stale digest must fail rather than certify another table."""
        committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
        derived = emitter().fixture()
        self.assertEqual(committed, derived, "run scripts/evidence_gate_digest.py --write")

    def test_the_domain_counts_are_the_pinned_totals(self) -> None:
        """The product has 345,600 states and 86,400 of them are valid."""
        self.assertEqual(sum(1 for _ in all_states()), 345_600)
        self.assertEqual(sum(1 for state in all_states() if is_valid(state)), 86_400)

    def test_write_and_check_are_mutually_exclusive(self) -> None:
        """A combined run must refuse before replacing the fixture."""
        with self.assertRaises(SystemExit):
            emitter().main(check=True, write=True)

    def test_the_fixture_binds_the_rule_table(self) -> None:
        """The fixture records the digest of the table it was derived from."""
        import hashlib

        committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
        self.assertEqual(
            committed["rules_sha256"],
            hashlib.sha256(RULES.read_bytes()).hexdigest(),
            "a changed rule table must move the fixture's rules digest",
        )


if __name__ == "__main__":
    unittest.main()
