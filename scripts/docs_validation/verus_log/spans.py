"""Bind a control's diagnostic to the clause and function it names.

A control's rejection must be the failure the manifest describes, not merely a
failure that happens to mention it. Two facts are read from the diagnostic
text: the source span the compiler's caret row underlines (which clause
failed), and the location the block points at (which function failed). Binding
both keeps a C2 failure with a C1 mention in a comment, or a C1 diagnostic in a
different function, from counting as the C1 control's rejection.

Everything here is a pure function over text; nothing reads a file or runs a
solver. The caller supplies the manifest's source text when it has it, so the
function-span rule can be applied rather than the weaker location rule.
"""

from __future__ import annotations

from collections.abc import Mapping

from . import syntax

# The declarations that end a top-level item's span.
_ITEM_PREFIXES = ("pub fn ", "fn ", "mod ", "impl ")


def location_within(
    block: str, function: str, sources: Mapping[str, str] | None
) -> bool:
    """Return whether a diagnostic's location is inside `function`'s span.

    Without ``sources`` only the presence of a location can be checked, which
    is the weaker rule the corpus-level tests use. With them, the location's
    line must fall after the function's declaration and before the next
    top-level item, so a diagnostic from another function cannot satisfy this
    control.
    """
    location = syntax.LOCATION.search(block)
    if location is None:
        return False
    if sources is None:
        return True
    match = syntax.SOURCE_POSITION.search(location.group(0))
    if match is None:
        return False
    path, line = match["path"], int(match["line"])
    text = sources.get(path)
    if text is None:
        return False
    return span_contains_function(text, function, line)


def span_contains_function(text: str, function: str, line: int) -> bool:
    """Return whether `line` falls inside the top-level `function` declaration.

    The declaration is found by its ``fn <name>(`` signature at the start of a
    line, which is how the mutants are written. The span ends at the next
    top-level ``fn``/``mod``/``impl`` or the end of the file, whichever is
    first, so a location in a sibling item is excluded.
    """
    lines = text.splitlines()
    start = next(
        (
            index
            for index, candidate in enumerate(lines, start=1)
            if _declares(candidate, function)
        ),
        None,
    )
    if start is None:
        return False
    end = next(
        (
            index
            for index, candidate in enumerate(lines[start:], start=start + 1)
            if candidate[:1] not in (" ", "\t", "}") and _is_top_level(candidate)
        ),
        len(lines) + 1,
    )
    return start <= line < end


def _declares(candidate: str, function: str) -> bool:
    """Return whether one line opens the top-level `function` declaration."""
    stripped = candidate.lstrip()
    if not stripped.startswith(("pub fn ", "fn ")):
        return False
    return stripped.split("fn ", 1)[1].split("(", 1)[0].strip() == function


def _is_top_level(candidate: str) -> bool:
    """Return whether a line at column zero opens a new top-level item."""
    return candidate.lstrip().startswith(_ITEM_PREFIXES)


def marked_clauses(block: str) -> list[str]:
    """Return the source spans a diagnostic's caret rows underline.

    Each caret row underlines the clause directly above it. The span is
    sliced out of that line by column, so C1 quoted in a trailing comment of
    a C2 failure is not counted: only the underlined clause is.
    """
    clauses: list[str] = []
    lines = block.splitlines()
    for index, line in enumerate(lines):
        match = syntax.MARKED.match(line)
        if match is None or index == 0:
            continue
        carets = match["carets"]
        start = len(carets) - len(carets.lstrip())
        end = start + len(carets.strip())
        clauses.append(_span(lines[index - 1], start, end))
    return clauses


def _span(source: str, start: int, end: int) -> str:
    """Return the source text a caret row underlines, aligned on the gutter.

    The caret margin and the source line share the ``|`` gutter, so the
    columns are counted after the gutter on both. A source line without the
    gutter is malformed: the caret columns cannot be aligned to it, and
    returning the whole line would let a clause quoted in a trailing comment
    match. It yields no clause, so the control fails closed.
    """
    gutter = source.find("|")
    if gutter < 0:
        return ""
    return source[gutter + 1:][start:end].strip()
