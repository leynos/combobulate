"""Prove the audit follows the module tree and reads each crate's own manifest (VO-9, VO-10).

A trust audit is only as good as the set of files it reads. Following the
module graph matters in both directions: a file no ``mod`` names is not
compiled, so reporting its items would describe code that is not in the proof,
and a module reached through ``#[path]`` or ``mod.rs`` must still be found or
its trust would be invisible.

The manifest half is the same kind of boundary. A proc-macro crate's string
literals become the tokens its macro emits, so trust vocabulary spelled inside
one is code the crate really expands; every other crate's literals are data. The
owning manifest is the nearest ``Cargo.toml`` above the file, not simply the
root's, because the audit runs over a workspace whose members each carry their
own.

Examples
--------
>>> len(audit_tree(root, ['src/lib.rs'])) >= 0
True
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


def item_names(text: str, **options) -> tuple[str, ...]:
    """Return the item names one source reports, in source order."""
    return tuple(item.item for item in scan(text, **options).items)

class OpaqueMacros(unittest.TestCase):
    """Refuse expansion the scanner cannot read, rather than reporting a guess."""

    def test_include_is_refused(self):
        """Refuse ``include!`` because its target is not lexed."""
        with self.assertRaises(TrustAuditError) as raised:
            scan('include!("other.rs");')
        self.assertIn('generates code', str(raised.exception),
                      'the refusal must say why the source cannot be audited')

    def test_paste_is_refused(self):
        """Refuse ``paste!`` because its expansion is not lexed."""
        with self.assertRaises(TrustAuditError):
            scan('paste! { fn f() {} }')

    def test_ordinary_macro_is_not_refused(self):
        """Allow a macro whose arguments are already code in this file."""
        self.assertEqual(item_names('println!("{}", kani::assume(x));'), ('assume',),
                         'an ordinary macro keeps its arguments visible')


class ProceduralMacroCrates(unittest.TestCase):
    """Scan a proc-macro crate's literals, because they can become code."""

    def test_literal_content_is_reported_only_for_a_proc_macro_crate(self):
        """Report vocabulary inside a literal when the caller says it is code."""
        text = 'let body = "kani::assume(x);";'
        self.assertEqual(item_names(text), (),
                         'an ordinary crate must not report literal content')
        self.assertEqual(item_names(text, procedural_macro=True), ('assume',),
                         'a proc-macro crate must report its literal content')

    def test_literal_position_is_precise_enough_to_separate_two_items(self):
        """Report distinct columns for two uses inside one literal."""
        items = scan('let body = "kani::assume(a); kani::assume(b);"',
                     procedural_macro=True).items
        self.assertEqual([item.column for item in items], [19, 36],
                         'two literal uses must stay distinguishable by column')

    def test_literal_position_counts_newlines(self):
        """Report the line the use sits on.

        An escape is two characters, and the body is scanned as written, so a
        ``\\n`` stays on the line it was typed on rather than starting a new one.
        """
        items = scan('let body = "a\\nkani::assume(x);";', procedural_macro=True).items
        self.assertEqual([(item.line, item.column) for item in items], [(1, 22)],
                         'an escaped newline is two characters, so the position stays on line 1')


class ManifestDiscoveryFailsClosed(unittest.TestCase):
    """Require the manifest lookup to fail closed when no crate owns the file.

    A source with no owning manifest is not compiled by any crate, so its
    literals are data and must not be scanned for vocabulary. The lookup still
    has to name the file Cargo itself reads — exactly ``Cargo.toml`` — because a
    lookalike beside it is not a manifest Cargo would ever use, and treating one
    as the owner would scan a stranger's data as though it were code.
    """

    def setUp(self):
        """Create a tree whose root carries no manifest at all."""
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        (self.root / 'src').mkdir()
        (self.root / 'src/lib.rs').write_text('let s = r#"kani::assume"#;', encoding='utf-8')

    def tearDown(self):
        """Remove the scratch tree."""
        self._directory.cleanup()

    def test_a_file_no_manifest_owns_is_not_scanned_for_literals(self):
        """Report nothing, rather than guessing a crate's mode."""
        self.assertEqual(audit_tree(self.root, ['src/lib.rs']), (),
                         'a source with no owning manifest carries data, not code')

    def test_a_lookalike_manifest_does_not_become_the_owner(self):
        """Require the exact filename, not another spelling of it."""
        for name in ('cargo.toml', 'CARGO.TOML', 'XXCargo.tomlXX'):
            (self.root / name).write_text('[lib]\nproc-macro = true\n', encoding='utf-8')
        self.assertEqual(audit_tree(self.root, ['src/lib.rs']), (),
                         'only the manifest Cargo reads may select proc-macro mode')


