"""Key an audited driver by the one file it names, not its spelling (VO-9, VO-10).

A manifest may spell the same file more than one way, for example
``src/lib.rs`` and ``./src/lib.rs``. The walk keys ``scanned`` by the driver's
repository path, so a raw spelling would report the file twice and duplicate
its items against a record that names them once. These cases exercise that
canonicalisation on a real filesystem, beside the ownership cases in
``test_trust_audit_path_ownership``.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from git_fixtures import run_git

from docs_validation.trust_audit import audit_bound_tree, audit_tree


class DriverKeyTests(unittest.TestCase):
    """Equivalent spellings of one driver share one key."""

    def test_equivalent_seed_spellings_scan_the_file_once(self) -> None:
        """``src/lib.rs`` and ``./src/lib.rs`` name one file, not two.

        Keying the scan by the caller's spelling would report the same items
        twice, and duplicated items would be matched against a record that
        names them once.
        """
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "src").mkdir()
            (root / "src" / "lib.rs").write_text(
                "fn f() { kani::assume(a); }\n", encoding="utf-8"
            )
            audited = audit_tree(root, ["src/lib.rs", "./src/lib.rs"])
        self.assertEqual(
            [(entry.path, [item.item for item in entry.items]) for entry in audited],
            [("src/lib.rs", ["assume"])],
            "equivalent spellings of one driver must yield one entry",
        )

    def test_a_bound_key_still_binds_the_canonical_path(self) -> None:
        """The bound walk keys the file by the path its digest is stored under."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            # The bound walk asks Git which manifests it tracks, so the fixture
            # must be a repository even though nothing is committed.
            run_git(root, "init", "-q")
            (root / "src").mkdir()
            (root / "src" / "lib.rs").write_text(
                "fn f() { kani::assume(a); }\n", encoding="utf-8"
            )
            sources = {"src/lib.rs": (root / "src" / "lib.rs").read_bytes()}
            audited = audit_bound_tree(root, sources)
        self.assertEqual(
            [entry.path for entry in audited],
            ["src/lib.rs"],
            "a bound seed must resolve to the path its bytes are bound under",
        )


if __name__ == "__main__":
    unittest.main()
