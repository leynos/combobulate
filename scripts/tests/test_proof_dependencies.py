"""Require the proof-dependency allowlist to reject every forbidden edge.

The rule is ADR-0010 step 5: the ``kani`` crate is admitted in proof subjects
only, never in the kernel, and the shipped facade must not carry a verifier
either. The pure decision is tested over constructed edges; the composed check
is run against the real manifests, where ``cargo metadata --no-deps`` reports
the declared edges without compiling anything.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from docs_validation.context import ValidationContext  # noqa: E402
from docs_validation.proof_dependencies import (  # noqa: E402
    Dependency,
    _json_document,
    check_proof_dependencies,
    problems,
)

ROOT = SCRIPTS.parent


class ProblemsTests(unittest.TestCase):
    """The pure decision over one set of edges."""

    def test_a_dependency_free_kernel_is_allowed(self) -> None:
        """The kernel declares no dependency, so there is nothing to refuse."""
        self.assertEqual(problems([], ("combobulate-kernel",), []), [])

    def test_a_kernel_verifier_edge_is_refused(self) -> None:
        """The kernel may not carry the verifier into its closure."""
        found = problems([Dependency("kani", "normal")], ("combobulate-kernel",), [])
        self.assertIn("the kernel depends on 'kani' (normal)", found)

    def test_every_forbidden_facade_edge_is_refused(self) -> None:
        """The shipped facade must not depend on any verifier.

        Each forbidden name is exercised, so shrinking ``FORBIDDEN`` to one
        entry would leave this case passing while the facade silently admitted
        the others.
        """
        for name in ("kani", "verus", "vstd", "z3"):
            with self.subTest(dependency=name):
                found = problems([], ("combobulate-kernel",), [Dependency(name, "dev")])
                self.assertIn(
                    f"the facade depends on {name!r} (dev)",
                    found,
                    f"{name} must be refused in the facade's dependencies",
                )

    def test_a_subject_outside_the_allowlist_is_refused(self) -> None:
        """A proof subject may depend on the kernel and nothing else."""
        found = problems([], ("combobulate-kernel", "polars"), [])
        self.assertTrue(
            any("outside its allowlist" in message for message in found),
            f"an unlisted subject dependency must be refused, got {found}",
        )

    def test_every_forbidden_name_is_recognised(self) -> None:
        """kani, verus, vstd and z3 are all refused at the kernel."""
        for name in ("kani", "verus", "vstd", "z3"):
            with self.subTest(dependency=name):
                self.assertTrue(
                    problems([Dependency(name, "normal")], (), []),
                    f"{name} must be refused in the kernel's closure",
                )


class MetadataDecodingTests(unittest.TestCase):
    """Cargo's warnings must not hide or fake the metadata document."""

    def test_a_leading_warning_does_not_hide_the_document(self) -> None:
        """The captured streams interleave, so the object is found, not assumed."""
        document = _json_document(
            'warning: unused manifest key\n{"packages": [{"name": "x"}]}', "Cargo.toml"
        )
        self.assertEqual(
            [package["name"] for package in document["packages"]],
            ["x"],
            "the document after a warning must be decoded in full",
        )

    def test_output_without_a_document_is_refused(self) -> None:
        """No document is a failed check, not an empty dependency set."""
        with self.assertRaisesRegex(AssertionError, "no JSON document"):
            _json_document("error: could not read manifest", "Cargo.toml")


class ComposedCheckTests(unittest.TestCase):
    """The real manifests satisfy the allowlist."""

    def test_the_repository_passes_the_check(self) -> None:
        """The kernel, facade and subject manifests must all be inside the list."""
        context = ValidationContext(ROOT)
        check_proof_dependencies(context)
        result = next(
            row for row in context.results if row["check"] == "proof-dependencies"
        )
        self.assertEqual(result["status"], "pass")


if __name__ == "__main__":
    unittest.main()