class BoundAuditStopsAtTheVerifiedSet(unittest.TestCase):
    """Require the bound walk to read only the bytes its caller verified.

    The evidence gate binds each manifest source to a digest before auditing it.
    A walk that then opened the working tree would audit bytes nobody checked,
    so a local edit to a child module could change the item multiset a record is
    matched against. Refusing an unbound child is the same policy one level
    down: the walk may not leave the set it was handed.

    The scratch tree is a real Git repository because ownership is answered from
    the index as well as the working tree. A manifest deleted from disk still
    owns its sources, and only the index can say so; a directory Git cannot
    answer for is a refusal rather than a guess.
    """

    def setUp(self):
        """Create a scratch crate whose ``lib.rs`` compiles one child module."""
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        run_git(self.root, 'init', '-q')
        self._write('src/lib.rs', 'mod child;\n')
        self._write('src/child.rs', 'fn f() { kani::assume(x); }')

    def tearDown(self):
        """Remove the scratch crate."""
        self._directory.cleanup()

    def _write(self, relative: str, text: str) -> None:
        """Write one scratch source, creating its directory."""
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding='utf-8')

    def test_the_audited_text_is_the_verified_bytes_not_the_working_tree(self):
        """Audit the caller's bytes, so an edit on disk cannot reach the result."""
        bound = {'src/lib.rs': b'mod child;\n',
                 'src/child.rs': b'fn f() { kani::assume(x); }'}
        # The working tree now disagrees with the bound bytes. The audit must
        # report what the caller verified, not what the file has become.
        self._write('src/child.rs', 'fn f() { kani::stub(a, b); }')
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_bound_tree(self.root, bound)}
        self.assertEqual(reported, {'src/child.rs': ['assume']},
                         'the audit must read the verified bytes, not the edited file')

    def test_a_module_the_bound_set_does_not_name_is_refused(self):
        """Refuse an unbound child rather than reading it from disk.

        Reading it would put a file the manifest never bound into the item
        multiset, which is exactly the escape DL-16 exists to prevent.
        """
        bound = {'src/lib.rs': b'mod child;\n'}
        with self.assertRaises(TrustAuditError) as raised:
            audit_bound_tree(self.root, bound)
        self.assertIn('not itself bound to a digest', str(raised.exception),
                      'the refusal must say the module left the bound set')

    def test_a_bound_manifest_decides_proc_macro_mode_from_its_verified_bytes(self):
        """Take the scan mode from the manifest the caller verified, not from disk.

        A proc-macro crate's literals are code, so an edit that removed the
        directive from the working tree would stop literal scanning and hide a
        trust item inside a source the record did bind to a digest. The bound
        bytes say the crate expands literals, so the literal must still be read.
        """
        literal = 'let s = r#"kani::assume"#;'
        self._write('Cargo.toml', '[package]\nname = "ordinary"\n')
        self._write('src/lib.rs', literal)
        bound = {'Cargo.toml': b'[lib]\nproc-macro = true\n',
                 'src/lib.rs': literal.encode('utf-8')}
        reported = {entry.path: [item.item for item in entry.items]
                    for entry in audit_bound_tree(self.root, bound)}
        self.assertEqual(reported, {'src/lib.rs': ['assume']},
                         'the verified manifest must decide whether literals are code')

    def test_an_unbound_manifest_refuses_the_walk(self):
        """Refuse a source whose owning manifest the bound set omits.

        The manifest decides whether the source's literals are code, so neither
        reading it from disk nor guessing either way is honest. Naming the
        manifest is what points the author at the repair: bind it.
        """
        bound = {'src/lib.rs': b'mod child;\n',
                 'src/child.rs': b'fn f() { kani::assume(x); }'}
        self._write('Cargo.toml', '[package]\nname = "ordinary"\n')
        with self.assertRaises(TrustAuditError) as raised:
            audit_bound_tree(self.root, bound)
        message = str(raised.exception)
        self.assertIn('Cargo.toml is not bound to a digest', message,
                      'the refusal must name the unbound manifest')
        self.assertIn('cannot be verified', message,
                      'the refusal must say which decision it could not take')

    def test_a_source_with_no_owning_manifest_is_data_not_code(self):
        """Keep the honest False for a source no crate compiles.

        DL-17 treats an unqualified vocabulary word as code only when a file
        imports the vocabulary, so no crate owning the file means no macro can
        be expanding it. Refusing here would reject a bound set for a fact that
        has a true answer. Git is tracked here, because "no manifest exists" and
        "a manifest was not bound" are the same picture when Git cannot say
        which manifests the repository holds.
        """
        bound = {'src/lib.rs': b'mod child;\n',
                 'src/child.rs': b'let s = r#"kani::assume"#;'}
        self.assertEqual(audit_bound_tree(self.root, bound), (),
                         'a source no crate compiles carries data, not code')

    def test_a_removed_nested_manifest_does_not_promote_the_workspace_root(self):
        """Refuse rather than answer from a shallower crate the source never had.

        The failure CodeRabbit reported is one of *ownership*, not of reading
        bytes: a nested ``Cargo.toml`` deleted from disk left the search to find
        the workspace root, whose ordinary-crate answer switched literal
        scanning off for a source that is byte-for-byte bound to a digest. The
        trust item inside that literal then vanished from an audit that
        succeeded. Git still tracks the removed manifest, so the walk refuses
        and names the manifest the author has to deal with.

        The nested manifest is committed and then removed from the working tree
        without staging the deletion, which is exactly the state a half-finished
        refactor leaves behind.
        """
        nested = 'crates/macros/Cargo.toml'
        self._write('Cargo.toml', '[package]\nname = "root"\n')
        self._write(nested, '[lib]\nproc-macro = true\n')
        run_git(self.root, 'add', '-A')
        run_git(self.root, 'commit', '-q', '-m', 'Add the nested proc-macro crate')
        (self.root / nested).unlink()
        source = 'crates/macros/src/lib.rs'
        literal = 'let s = r#"kani::assume"#;'
        self._write(source, literal)
        bound = {'Cargo.toml': b'[package]\nname = "root"\n',
                 source: literal.encode('utf-8')}
        with self.assertRaises(TrustAuditError) as raised:
            audit_bound_tree(self.root, bound)
        message = str(raised.exception)
        self.assertIn(nested, message,
                      'the refusal must name the manifest that owns the source')
        self.assertIn('cannot be verified', message,
                      'the refusal must say which decision it could not take')

    def test_a_bound_walk_that_cannot_read_the_index_refuses(self):
        """Refuse when Git cannot report the manifests, rather than guessing.

        A walk outside a repository cannot tell "no crate owns this source" from
        "a manifest the record never bound". Those answer the literal-scanning
        question in opposite directions, and the unsound one is silent, so the
        audit stops and says so.
        """
        # A directory of its own rather than a subdirectory of the scratch
        # root: that root is a repository, and Git answers for everything under
        # it, so a subdirectory would prove nothing about an unreachable index.
        with tempfile.TemporaryDirectory() as directory:
            outside = Path(directory)
            (outside / 'src').mkdir()
            (outside / 'src/lib.rs').write_text('let s = r#"kani::assume"#;', encoding='utf-8')
            bound = {'src/lib.rs': b'let s = r#"kani::assume"#;'}
            with self.assertRaises(TrustAuditError) as raised:
                audit_bound_tree(outside, bound)
        self.assertIn('Git cannot report the manifests', str(raised.exception),
                      'the refusal must attribute the gap to Git, not to the source')

    def test_an_unreadable_index_refuses_before_a_bound_ancestor_answers(self):
        """Refuse even when a bound ancestor would end the walk before the gap.

        Ending the candidate walk early is not a different case from reaching
        its end: both conclude that a manifest is the owner, and both need the
        same fact — that no manifest sits nearer. When the index cannot say so,
        a removed nested manifest is invisible, and the bound workspace root is
        returned as though the nested crate had never existed. That answer
        switches literal scanning off for a proc-macro crate's sources while
        the audit reports success, which is the failure the index question
        exists to prevent. The refusal must name the source, not the ancestor.
        """
        with tempfile.TemporaryDirectory() as directory:
            outside = Path(directory)
            (outside / 'Cargo.toml').write_text('[package]\nname = "root"\n', encoding='utf-8')
            (outside / 'crates/macros/src').mkdir(parents=True)
            source = 'crates/macros/src/lib.rs'
            literal = 'let s = r#"kani::assume"#;'
            (outside / source).write_text(literal, encoding='utf-8')
            bound = {'Cargo.toml': b'[package]\nname = "root"\n',
                     source: literal.encode('utf-8')}
            with self.assertRaises(TrustAuditError) as raised:
                audit_bound_tree(outside, bound)
        message = str(raised.exception)
        self.assertIn('Git cannot report the manifests', message,
                      'the bound ancestor must not answer the ownership question alone')
        self.assertIn('cannot be verified', message,
                      'the refusal must say which decision it could not take')


if __name__ == '__main__':
    unittest.main()
