"""Resolve the repository paths a module declaration names.

The audit reads only files inside the repository and keys them by their
repository path. Rust resolves a ``#[path]`` through the filesystem, following
symlinks before collapsing ``..``; collapsing lexically first can select a
different file, so the walk here checks each component for a symlink in the
order Rust visits them.
"""

from __future__ import annotations

import os
import posixpath
from collections.abc import Iterable
from pathlib import Path, PurePosixPath

from .lexer import TrustAuditError
from .matcher import InlineModule, ModuleReference

RUST_SUFFIX = '.rs'
# The file a bare `mod x;` resolves to inside a `src/`-style module.
MODULE_FILE_CANDIDATES = ('{directory}/{name}{suffix}', '{directory}/{name}/mod{suffix}')
# The stems that own their directory's children directly rather than a
# subdirectory named after themselves.
ROOT_MODULE_STEMS = frozenset({'lib', 'main', 'mod'})


def native_separators(value: str) -> str:
    """Fold the host's path separator to ``/`` without rewriting components.

    A backslash is an ordinary POSIX filename character, so folding it there
    would rename a real file; on a host where it is the separator, folding
    keeps one spelling for a module target. ``..`` and ``.`` are deliberately
    left in place: the caller walks components in order so a symlink before
    ``..`` is refused rather than normalized away.
    """
    if os.name == "nt":
        return value.replace("\\", "/")
    return value


def native_relative(value: str) -> str:
    """Fold the host's separator, then normalize the result for keying.

    Keys name the one file the compiler loads, so a parent-relative target is
    collapsed after the separators are folded. Containment must use
    :func:`native_separators` instead, which preserves ``..``.
    """
    return posixpath.normpath(native_separators(value))


def resolve_repository_path(root: Path, relative: str) -> Path:
    """Resolve a repository-relative path, refusing anything outside the root.

    Containment is checked on the resolved path, so ``a/../../b`` cannot borrow
    the root's prefix to escape it.

    Parameters
    ----------
    root
        Repository root.
    relative
        Repository-relative path.

    Returns
    -------
    Path
        The resolved absolute path.

    Raises
    ------
    TrustAuditError
        If ``relative`` is absolute or resolves outside ``root``.

    Examples
    --------
    resolve_repository_path(root, 'src/lib.rs') returns root/src/lib.rs;
    resolve_repository_path(root, '../elsewhere.rs') is refused.
    """
    normalized = native_separators(relative)
    if PurePosixPath(normalized).is_absolute():
        raise TrustAuditError(f'{relative} is absolute; the audit reads only repository files')
    root_resolved = root.resolve()
    current = root_resolved
    for part in PurePosixPath(normalized).parts:
        if part in ('', '.'):
            continue
        if part == '..':
            # Collapse only after the components already walked, so a symlink
            # before the `..` is refused rather than normalized away. Rust
            # resolves the symlink first; collapsing it here would make the
            # audit select a different file.
            current = current.parent
            continue
        candidate = current / part
        if candidate.is_symlink():
            raise TrustAuditError(
                f'{relative} passes through the symlink {part!r}; the audit reads sources by repository path'
            )
        current = candidate
    if current != root_resolved and root_resolved not in current.parents:
        raise TrustAuditError(f'{relative} resolves outside the repository')
    return current


def _inside(root: Path, relative: str) -> bool:
    """Report whether a repository-relative path stays beneath ``root``."""
    try:
        resolve_repository_path(root, relative)
    except TrustAuditError:
        return False
    return True


