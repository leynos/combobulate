#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = ["cyclopts==5.2.0"]
# ///
"""Derive the Kani mutation control's body from the shipped kernel file.

The control exists to show that the shipped body's own zero scan is what makes
``[usize::MAX, usize::MAX, 0]`` produce zero. Hand-copying the body would let
the control drift from the code it is supposed to guard, so the fixture's body
is generated from ``crates/combobulate-kernel/src/cardinality.rs`` by deleting
exactly the first pass and renaming the function.

The generated file is committed beside the fixture's harness so the trust
audit can read it as ordinary Rust, and it is compiled as a module only under
``cfg(kani)``. ``make kani`` regenerates it before every control run, and a
test compares the committed bytes with a fresh derivation so the two cannot
drift apart.

Raises
------
ValueError
    When the shipped source no longer has the shape this derivation deletes,
    so a changed body cannot silently leave the control testing stale code.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "crates/combobulate-kernel/src/cardinality.rs"
SIGNATURE = "pub const fn checked_cardinality_within("
SCAN_START = "    // Pass 1:"
PASS_TWO = "    // Pass 2:"
HEADER = """// Generated from the shipped cardinality body by scripts/kani_mutation.py.
// Do not edit: the derivation is the control. This file is rebuilt by
// `make kani` and compiled only in the mutation fixture's Kani build.

use combobulate_kernel::cardinality::CardinalityFailure;

"""

app = App(help=__doc__)


def shipped_body(source: str) -> str:
    """Return the shipped bounded function, from its signature to its brace.

    Examples
    --------
    >>> shipped_body('pub const fn checked_cardinality_within() {}\\n')
    'pub const fn checked_cardinality_within() {}'
    """
    start = source.index(SIGNATURE)
    opening = source.index("{", start)
    depth = 0
    for index in range(opening, len(source)):
        if source[index] == "{":
            depth += 1
        elif source[index] == "}":
            depth -= 1
            if depth == 0:
                return source[start : index + 1]
    raise ValueError("the shipped cardinality function has no closing brace")


def mutated_body(source: str) -> str:
    """Return the shipped body with only its zero-scan pass deleted.

    The signature is renamed so the fixture cannot accidentally call the
    shipped function, and nothing else is rewritten. Raises ``ValueError``
    when the scan markers are absent, which is how a changed body fails the
    derivation instead of producing a control over different code.

    Examples
    --------
    >>> source = 'pub const fn checked_cardinality_within() {\\n    // Pass 1:\\n    scan;\\n    // Pass 2:\\n    product;\\n}\\n'
    >>> mutated_body(source).splitlines()[1]
    '    // Pass 2:'
    """
    body = shipped_body(source)
    try:
        scan_start = body.index(SCAN_START)
        pass_two = body.index(PASS_TWO, scan_start)
    except ValueError as error:
        raise ValueError(
            "the shipped body no longer has the zero-scan pass this control deletes"
        ) from error
    mutated = body[:scan_start] + body[pass_two:]
    return mutated.replace(
        "pub const fn checked_cardinality_within(",
        "pub const fn mutated_cardinality(",
        1,
    )


@app.default
def main(
    *,
    source: Annotated[Path, Parameter(name="--source")] = SOURCE,
    output: Annotated[Path, Parameter(name="--output")],
) -> None:
    """Write the derived mutation body to ``output``."""
    try:
        derived = mutated_body(source.read_text(encoding="utf-8"))
    except ValueError as error:
        raise SystemExit(f"{source}: {error}") from error
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(HEADER + derived + "\n", encoding="utf-8")
    print(f"wrote {output}")


if __name__ == "__main__":
    app()