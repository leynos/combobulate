"""Audit a repository tree for trusted items, resolving what the lexer cannot (VO-9, VO-10).

:mod:`docs_validation.trust_audit.matcher` decides what one source file
contains. This module supplies the two things a single file does not have: a
repository root, which turns a ``mod`` declaration into a real target, and a set
of files, which turns one scan into an audit.

Two policies live here rather than in the matcher, because both need that root:

- A module target outside the repository is refused. Following it would audit a
  file the repository does not own, and skipping it would silently exclude code
  that *is* compiled into the crate.
- The walk follows ``mod`` declarations rather than sweeping every ``.rs`` file
  in a directory. A file no ``mod`` names is not compiled, so scanning it would
  report items in dead code as though they were part of the proof.

The output shape is ``spec/proof-evidence.schema.json``'s ``trust_audit.items``:
one object per item with ``item``, ``location``, and ``covered_by``. The
scanner cannot know which assumption covers an item — that is the record
author's claim — so it reports ``covered_by`` as null and the gate compares the
result with the record.
"""
from __future__ import annotations

from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from .lexer import TrustAuditError
from .manifest import (
    is_procedural_macro_crate,
    is_procedural_macro_crate_text,
    owning_manifest,
    tracked_manifests,
)
from .matcher import ModuleReference, ScanResult, TrustItem, scan

class UnresolvedModule(TrustAuditError):
    """A module declaration no file satisfies yet; the walk retries, then refuses."""

from .paths import (
    MODULE_FILE_CANDIDATES,
    ROOT_MODULE_STEMS,
    RUST_SUFFIX,
    _inside,
    _path_candidates,
    _search_candidates,
    native_relative,
    native_separators,
    resolve_repository_path,
)


@dataclass(frozen=True, slots=True)
class AuditedFile:
    """One scanned file, with the repository-relative path its items belong to."""

    path: str
    items: tuple[TrustItem, ...]


def audit_tree(root: Path, drivers: Iterable[str]) -> tuple[AuditedFile, ...]:
    """Audit every Rust source reachable from the given entry points.

    Parameters
    ----------
    root
        Repository root; every scanned file must resolve inside it.
    drivers
        Repository-relative Rust files to start from, typically each crate's
        ``lib.rs``, ``main.rs``, and integration-test roots.

    Returns
    -------
    tuple[AuditedFile, ...]
        One entry per scanned file that contains at least one item, in path
        order so an audit is stable across platforms and runs.

    Raises
    ------
    TrustAuditError
        If a driver is missing, a module target leaves the repository or does
        not exist, or a file cannot be scanned.

    Examples
    --------
    audit_tree(root, ['src/lib.rs']) returns every item in the crate's module
    tree, not only the ones written in ``src/lib.rs``.
    """
    return _walk(root, drivers, None)


def audit_bound_tree(root: Path, sources: Mapping[str, bytes]) -> tuple[AuditedFile, ...]:
    """Audit a bound source set, refusing a walk that leaves it.

    :func:`audit_tree` reads every file it visits from the working tree. That is
    right for a developer auditing a checkout, but wrong for the evidence gate:
    the manifest binds each listed source to a digest, and a walk that re-read a
    child module the manifest never named would audit bytes nobody checked. A
    local edit to that child would then change the item multiset a record is
    matched against, so uncommitted code could satisfy a committed claim.

    Handing the walk the bytes its caller already verified makes the audited
    text and the verified text the same bytes. A module declared by a bound file
    but itself unbound is refused rather than read, because reading it is
    exactly the escape this entry point exists to stop.

    Parameters
    ----------
    root
        Repository root; every source path must be repository-relative.
    sources
        Repository-relative path mapped to the exact bytes the caller verified.

    Returns
    -------
    tuple[AuditedFile, ...]
        One entry per bound file that contains at least one item, in path order.

    Raises
    ------
    TrustAuditError
        If a module target is unbound, a source is not UTF-8, or a path escapes
        the root.

    Examples
    --------
    ``{'src/lib.rs': b'fn f() { kani::assume(true); }'}`` audits that text. A
    ``lib.rs`` declaring ``mod child;`` with no ``src/child.rs`` entry is
    refused rather than read from disk.
    """
    return _walk(root, sources, sources)


