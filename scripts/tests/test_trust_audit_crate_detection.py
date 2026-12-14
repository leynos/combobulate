"""Detect the crate that owns a source and the audit's fail-closed discovery.

The nearest `Cargo.toml` decides whether a source is procedural, and a bound
audit refuses when it cannot establish ownership. These cases sit apart from
the module-resolution cases in `test_trust_audit_module_resolution`.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from git_fixtures import run_git

from docs_validation.trust_audit import (
    TrustAuditError,
    audit_bound_tree,
    audit_tree,
    is_procedural_macro_crate,
    items_of,
    scan,
)


class ProceduralMacroCrateDetection(unittest.TestCase):
    """Choose literal scanning from the manifest that owns each source file.

    A proc-macro crate's string literals become the tokens its macro emits, so a
    trust word spelled inside one is code the crate really expands. Every other
    crate's literals are just data. The choice is therefore a correctness
    boundary: detecting it wrongly in the quiet direction under-reports trust
    for the one kind of crate that can synthesize it, and detecting it wrongly
    in the loud direction reports data as code.

    The owning manifest is the nearest ``Cargo.toml`` above the file, not simply
    the root's, because the audit runs over a workspace whose members each carry
    their own.
    """

    def setUp(self):
        """Create a workspace with a proc-macro member beside an ordinary one."""
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        self._write('Cargo.toml', '[workspace]\nmembers = ["macros", "ordinary"]\n')
        self._write('macros/Cargo.toml', '[lib]\nproc-macro = true\n')
        self._write('ordinary/Cargo.toml', '[package]\nname = "ordinary"\n')
        self._write('macros/src/lib.rs', 'let s = r#"kani::assume"#;')
        self._write('ordinary/src/lib.rs', 'let s = r#"kani::assume"#;')

    def tearDown(self):
        """Remove the scratch workspace."""
        self._directory.cleanup()

    def _write(self, relative: str, text: str) -> None:
        """Write one scratch file, creating its directory."""
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding='utf-8')

    def test_a_proc_macro_member_has_its_literals_scanned(self):
        """Report the literal's content for the member that expands literals."""
        self.assertEqual([item.item for item in audit_tree(self.root, ['macros/src/lib.rs'])[0].items],
                         ['assume'],
                         'a proc-macro crate literal must be scanned for trust vocabulary')

    def test_an_ordinary_member_does_not_have_its_literals_scanned(self):
        """Leave the ordinary member's literal alone, since it is data."""
        self.assertEqual([(entry.path, [item.item for item in entry.items])
                          for entry in audit_tree(self.root, ['ordinary/src/lib.rs'])],
                         [],
                         'an ordinary crate literal is data and must not be reported as code')

    def test_the_nearest_manifest_decides_not_the_workspace_root(self):
        """Require each member's own manifest to be found.

        Both drivers sit under the same root manifest, which declares no
        proc-macro target. A lookup that stopped at the root would give every
        member the same answer and silently lose the macros crate's items.
        """
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_tree(self.root,
                                            ['macros/src/lib.rs', 'ordinary/src/lib.rs'])}
        self.assertEqual(reported, {'macros/src/lib.rs': ['assume']},
                         'the owning manifest must be selected per source file')

    def test_a_manifest_without_the_directive_is_not_procedural(self):
        """Require the negative case, which a ``not in`` test would invert."""
        self.assertFalse(is_procedural_macro_crate(self.root / 'ordinary/Cargo.toml'),
                         'a manifest with no proc-macro target is an ordinary crate')

    def test_an_unreadable_manifest_is_not_procedural(self):
        """Refuse to guess proc-macro mode when the manifest cannot be read.

        The alternative — reporting True — would scan an ordinary crate's data
        as code, which is the loud direction and produces false trust items.
        """
        self.assertFalse(is_procedural_macro_crate(self.root / 'absent/Cargo.toml'),
                         'a missing manifest must not be read as a proc-macro crate')

    def test_the_directive_is_recognised_however_it_is_spaced(self):
        """Require TOML's spacing freedom to reach the same answer.

        TOML does not fix the whitespace around ``=``, so ``proc-macro=true``
        and ``proc-macro   =   true`` declare exactly the same crate as the
        spaced form. Matching the directive as text would audit the first two
        as ordinary libraries and silently stop scanning their literals, which
        are the tokens their macros emit.
        """
        for directive in ('proc-macro = true', 'proc-macro=true',
                          'proc-macro   =   true', 'proc-macro\t=\ttrue'):
            with self.subTest(directive=directive):
                manifest = self.root / 'spaced/Cargo.toml'
                manifest.parent.mkdir(parents=True, exist_ok=True)
                manifest.write_text(f'[lib]\n{directive}\n', encoding='utf-8')
                self.assertTrue(is_procedural_macro_crate(manifest),
                                f'{directive!r} must be read as the directive')

    def test_a_commented_out_directive_is_not_procedural(self):
        """Require a commented directive to be ignored.

        A manifest may keep the line as a comment while the crate is ordinary.
        Reading it as a declaration would scan an ordinary crate's data as code
        and invent trust items the author never wrote.
        """
        manifest = self.root / 'commented/Cargo.toml'
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text('[lib]\n# proc-macro = true\n', encoding='utf-8')
        self.assertFalse(is_procedural_macro_crate(manifest),
                         'a commented-out directive must not make a crate procedural')

    def test_a_directive_carrying_a_comment_is_procedural(self):
        """Require a trailing comment not to hide the declaration.

        TOML lets an author explain a key on its own line. A reader that
        matched the declaration as text would reject it, audit a real proc-macro
        crate as an ordinary library, and leave the literals its macros emit
        unscanned.
        """
        manifest = self.root / 'explained/Cargo.toml'
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text('[lib]\nproc-macro = true  # emits the harness\n', encoding='utf-8')
        self.assertTrue(is_procedural_macro_crate(manifest),
                        'a trailing comment must not hide the directive')

    def test_a_dotted_directive_is_procedural(self):
        """Require the dotted spelling TOML defines for the same table.

        ``lib.proc-macro = true`` before any table header declares exactly the
        crate that ``[lib]`` followed by ``proc-macro = true`` declares, so the
        two must reach the same answer.
        """
        manifest = self.root / 'dotted/Cargo.toml'
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text('lib.proc-macro = true\n', encoding='utf-8')
        self.assertTrue(is_procedural_macro_crate(manifest),
                        'the dotted spelling of the directive must be read')

    def test_a_directive_under_another_table_is_not_procedural(self):
        """Require the key to be read from ``[lib]``, not from anywhere in the document.

        ``proc-macro`` is only meaningful under ``[lib]``. A reader that scanned
        the parsed document for the key would call a crate procedural because a
        dev-dependency or a feature happened to be named the same.
        """
        manifest = self.root / 'elsewhere/Cargo.toml'
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text('[features]\nproc-macro = true\n', encoding='utf-8')
        self.assertFalse(is_procedural_macro_crate(manifest),
                         'only the [lib] table may declare a proc-macro target')

    def test_a_non_boolean_directive_is_not_procedural(self):
        """Require the value to be the boolean ``true``, not merely present.

        TOML permits a quoted string where a boolean belongs. That manifest is
        invalid for Cargo, and the audit must not read it as a declaration; the
        loud direction reports a literal as data rather than inventing trust.
        """
        manifest = self.root / 'quoted/Cargo.toml'
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text('[lib]\nproc-macro = "true"\n', encoding='utf-8')
        self.assertFalse(is_procedural_macro_crate(manifest),
                         'a quoted value is not the boolean the directive needs')

    def test_an_unparsable_manifest_is_not_procedural(self):
        """Refuse to guess proc-macro mode when the manifest is not valid TOML.

        The audit reads manifests it did not write. Text that merely contains
        the directive is not a manifest Cargo would accept, and reading it as
        one would scan an unknown crate's data as code.
        """
        manifest = self.root / 'broken/Cargo.toml'
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text('[lib\nproc-macro = true\n', encoding='utf-8')
        self.assertFalse(is_procedural_macro_crate(manifest),
                         'a manifest that cannot be parsed must not select proc-macro mode')


if __name__ == '__main__':
    unittest.main()
