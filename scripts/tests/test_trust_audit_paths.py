"""Prove a parent-relative ``#[path]`` target normalises to its repository path.

The bound-source map is keyed by repository path, so the walk must normalise
the resolved spelling before asking whether the included file was bound. Verus
roots include ``../src/<kernel>.rs`` by ``#[path]``; comparing the literal
spelling would refuse a manifest that bound the file correctly.
"""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


class ParentPathNormalisationTests(unittest.TestCase):
    """A `#[path]` target written with `..` resolves to its repository path.

    The bound-source map is keyed by repository path, so the walk must
    normalise the resolved spelling before asking whether the included file was
    bound. Verus roots include `../src/<kernel>.rs` by `#[path]`; comparing the
    literal spelling would refuse a manifest that bound the file correctly.
    """

    def test_a_parent_path_target_is_normalised(self) -> None:
        """`verus/root.rs` including `../src/body.rs` names `src/body.rs`."""
        from docs_validation.trust_audit.command import _module_targets
        from docs_validation.trust_audit.matcher import ModuleReference

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'verus').mkdir()
            (root / 'src').mkdir()
            (root / 'src/body.rs').write_text('// body\n', encoding='utf-8')
            reference = ModuleReference(
                name='body', path='../src/body.rs', line=1, column=1
            )

            targets = _module_targets(root, 'verus/root.rs', [reference])

        self.assertEqual(
            targets,
            ((('src/body.rs', True),), None),
            'a parent-relative #[path] target must normalise to its repository path',
        )


if __name__ == '__main__':
    unittest.main()