def _walk(root: Path, drivers: Iterable[str],
          bound: Mapping[str, bytes] | None) -> tuple[AuditedFile, ...]:
    """Scan a module tree, reading verified bytes instead of the working tree when bound.

    ``bound`` of None is the unconstrained walk over a checkout. A mapping is
    the bound walk: every file visited must appear in it.

    A file's children are resolved under the *inclusion context* it was reached
    with: a file loaded through ``#[path]`` owns its directory's children, while
    the same bytes loaded by a bare ``mod`` own a directory named after the
    module. One file can be reached under both, and each context can compile a
    different child, so the walk expands every ``(path, context)`` pair rather
    than assuming one context per path.
    """
    # One index query per walk: every file is asked the same question, and a
    # shell-out per source would be paid for every module in the tree.
    tracked = None if bound is None else tracked_manifests(root)
    scanned: dict[str, tuple[TrustItem, ...]] = {}
    expanded: set[tuple[str, bool]] = set()
    # The contexts a real `mod` declaration reached. A driver is only a seed:
    # a manifest names a file whether or not the compiler loads it as a root,
    # so a failure there is not necessarily a compile error.
    reached_by_mod: set[tuple[str, bool]] = set()
    failures: dict[tuple[str, bool], str] = {}
    # A seed is canonicalised to the one repository key equivalent spellings
    # share: ``src/lib.rs`` and ``./src/lib.rs`` name the same file, and keying
    # ``scanned`` by the raw spelling would report that file twice. Containment
    # is validated first, so a symlink or escape is refused rather than
    # collapsed into a real path.
    pending = [
        (_canonical_driver(root, driver), False)
        for driver in drivers
    ]
    pending = list(dict.fromkeys(pending))
    while pending:
        relative, sibling = pending.pop()
        key = (relative, sibling)
        if key in expanded:
            continue
        if relative not in scanned:
            result = _scan_source(root, relative, bound, tracked)
            scanned[relative] = result.items
            modules = result.modules
        else:
            modules = scan(_source_text(root, relative, bound)).modules
        expanded.add(key)
        targets, unresolved = _module_targets(root, relative, modules, sibling=sibling)
        if unresolved is None:
            failures.pop(key, None)
        else:
            failures[key] = unresolved
        reached_by_mod.update(targets)
        pending.extend(targets)
    if failures:
        # A driver is only a seed: the manifest may name a file the compiler
        # loads through `#[path]` rather than as a root. A failure is fatal
        # when a real `mod` declaration reached that context, or when no
        # reachable context resolved the file at all. A declaration that
        # resolves still contributes its targets, so a later unresolved one
        # never discards code the compiler compiles.
        settled = {
            path for path, sibling in reached_by_mod if (path, sibling) not in failures
        }
        fatal = [
            reason
            for (path, sibling), reason in failures.items()
            if (path, sibling) in reached_by_mod or path not in settled
        ]
        if fatal:
            raise TrustAuditError(fatal[0])
    return tuple(AuditedFile(path, scanned[path])
                 for path in sorted(scanned) if scanned[path])


def items_of(files: Iterable[AuditedFile]) -> tuple[Mapping[str, str | None], ...]:
    """Render items in the schema's ``trust_audit.items`` shape.

    Parameters
    ----------
    files
        Audited files, as returned by :func:`audit_tree`.

    Returns
    -------
    tuple[Mapping[str, str | None], ...]
        One ``{'item', 'location', 'covered_by'}`` object per item, with the
        location written as ``path:line:column``.

    Examples
    --------
    items_of([AuditedFile('src/lib.rs', (TrustItem('assume', 3, 5),))]) yields
    ``{'item': 'assume', 'location': 'src/lib.rs:3:5', 'covered_by': None}``.
    """
    return tuple({'item': item.item, 'location': f'{file.path}:{item.line}:{item.column}',
                  'covered_by': None}
                 for file in files for item in file.items)


def _canonical_driver(root: Path, driver: str) -> str:
    """Return the repository key a driver names, after validating containment.

    ``resolve_repository_path`` walks the components in order and refuses a
    symlink or an escape, so a caller's spelling cannot borrow the root's
    prefix or alias a real file through a link. Only after that check is the
    spelling normalized: ``native_separators`` folds a Windows separator, and
    ``normpath`` collapses ``.`` and ``..`` so two spellings of one file share
    one key. A POSIX backslash is left alone, because there it is part of the
    name rather than a separator.
    """
    resolve_repository_path(root, driver)
    return native_relative(driver)


def scan_tree(root: Path, relative: str, procedural_macro: bool = False) -> ScanResult:
    """Scan one repository-relative file, failing closed if it is absent.

    Parameters
    ----------
    root
        Repository root; ``relative`` resolves beneath it and may not escape.
    relative
        Repository-relative path to a Rust source.
    procedural_macro
        Scan literals too, for a crate that expands them into code.

    Returns
    -------
    ScanResult
        The file's items and any module files it compiles.

    Raises
    ------
    TrustAuditError
        If the path is absolute, escapes the root, or cannot be read.

    Examples
    --------
    scan_tree(root, 'src/lib.rs') reads ``root/src/lib.rs`` and reports what it
    contains; scan_tree(root, '../../etc/passwd') is refused.
    """
    path = resolve_repository_path(root, relative)
    try:
        text = path.read_text(encoding='utf-8')
    except (OSError, UnicodeDecodeError) as error:
        raise TrustAuditError(f'{relative} cannot be read: {error}') from error
    return scan(text, procedural_macro=procedural_macro)


