"""Resolve a file reached through `#[path]` and the module it owns (VO-9, VO-10).

A file loaded through `#[path]` owns its directory's children, while the same
bytes loaded by a bare `mod` own a directory named after the module. These
cases exercise that ownership for both plain and bound walks, including files
reached under two contexts, separately from the general module resolution in
`test_trust_audit_module_resolution`.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from git_fixtures import run_git

from docs_validation.trust_audit import TrustAuditError, audit_bound_tree, audit_tree


class PathLoadedOwnership(unittest.TestCase):
    """A file loaded through `#[path]` owns its directory, not its stem."""

    def test_a_path_loaded_child_is_a_sibling(self):
        """Rust loads `mod trusted;` from the including file's directory."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "src").mkdir()
            (root / "verus").mkdir()
            (root / "src" / "main.rs").write_text(
                '#[path = "../verus/driver.rs"]\nmod driver;\n'
                'fn main() { let _ = driver::f(); }\n'
            )
            (root / "verus" / "driver.rs").write_text(
                '#[path = "../src/body.rs"]\npub mod shared;\n'
                'pub fn f() -> u32 { shared::g() }\n'
            )
            (root / "src" / "body.rs").write_text(
                'pub mod trusted;\npub fn g() -> u32 { trusted::h() }\n'
            )
            (root / "src" / "trusted.rs").write_text('pub fn h() -> u32 { 1 }\n')
            audited = audit_tree(root, ["src/main.rs"])
        self.assertEqual(
            [entry.path for entry in audited],
            [],
            "a clean tree reports no trust items, but every module must resolve",
        )

    def test_a_path_loaded_child_in_the_stem_directory_is_refused(self):
        """The audit must not follow a decoy beneath the including file's stem."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "src").mkdir()
            (root / "verus").mkdir()
            (root / "src" / "main.rs").write_text(
                '#[path = "../verus/driver.rs"]\nmod driver;\n'
                'fn main() { let _ = driver::f(); }\n'
            )
            (root / "verus" / "driver.rs").write_text(
                '#[path = "../src/body.rs"]\npub mod shared;\n'
                'pub fn f() -> u32 { shared::g() }\n'
            )
            (root / "src" / "body.rs").write_text(
                'pub mod trusted;\npub fn g() -> u32 { trusted::h() }\n'
            )
            (root / "src" / "body").mkdir()
            (root / "src" / "body" / "trusted.rs").write_text(
                'pub fn h() -> u32 { 1 }\n'
            )
            with self.assertRaises(TrustAuditError):
                audit_tree(root, ["src/main.rs"])

class TwoInclusionContexts(unittest.TestCase):
    """One file reached under two contexts compiles a different child in each."""

    def setUp(self):
        """Create a crate whose root reaches body.rs by a bare and a `#[path]` mod."""
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        run_git(self.root, "init", "-q")
        self._write("src/lib.rs", "mod body;\n#[path = \"body.rs\"]\nmod alias;\n")
        self._write("src/body.rs", "pub mod trusted;\n")
        self._write("src/trusted.rs", "pub fn h() { kani::assume(a); }\n")
        self._write("src/body/trusted.rs", "pub fn h() { kani::stub(b); }\n")

    def tearDown(self):
        """Remove the scratch crate."""
        self._directory.cleanup()

    def _write(self, relative: str, text: str) -> None:
        """Write one scratch source, creating its directory."""
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def test_both_contexts_are_expanded_in_either_order(self):
        """With the stem child bound, only the alias context can still refuse."""
        sources = {
            "src/lib.rs": (self.root / "src/lib.rs").read_bytes(),
            "src/body.rs": (self.root / "src/body.rs").read_bytes(),
            "src/body/trusted.rs": (self.root / "src/body/trusted.rs").read_bytes(),
        }
        for first in ("src/body.rs", "src/body/trusted.rs"):
            with self.subTest(first=first):
                ordered = dict(sorted(sources.items(), key=lambda item: item[0] != first))
                with self.assertRaises(TrustAuditError) as raised:
                    audit_bound_tree(self.root, ordered)
                self.assertIn(
                    "src/trusted.rs",
                    str(raised.exception),
                    "the alias compiles src/trusted.rs, which the bound set omits",
                )


class BoundPathLoadedOwnership(unittest.TestCase):
    """The bound walk reaches the same file whatever order its sources arrive."""

    def setUp(self):
        """Create a scratch crate with a `#[path]` parent and its child."""
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        run_git(self.root, "init", "-q")
        self._write("src/main.rs", '#[path = "../verus/driver.rs"]\nmod driver;\n'
                                   'fn main() { let _ = driver::f(); }\n')
        self._write("verus/driver.rs", '#[path = "../src/body.rs"]\npub mod shared;\n'
                                       'pub fn f() -> u32 { shared::g() }\n')
        self._write("src/body.rs", 'pub mod trusted;\npub fn g() -> u32 { trusted::h() }\n')
        self._write("src/trusted.rs", 'pub fn h() -> u32 { kani::assume(true); 1 }\n')
        self.sources = {
            "src/main.rs": (self.root / "src/main.rs").read_bytes(),
            "verus/driver.rs": (self.root / "verus/driver.rs").read_bytes(),
            "src/body.rs": (self.root / "src/body.rs").read_bytes(),
            "src/trusted.rs": (self.root / "src/trusted.rs").read_bytes(),
        }

    def tearDown(self):
        """Remove the scratch crate."""
        self._directory.cleanup()

    def _write(self, relative: str, text: str) -> None:
        """Write one scratch source, creating its directory."""
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def test_the_compiled_child_is_scanned_whatever_the_source_order(self):
        """A parent first or last, the sibling the compiler loads is audited."""
        for sources in (dict(self.sources), dict(reversed(list(self.sources.items())))):
            with self.subTest(first=next(iter(sources))):
                reported = {entry.path: [item.item for item in entry.items]
                            for entry in audit_bound_tree(self.root, sources)}
                self.assertEqual(
                    reported,
                    {"src/trusted.rs": ["assume"]},
                    "the compiled sibling must be audited exactly once",
                )

    def test_a_bound_decoy_does_not_replace_the_compiled_child(self):
        """A bound decoy is audited too, but it never stands in for the child."""
        self._write("src/body/trusted.rs", "fn decoy() { kani::stub(x); }\n")
        sources = dict(self.sources)
        sources["src/body/trusted.rs"] = (self.root / "src/body/trusted.rs").read_bytes()
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_bound_tree(self.root, sources)}
        self.assertEqual(
            reported,
            {"src/body/trusted.rs": ["stub"], "src/trusted.rs": ["assume"]},
            "the bound walk audits every bound source and still reads the compiled child",
        )

    def test_an_unbound_compiled_child_is_refused(self):
        """A bound decoy must not let an unbound compiled child go unread."""
        self._write("src/body/trusted.rs", "pub fn h() -> u32 { 1 }\n")
        sources = dict(self.sources)
        sources.pop("src/trusted.rs")
        sources["src/body/trusted.rs"] = (self.root / "src/body/trusted.rs").read_bytes()
        with self.assertRaises(TrustAuditError) as raised:
            audit_bound_tree(self.root, sources)
        self.assertIn(
            "src/trusted.rs",
            str(raised.exception),
            "the refusal must name the compiled child the bound set omits",
        )


class InlinePathOwnership(unittest.TestCase):
    """A `#[path]` inside an inline module honours the file's own context."""

    def test_an_inline_path_child_of_a_path_loaded_file_is_a_sibling(self):
        """rustc resolves it beside the file, not beneath a directory named for it."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "src").mkdir()
            (root / "verus").mkdir()
            (root / "src" / "main.rs").write_text(
                '#[path = "../verus/driver.rs"]\nmod driver;\n'
                'fn main() { driver::f(); }\n'
            )
            (root / "verus" / "driver.rs").write_text(
                '#[path = "../src/body.rs"]\npub mod shared;\n'
                'pub fn f() { shared::inside::trusted::h(); }\n'
            )
            (root / "src" / "body.rs").write_text(
                'pub mod inside { #[path = "trusted.rs"] pub mod trusted; }\n'
            )
            (root / "src" / "inside").mkdir()
            (root / "src" / "inside" / "trusted.rs").write_text(
                "pub fn h() { kani::assume(a); }\n"
            )
            (root / "src" / "body" / "inside").mkdir(parents=True)
            (root / "src" / "body" / "inside" / "trusted.rs").write_text("pub fn h() {}\n")
            reported = {
                entry.path: [item.item for item in entry.items]
                for entry in audit_tree(root, ["src/main.rs"])
            }
        self.assertEqual(
            reported,
            {"src/inside/trusted.rs": ["assume"]},
            "only the sibling the compiler loads is read",
        )

    def test_the_stem_decoy_cannot_satisfy_the_declaration(self):
        """A decoy beneath the file stem must not stand in for the sibling."""
        sources = {
            "src/main.rs": b'#[path = "../verus/driver.rs"]\nmod driver;\n',
            "verus/driver.rs": (
                '#[path = "../src/body.rs"]\npub mod shared;\n'
                'pub fn f() { shared::inside::trusted::h(); }\n'
            ).encode(),
            "src/body.rs": (
                'pub mod inside { #[path = "trusted.rs"] pub mod trusted; }\n'
            ).encode(),
            "src/body/inside/trusted.rs": b"pub fn h() {}\n",
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            run_git(root, "init", "-q")
            for relative, data in sources.items():
                target = root / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
            # The file rustc compiles exists on disk but is not bound; a bound
            # walk must refuse rather than read it, and must not let the bound
            # decoy under the stem stand in for it.
            (root / "src" / "inside").mkdir()
            (root / "src" / "inside" / "trusted.rs").write_text("pub fn h() {}\n")
            with self.assertRaises(TrustAuditError) as raised:
                audit_bound_tree(root, sources)
        self.assertIn(
            "src/inside/trusted.rs",
            str(raised.exception),
            "the refusal must name the compiled child the bound set omits",
        )


class UnresolvedDeclarationKeepsResolvedTargets(unittest.TestCase):
    """A later unresolved declaration must not discard a resolved one."""

    def test_the_compiled_child_survives_an_unresolved_sibling(self):
        """The bare context still yields src/body/trusted.rs; it is unbound."""
        sources = {
            "src/lib.rs": (
                'mod body;\n#[path = "body.rs"]\nmod alias;\n'
            ).encode(),
            "src/body.rs": (
                'pub mod trusted;\n#[cfg(any())]\npub mod absent;\n'
            ).encode(),
            "src/trusted.rs": b"pub fn h() {}\n",
            "src/absent.rs": b"pub fn a() {}\n",
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            run_git(root, "init", "-q")
            for relative, data in sources.items():
                target = root / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
            (root / "src" / "body").mkdir()
            (root / "src" / "body" / "trusted.rs").write_text("pub fn h() {}\n")
            with self.assertRaises(TrustAuditError) as raised:
                audit_bound_tree(root, sources)
        self.assertIn(
            "src/body/trusted.rs",
            str(raised.exception),
            "the compiled child of the bare context must not be dropped",
        )


class ReachableContextFailures(unittest.TestCase):
    """A failure under a real `mod` is fatal even when a seed context succeeds."""

    def test_a_bare_context_failure_is_not_suppressed(self):
        """`mod body;` cannot resolve absent.rs, so the audit must refuse."""
        sources = {
            "src/lib.rs": (
                'mod body;\n#[path = "body.rs"]\nmod alias;\n'
            ).encode(),
            "src/body.rs": b"pub mod absent;\n",
            "src/absent.rs": b"pub fn a() {}\n",
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            run_git(root, "init", "-q")
            for relative, data in sources.items():
                target = root / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
            (root / "src" / "body").mkdir()
            with self.assertRaises(TrustAuditError) as raised:
                audit_bound_tree(root, sources)
        self.assertIn(
            "src/body/absent.rs",
            str(raised.exception),
            "the reachable bare context must report its missing child",
        )


class DiscoveredTargetSeparators(unittest.TestCase):
    """A discovered target is folded with the host's separators, not blindly."""

    def test_a_posix_filename_keeps_its_backslash(self):
        """POSIX allows `\\` in a name, so it must not be rewritten."""
        import os

        from docs_validation.trust_audit.paths import native_relative

        if os.name == "nt":
            self.skipTest("POSIX filename rule")
        self.assertEqual(
            native_relative("src/odd\\name.rs"),
            "src/odd\\name.rs",
            "a literal backslash in a POSIX filename is part of the name",
        )

    def test_a_windows_style_target_is_folded_on_windows(self):
        """On Windows the same character is a separator and must be folded."""
        from unittest.mock import patch

        from docs_validation.trust_audit import paths

        with patch.object(paths.os, "name", "nt"):
            folded = paths.native_relative("src\\nested/child.rs")
        self.assertEqual(
            folded, "src/nested/child.rs",
            "a module target folds to one spelling the digest keys can compare",
        )


class SeedSpelling(unittest.TestCase):
    """Two bound names differing by `\\` are two files on POSIX."""

    def test_a_literal_backslash_seed_is_not_deduplicated_away(self):
        """The file the caller names must be scanned, not only its slash twin."""
        if os.name == "nt":
            self.skipTest("POSIX filename rule")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            run_git(root, "init", "-q")
            (root / "src").mkdir()
            (root / "src" / "odd\\name.rs").write_text(
                "fn f() { kani::assume(a); }\n", encoding="utf-8"
            )
            (root / "src" / "odd").mkdir()
            (root / "src" / "odd" / "name.rs").write_text("fn g() {}\n", encoding="utf-8")
            sources = {
                "src/odd\\name.rs": (root / "src" / "odd\\name.rs").read_bytes(),
                "src/odd/name.rs": (root / "src" / "odd" / "name.rs").read_bytes(),
            }
            reported = {
                entry.path: [item.item for item in entry.items]
                for entry in audit_bound_tree(root, sources)
            }
        self.assertEqual(
            reported,
            {"src/odd\\name.rs": ["assume"]},
            "the literal-backslash seed must be read as its own file",
        )


if __name__ == "__main__":
    unittest.main()
