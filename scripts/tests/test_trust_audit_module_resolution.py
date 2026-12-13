"""Resolve the module tree the trust audit walks (VO-9, VO-10).

A module reached through `#[path]`, `mod.rs` or an inline module must be found
and keyed by the repository path the compiler selects. These cases exercise
that resolution separately from the crate-manifest and bound-audit cases in
`test_trust_audit_crates`.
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


class ModuleResolution(unittest.TestCase):
    """Follow ``mod`` declarations rather than sweeping directories.

    A file no ``mod`` names is not compiled, so reporting its items would
    describe code that is not in the proof. The converse matters too: a module
    reached through ``#[path]`` or ``mod.rs`` must still be found, or its trust
    would be invisible.
    """

    def setUp(self):
        """Create a scratch crate whose modules use every resolution form."""
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        self._write('src/lib.rs', 'mod plain;\nmod nested;\n'
                                  '#[path = "elsewhere.rs"] pub(crate) mod renamed;\n')
        self._write('src/plain.rs', 'fn f() { kani::assume(x); }')
        self._write('src/nested/mod.rs', 'mod inner;\n')
        self._write('src/nested/inner.rs', 'fn g() { kani::stub(a, b); }')
        self._write('src/elsewhere.rs', 'fn h() { kani::should_panic(); }')
        self._write('src/orphan.rs', 'fn i() { kani::assume(y); }')

    def tearDown(self):
        """Remove the scratch crate."""
        self._directory.cleanup()

    def _write(self, relative: str, text: str) -> None:
        """Write one scratch source, creating its directory."""
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding='utf-8')

    def test_reachable_modules_are_audited_and_orphans_are_not(self):
        """Audit each reachable module and leave the unreachable file alone."""
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_tree(self.root, ['src/lib.rs'])}
        self.assertEqual(
            reported,
            {
                'src/plain.rs': ['assume'],
                'src/nested/inner.rs': ['stub'],
                'src/elsewhere.rs': ['should_panic'],
            },
            'only modules a declaration reaches, and that contain an item, may be reported',
        )

    def test_items_carry_file_line_and_column(self):
        """Render each item with the location the schema compares."""
        self.assertIn(
            {'item': 'assume', 'location': 'src/plain.rs:1:16', 'covered_by': None},
            items_of(audit_tree(self.root, ['src/lib.rs'])),
            'the audit must render the schema location form',
        )

    def test_a_module_target_must_exist(self):
        """Refuse a declaration whose file is absent rather than skipping it."""
        self._write('src/lib.rs', 'mod missing;\n')
        with self.assertRaises(TrustAuditError) as raised:
            audit_tree(self.root, ['src/lib.rs'])
        self.assertIn('missing', str(raised.exception),
                      'the refusal must name the module that cannot be resolved')

    def test_an_absolute_path_is_refused(self):
        """Refuse a driver outside the root the audit was given."""
        with self.assertRaises(TrustAuditError):
            audit_tree(self.root, [str(self.root / 'src/lib.rs')])

    def test_a_path_attribute_escaping_the_root_is_refused(self):
        """Refuse a ``#[path]`` that resolves outside the repository."""
        self._write('src/lib.rs', '#[path = "../../elsewhere.rs"] mod escaped;\n')
        with self.assertRaises(TrustAuditError) as raised:
            audit_tree(self.root, ['src/lib.rs'])
        self.assertIn('outside', str(raised.exception),
                      'the refusal must say the target leaves the repository')

    def test_an_inline_module_declaration_resolves_under_its_ancestor(self):
        """Resolve ``mod nested { mod trusted; }`` to ``src/nested/trusted.rs``.

        The inline module is itself a module, so its child lives one directory
        deeper than the declaring file. A decoy at ``src/trusted.rs`` is where
        the shallow reading lands: the audit then reports a clean scan of a
        file the crate never compiles, while the module carrying the trust
        call goes unread.
        """
        self._write('src/lib.rs', 'mod nested { mod trusted; }')
        self._write('src/nested/trusted.rs', 'fn g() { kani::assume(x); }')
        self._write('src/trusted.rs', 'fn h() {}')
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_tree(self.root, ['src/lib.rs'])}
        self.assertEqual(reported, {'src/nested/trusted.rs': ['assume']},
                         'an inline ancestor must direct the child to its own directory')

    def test_a_path_attribute_inside_an_inline_module_resolves_under_it(self):
        """Resolve ``mod nested { #[path = "…"] mod x; }`` beneath ``nested/``.

        Rust resolves a ``#[path]`` at file scope against the declaring file's
        own directory, but inside an inline module it resolves against that
        module's directory. Reading only the file's directory sends the audit to
        ``src/elsewhere.rs``, which this crate really does contain — as an
        unrelated module — so the misreading is not a refusal but a clean report
        of the wrong file, while the module that uses trust goes unread.
        """
        self._write('src/lib.rs', 'mod nested { #[path = "elsewhere.rs"] mod trusted; }')
        self._write('src/nested/elsewhere.rs', 'fn g() { kani::assume(x); }')
        self._write('src/elsewhere.rs', 'fn decoy() { kani::stub(a, b); }')
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_tree(self.root, ['src/lib.rs'])}
        self.assertEqual(reported, {'src/nested/elsewhere.rs': ['assume']},
                         'an inline ancestor must direct a #[path] target to its own directory')

    def test_a_path_attribute_in_a_nested_file_resolves_under_its_module_directory(self):
        """Compose both rules for a ``#[path]`` inside a non-mod-rs file.

        ``src/plain.rs`` is a module, so its children live beneath ``src/plain``
        before the inline names apply. Three shallower readings each land on a
        file this crate contains: the declaring file's directory with the inline
        names dropped, its directory plus the one inline name, and its directory
        plus the inline name while dropping the directory named after the file.
        Only the composed path is the file the crate compiles, and a decoy at
        each of the others is what makes picking one of them visible.
        """
        self._write('src/lib.rs', 'mod plain;')
        self._write('src/plain.rs', 'mod nested { #[path = "witness.rs"] mod trusted; }')
        self._write('src/plain/nested/witness.rs', 'fn g() { kani::assume(x); }')
        for decoy in ('src/witness.rs', 'src/plain/witness.rs', 'src/nested/witness.rs'):
            self._write(decoy, 'fn decoy() { kani::stub(a, b); }')
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_tree(self.root, ['src/lib.rs'])}
        self.assertEqual(reported, {'src/plain/nested/witness.rs': ['assume']},
                         'a non-mod-rs file must contribute its module directory before '
                         'the inline ancestors')

    def test_a_path_attribute_survives_a_later_attribute(self):
        """Require ``#[path]`` to be found wherever it sits in the attribute list.

        Rust attaches every attribute in the run to the declaration, so
        ``#[path = "…"] #[allow(…)] mod x;`` still compiles the named file.
        Losing the path does not refuse — the declaration falls back to the bare
        ``mod x;`` search — so the audit can read a different file from the one
        the crate compiles and report a clean scan of code outside the proof.
        """
        self._write('src/lib.rs', '#[path = "elsewhere.rs"]\n#[allow(dead_code)]\nmod renamed;\n')
        self.assertEqual([entry.path for entry in audit_tree(self.root, ['src/lib.rs'])],
                         ['src/elsewhere.rs'],
                         'a #[path] before another attribute must still name the target')

    def test_a_decoy_module_does_not_stand_in_for_a_path_target(self):
        """Require the path target to be read even when the bare name also resolves.

        Both files exist here, so a lost ``#[path]`` resolves successfully to the
        wrong one; the audit then reports no items for a crate that does use
        trust. Refusing to fall back is what makes the loss visible.
        """
        self._write('src/lib.rs', '#[path = "elsewhere.rs"]\n#[allow(dead_code)]\nmod renamed;\n')
        self._write('src/renamed.rs', 'fn decoy() {}\n')
        self.assertEqual([(entry.path, [item.item for item in entry.items])
                          for entry in audit_tree(self.root, ['src/lib.rs'])],
                         [('src/elsewhere.rs', ['should_panic'])],
                         'the audit must read the file the crate compiles, not the bare name')

    def test_an_inline_module_path_attribute_replaces_its_directory(self):
        """Resolve a bare ``mod x;`` against the enclosing module's own ``#[path]``.

        Rust substitutes the attribute value for the directory the inline module
        would have occupied, so ``#[path = "thread_files"] mod thread { mod
        local; }`` compiles ``thread_files/local.rs``. Searching ``thread/local.rs``
        finds a decoy when one exists and reports a clean scan of code the crate
        never compiles, while the real module goes unaudited.
        """
        self._write('src/lib.rs', '#[path = "thread_files"]\nmod thread {\n    mod local;\n}\n')
        self._write('src/thread_files/local.rs', 'fn g() { kani::assume(x); }')
        self._write('src/thread/local.rs', 'fn decoy() { kani::stub(a, b); }')
        self.assertEqual([(entry.path, [item.item for item in entry.items])
                          for entry in audit_tree(self.root, ['src/lib.rs'])],
                         [('src/thread_files/local.rs', ['assume'])],
                         'an inline module #[path] must replace its directory component')

    def test_an_inline_path_attribute_composes_with_a_non_root_file(self):
        """Compose the file's own module directory with an inline ``#[path]``.

        ``src/plain.rs`` declaring the annotated inline module is a non-mod-rs
        file, so its module directory comes first and the attribute follows:
        the compiled file is ``src/plain/thread_files/local.rs``. This is the
        same composition the existing decoy case pins for a bare inline name,
        applied one rule further out.
        """
        self._write('src/lib.rs', 'mod plain;')
        self._write('src/plain.rs', '#[path = "thread_files"]\nmod thread {\n    mod local;\n}\n')
        self._write('src/plain/thread_files/local.rs', 'fn g() { kani::assume(x); }')
        for decoy in ('src/thread_files/local.rs', 'src/plain/thread/local.rs',
                      'src/plain/local.rs'):
            self._write(decoy, 'fn decoy() { kani::stub(a, b); }')
        self.assertEqual([(entry.path, [item.item for item in entry.items])
                          for entry in audit_tree(self.root, ['src/lib.rs'])],
                         [('src/plain/thread_files/local.rs', ['assume'])],
                         'a non-mod-rs file must contribute its module directory before '
                         'the inline #[path] value')

    def test_a_path_attribute_inside_a_path_annotated_inline_module(self):
        """Let the innermost ``#[path]`` win, as Rust's own example does.

        The Reference's combined example is ``#[path = "thread_files"] mod
        thread { #[path = "tls.rs"] mod local_data; }``, which loads
        ``thread_files/tls.rs``. The inner attribute names a file relative to
        the outer module's directory rather than replacing it.
        """
        self._write('src/lib.rs', '#[path = "thread_files"]\nmod thread {\n'
                                  '    #[path = "tls.rs"]\n    mod local_data;\n}\n')
        self._write('src/thread_files/tls.rs', 'fn g() { kani::should_panic(); }')
        self._write('src/tls.rs', 'fn decoy() { kani::stub(a, b); }')
        self.assertEqual([(entry.path, [item.item for item in entry.items])
                          for entry in audit_tree(self.root, ['src/lib.rs'])],
                         [('src/thread_files/tls.rs', ['should_panic'])],
                         'an inner #[path] must resolve beneath the inline module directory')

    def test_driver_order_does_not_change_the_result(self):
        """Report the same audit whatever order the drivers arrive in."""
        forward = audit_tree(self.root, ['src/lib.rs', 'src/orphan.rs'])
        backward = audit_tree(self.root, ['src/orphan.rs', 'src/lib.rs'])
        self.assertEqual([entry.path for entry in forward], [entry.path for entry in backward],
                         'an audit must be stable across driver order')
        self.assertEqual([item.item for entry in forward for item in entry.items],
                         [item.item for entry in backward for item in entry.items],
                         'an audit must report the same items in the same order')


if __name__ == "__main__":
    unittest.main()
