"""Require the Kani mutation body to be derived from the shipped one.

The fixture's authority comes from the derivation, not from a hand copy. These
tests read the real shipped body, delete the same pass the control deletes, and
require the result to keep everything else. A changed shipped body whose scan
markers disappear fails here rather than leaving the control testing stale
code, and a live Kani run remains separate evidence.
"""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

SOURCE = SCRIPTS.parent / "crates/combobulate-kernel/src/cardinality.rs"


def mutation():
    """Load the derivation script by path, as the uv script it is."""
    spec = importlib.util.spec_from_file_location(
        "kani_mutation", SCRIPTS / "kani_mutation.py"
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules["kani_mutation"] = module
    spec.loader.exec_module(module)
    return module


class DerivationTests(unittest.TestCase):
    """The mutation is the shipped body with exactly one pass removed."""

    def test_the_shipped_body_is_the_whole_function(self) -> None:
        """The extraction must start at the signature and end at its brace."""
        source = SOURCE.read_text(encoding="utf-8")
        body = mutation().shipped_body(source)
        self.assertTrue(
            body.startswith("pub const fn checked_cardinality_within("),
            "the body must start at the shipped signature",
        )
        self.assertTrue(body.endswith("}"), "the body must end at its closing brace")
        self.assertIn(
            "acc.checked_mul(extents[index])",
            body,
            "the product pass must be part of the extracted body",
        )

    def test_the_mutation_deletes_only_the_zero_scan(self) -> None:
        """The generated body must keep the product pass and rename the function."""
        source = SOURCE.read_text(encoding="utf-8")
        derived = mutation().mutated_body(source)
        self.assertTrue(
            derived.startswith("pub const fn mutated_cardinality_within("),
            "the derived body must be renamed rather than shadow the shipped one",
        )
        self.assertIn(
            "pub const fn mutated_cardinality(\n    extents: &[usize],",
            derived,
            "the derived body must expose the one-argument convenience call",
        )
        self.assertNotIn(
            "let mut scan", derived, "the zero scan must be the deleted pass"
        )
        self.assertNotIn("// Pass 1:", derived, "the first pass must be removed")
        self.assertIn("// Pass 2:", derived, "the product pass must survive")
        self.assertIn(
            "acc.checked_mul(extents[index])",
            derived,
            "the product multiplication must survive the derivation",
        )
        self.assertIn(
            "if acc > limit", derived, "the limit comparison must survive"
        )

    def test_a_source_without_the_scan_markers_is_refused(self) -> None:
        """A changed body must fail the derivation rather than drift silently."""
        source = "pub const fn checked_cardinality_within() { Ok(1) }\n"
        with self.assertRaisesRegex(ValueError, "zero-scan pass"):
            mutation().mutated_body(source)

    def test_the_committed_body_matches_the_derivation(self) -> None:
        """A shipped-body edit must be accompanied by a regenerated control."""
        mutation_module = mutation()
        committed = (
            SCRIPTS.parent
            / "tools/verifier-fixtures/kani-mutation/src/cardinality_mutated.rs"
        ).read_text(encoding="utf-8")
        expected = (
            mutation_module.HEADER
            + mutation_module.mutated_body(SOURCE.read_text(encoding="utf-8"))
            + "\n"
        )
        self.assertEqual(
            committed,
            expected,
            "the committed mutation must equal a fresh derivation; run "
            "scripts/kani_mutation.py to regenerate it",
        )

    def test_the_derived_harness_is_the_shipped_one(self) -> None:
        """The fixture must run the shipped harness, not a handwritten one."""
        subject = (
            SCRIPTS.parent / "tools/verifier-fixtures/kani-kernel/src/lib.rs"
        ).read_text(encoding="utf-8")
        derived = mutation().mutated_harness(subject)
        self.assertIn(
            "#[kani::proof]", derived, "the derived harness must remain a proof"
        )
        self.assertIn(
            "#[kani::unwind(4)]", derived, "the shipped unwinding bound must survive"
        )
        self.assertNotIn(
            "checked_cardinality(", derived, "the harness must call the mutation"
        )
        self.assertEqual(
            derived.count("mutated_cardinality("),
            4,
            "all four shipped witness calls must be rewritten",
        )
        committed = (
            SCRIPTS.parent
            / "tools/verifier-fixtures/kani-mutation/src/overflow_witnesses.rs"
        ).read_text(encoding="utf-8")
        self.assertEqual(
            committed,
            mutation().HARNESS_HEADER + derived + "\n",
            "the committed harness must equal a fresh derivation",
        )

    def test_a_source_without_a_closing_brace_is_refused(self) -> None:
        """A truncated extraction must not return a partial body."""
        source = "pub const fn checked_cardinality_within() {\n"
        with self.assertRaisesRegex(ValueError, "closing brace"):
            mutation().shipped_body(source)


if __name__ == "__main__":
    unittest.main()