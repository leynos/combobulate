"""Refuse command-layer paths, symlinks and unreadable sources by name.

The path resolver must bind Rust's filesystem order, not a lexical collapse: a
symlink before `..` selects a different file. These tests exercise the refusal
messages and the ordinary parent-relative path, separately from the lexer
survivors in :mod:`test_trust_audit_lexer_survivors`.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from docs_validation.trust_audit import TrustAuditError
from docs_validation.trust_audit.command import (
    is_procedural_macro_crate,
    resolve_repository_path,
    scan_tree,
)


class CommandRefusals(unittest.TestCase):
    """Require the command layer's encoding and refusal paths to carry their reason."""

    def test_a_proc_macro_manifest_is_recognised(self):
        """Require the directive test to read the manifest it is given."""
        with tempfile.TemporaryDirectory() as directory:
            manifest = Path(directory) / 'Cargo.toml'
            manifest.write_text('[lib]\nproc-macro = true\n')
            self.assertTrue(is_procedural_macro_crate(manifest),
                            'a manifest declaring proc-macro must be recognised')

    def test_an_ordinary_manifest_is_not_a_proc_macro_crate(self):
        """Require the negative case, so the directive test is not vacuous."""
        with tempfile.TemporaryDirectory() as directory:
            manifest = Path(directory) / 'Cargo.toml'
            manifest.write_text('[lib]\nname = "x"\n')
            self.assertFalse(is_procedural_macro_crate(manifest),
                             'an ordinary manifest must not claim proc-macro')

    def test_an_absolute_path_is_refused_by_name(self):
        """Require the refusal to name the path, so a reader knows what to fix."""
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(TrustAuditError) as raised:
                resolve_repository_path(Path(directory), '/etc/passwd')
            self.assertIn('/etc/passwd', str(raised.exception),
                          'an absolute path refusal must name the path')

    def test_an_escaping_path_is_refused_by_name(self):
        """Require the refusal to name the path, not to raise a bare error."""
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(TrustAuditError) as raised:
                resolve_repository_path(Path(directory), '../../x.rs')
            self.assertIn('../../x.rs', str(raised.exception),
                          'an escaping path refusal must name the path')

    def test_a_symlinked_source_is_refused_by_name(self):
        """One file reached under two names would be scanned under both."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'real.rs').write_text('fn real() {}\n')
            (root / 'linked.rs').symlink_to(root / 'real.rs')
            with self.assertRaises(TrustAuditError) as raised:
                resolve_repository_path(root, 'linked.rs')
            self.assertIn('linked.rs', str(raised.exception),
                          'a symlink refusal must name the path')

    def test_a_symlink_before_a_dot_segment_is_refused(self):
        """Rust resolves the symlink before `..`; collapsing first would differ."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'src' / 'nested').mkdir(parents=True)
            (root / 'src' / 'body.rs').write_text('fn body() {}\n')
            (root / 'src' / 'nested' / 'alias').symlink_to(root / 'src' / 'nested')
            with self.assertRaises(TrustAuditError) as raised:
                resolve_repository_path(root, 'src/nested/alias/../body.rs')
            self.assertIn('alias', str(raised.exception),
                          'the refusal must name the symlink component')

    def test_a_dot_segment_inside_the_root_is_accepted(self):
        """Lexical normalisation must not turn a harmless path into a refusal."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'src').mkdir()
            (root / 'src' / 'lib.rs').write_text('fn lib_fn() {}\n')
            self.assertEqual(
                resolve_repository_path(root, 'src/../src/lib.rs'),
                (root / 'src' / 'lib.rs').resolve(),
                'a path that stays inside the root must resolve normally',
            )

    def test_an_unreadable_file_is_refused_by_name(self):
        """Require the read failure to name the file, since that is what to check."""
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(TrustAuditError) as raised:
                scan_tree(Path(directory), 'missing.rs')
            self.assertIn('missing.rs', str(raised.exception),
                          'a missing file refusal must name the file')


if __name__ == '__main__':
    unittest.main()