def _path_candidates(relative: str, module: ModuleReference,
                     sibling: bool = False) -> tuple[str, ...]:
    """Return the single path a ``#[path]`` attribute names.

    At file scope the target is relative to the declaring file's own directory —
    ``src/a/b.rs`` writing ``#[path = "foo.rs"]`` means ``src/a/foo.rs``, not
    ``src/a/b/foo.rs`` — so :func:`_module_directory` plays no part.

    Inside ``mod inline { … }`` the target is relative to that inline module's
    directory: the mod-rs file's directory plus the inline names, preceded by
    the file's own module directory when it is not a mod-rs file. That is
    exactly :func:`_module_directory` followed by the enclosing chain, the rule
    :func:`_search_candidates` already applies to a bare ``mod name;`` — with
    each inline module's own ``#[path]`` substituted for its name.

    Ignoring the chain is not a refusal a caller can notice: the declaration
    resolves to some file either way, so where the shallow path exists as a
    decoy the audit reports a clean scan of code the crate never compiles while
    the real module goes unread.
    """
    if not module.enclosing:
        return ((PurePosixPath(relative).parent / str(module.path)).as_posix(),)
    directory = _enclosing_directory(relative, module.enclosing, sibling)
    return ((directory / str(module.path)).as_posix(),)


def _search_candidates(relative: str, module: ModuleReference,
                      sibling: bool = False) -> tuple[str, ...]:
    """Return the paths Rust searches for a bare ``mod name;``.

    The directory is not simply the declaring file's own. Two rules apply.

    The file's own contribution: Rust puts a child of a *non-root* module in a
    directory named after that module, so ``src/lib.rs`` declaring ``mod foo;``
    searches ``src/foo.rs`` while ``src/foo.rs`` declaring ``mod bar;`` searches
    ``src/foo/bar.rs``. Reading the declaring file's own directory for the
    second case would find an unrelated ``src/bar.rs`` — a decoy, or a sibling
    module of another name — and audit it as though it were compiled into the
    module that declared it.

    The inline modules' contribution: a ``mod x;`` written inside
    ``mod nested { … }`` is looked for under ``nested/``, because the inline
    module is a module in its own right. An inline module carrying
    ``#[path = "…"]`` contributes that value instead of its name, because the
    attribute replaces the directory component: a bare ``mod x;`` inside
    ``#[path = "thread_files"] mod thread { … }`` compiles
    ``thread_files/x.rs``, not ``thread/x.rs``. Both rules compose, and the
    inline chain comes after the file's own directory so the nearer scope is
    tried first.
    """
    directory = _enclosing_directory(relative, module.enclosing, sibling).as_posix()
    return tuple(template.format(directory=directory, name=module.name, suffix=RUST_SUFFIX)
                 for template in MODULE_FILE_CANDIDATES)


def _enclosing_directory(relative: str, enclosing: Iterable[InlineModule],
                         sibling: bool = False) -> PurePosixPath:
    """Return the directory an inline chain contributes beneath the declaring file.

    Each entry contributes one component: the inline module's own ``#[path]``
    value when it has one, otherwise its name. Rust's rule is that the attribute
    *replaces* the directory the inline module would have occupied, which is why
    the value is substituted rather than appended — appending would search
    ``thread/thread_files/x.rs`` for a file the crate loads from
    ``thread_files/x.rs``. A ``#[path]`` with more than one component is applied
    as written, matching Rust, which treats the value as a relative path.
    """
    components: list[str] = [_module_directory(relative, sibling)]
    for inline in enclosing:
        components.extend(PurePosixPath(inline.path).parts if inline.path is not None
                          else (inline.name,))
    return PurePosixPath(*components)


def _module_directory(relative: str, sibling: bool = False) -> str:
    """Return the directory Rust searches for a module declared in ``relative``.

    A crate root (``lib.rs`` or ``main.rs``, and an ``mod.rs``) owns its
    directory's children directly. Any other file is a module whose children
    live in a directory named after it, so ``src/foo.rs`` contributes
    ``src/foo`` and ``src/foo/bar.rs`` contributes ``src/foo/bar``.

    A file loaded through ``#[path]`` is different: rustc gives it the
    ownership of the directory that contains it, so its children are its
    siblings. ``sibling`` carries that fact; ignoring it would search
    ``verus/driver/trusted.rs`` for a child of ``verus/driver.rs`` that the
    compiler loads from ``verus/trusted.rs``.
    """
    path = PurePosixPath(relative)
    if sibling:
        return path.parent.as_posix()
    stem = path.stem
    if stem in ROOT_MODULE_STEMS:
        return path.parent.as_posix()
    return (path.parent / stem).as_posix()