def _is_procedural(root: Path, relative: str, bound: Mapping[str, bytes] | None,
                   tracked: frozenset[str] | None) -> bool:
    """Report whether the crate owning ``relative`` is a proc-macro crate.

    The decision belongs to :mod:`~docs_validation.trust_audit.manifest`, which
    takes ownership from the manifests that exist for *this* audit rather than
    from the working tree: a nested manifest deleted from disk still owns its
    sources, and letting it disappear would hand them to the workspace root,
    whose ordinary-crate answer would silently switch literal scanning off.

    A source no crate compiles carries data, not code, so it is not procedural.
    A bound walk that cannot establish ownership refuses instead, because the
    two answers — "no crate" and "an unbound crate" — are indistinguishable
    from verified bytes alone.
    """
    ownership = owning_manifest(root, relative, bound, tracked)
    if ownership is None:
        return False
    if ownership.bound is not None:
        try:
            return is_procedural_macro_crate_text(ownership.bound.decode('utf-8'))
        except UnicodeDecodeError as error:
            raise TrustAuditError(f'{ownership.path} cannot be read: {error}') from error
    return is_procedural_macro_crate(root / ownership.path)


def _scan_source(root: Path, relative: str, bound: Mapping[str, bytes] | None,
                 tracked: frozenset[str] | None) -> ScanResult:
    """Scan one source, from the verified bytes when a bound set is supplied."""
    # Containment is checked on every path, bound or not: a caller's map is
    # data, and an absolute or escaping key would otherwise be scanned.
    resolve_repository_path(root, relative)
    if bound is None:
        return scan_tree(root, relative, _is_procedural(root, relative, None, None))
    if relative not in bound:
        raise TrustAuditError(
            f'{relative} is compiled by a bound source but is not itself bound to a digest')
    try:
        text = bound[relative].decode('utf-8')
    except UnicodeDecodeError as error:
        raise TrustAuditError(f'{relative} cannot be read: {error}') from error
    return scan(text, procedural_macro=_is_procedural(root, relative, bound, tracked))


def _source_text(root: Path, relative: str,
                 bound: Mapping[str, bytes] | None) -> str:
    """Return a source's text from the verified bytes, or from the checkout."""
    if bound is None:
        return (root / relative).read_text(encoding='utf-8')
    try:
        return bound[relative].decode('utf-8')
    except (KeyError, UnicodeDecodeError) as error:
        raise TrustAuditError(f'{relative} cannot be read: {error}') from error


def _module_targets(root: Path, relative: str,
                    modules: Iterable[ModuleReference],
                    sibling: bool = False) -> tuple[tuple[tuple[str, bool], ...], str | None]:
    """Resolve every module declaration a file makes to a repository path.

    A ``#[path]`` target is relative to the naming file, as Rust resolves it;
    otherwise the module is searched for beside the file and in its own
    directory. A file loaded through ``#[path]`` owns its directory's children,
    so ``sibling`` tells the search to look beside it. A module that resolves
    to no file is a structural failure: the crate would not compile, and the
    audit would report a clean scan of code it never read.
    """
    targets: list[tuple[str, bool]] = []
    unresolved: str | None = None
    for module in modules:
        candidates = (_path_candidates(relative, module, sibling)
                      if module.path is not None
                      else _search_candidates(relative, module, sibling))
        # Containment is checked before existence so an escaping `#[path]` is
        # refused for what it is. Reporting only that the file is absent would
        # invite someone to create it outside the repository and call the audit
        # satisfied.
        if not all(_inside(root, candidate) for candidate in candidates):
            raise TrustAuditError(
                f'{relative}:{module.line}:{module.column} declares module {module.name!r}, '
                f'which resolves outside the repository: {list(candidates)}'
            )
        selected = next((candidate for candidate in candidates if (root / candidate).is_file()), None)
        if selected is None:
            # The declarations resolved so far are still real: rustc reaches
            # them before it fails here, so they are returned with the reason.
            unresolved = unresolved or (
                f'{relative}:{module.line}:{module.column} declares module {module.name!r}, '
                f'which resolves to none of {list(candidates)}'
            )
            continue
        # A `#[path]` target may use `..` (`verus/cardinality.rs` including
        # `../src/cardinality.rs`), and a bound source is keyed by its
        # repository path, so the resolved spelling is normalized rather than
        # compared literally. The containment check above already ran on the
        # unnormalized candidate, so an escaping path was refused for what it
        # is before this line.
        targets.append((native_relative(selected), module.path is not None))
    return tuple(dict.fromkeys(targets)), unresolved
