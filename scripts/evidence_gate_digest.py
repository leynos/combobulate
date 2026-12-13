#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = [
#     "cyclopts==5.2.0",
# ]
# ///
"""Emit the digest a Rust replay of the admission rule table must reproduce.

ADR-0009 asks that Rust tooling replay the rule table over every abstract
state. The replay is exhaustive, so comparing two *implementations* would test
two new artefacts against each other; instead the Python gate emits one
SHA-256 over the ordered stream of ``(state, level, sorted reasons)`` for all
345,600 states, and the Rust interpreter must reproduce it. A histogram could
let two errors cancel; a digest over every field cannot.

The stream order is the domain product order: fields as ``domains`` lists
them, values as each list lists them, last field varying fastest.

For example, ``make design-check``'s test suite compares the committed fixture
with a fresh derivation:

    uv run --script scripts/evidence_gate_digest.py --check
"""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter

sys.path.insert(0, str(Path(__file__).resolve().parent))

from docs_validation.evidence_gate import (
    all_states,
    admit,
    field_names,
    is_valid,
)

ROOT = Path(__file__).resolve().parents[1]
RULES = ROOT / "scripts/tests/fixtures/evidence_gate_rules.json"
FIXTURE = ROOT / "scripts/tests/fixtures/evidence_gate_digest.json"

app = App(help="Derive the admission rule-table digest for the Rust replay.")


def stream() -> bytes:
    """Return the canonical ordered stream every replay must hash.

    Each line is the ten field values, the admitted level, and the reasons in
    alphabetical order, separated by characters no field value can contain.
    """
    fields = field_names()
    lines = []
    for state in all_states():
        values = [str(getattr(state, name)) for name in fields]
        admission = admit(state)
        reasons = ",".join(sorted(admission.reasons))
        lines.append("|".join(values) + "|" + admission.level.value + "|" + reasons + "\n")
    return "".join(lines).encode("utf-8")


def fixture() -> dict:
    """Return the fixture document: counts, digests and the rules identity."""
    data = stream()
    rules = RULES.read_bytes()
    return {
        "revision": "0.1",
        "rules": "scripts/tests/fixtures/evidence_gate_rules.json",
        "rules_sha256": hashlib.sha256(rules).hexdigest(),
        "states": sum(1 for _ in all_states()),
        "valid": sum(1 for state in all_states() if is_valid(state)),
        "sha256": hashlib.sha256(data).hexdigest(),
    }


@app.default
def main(
    *,
    check: Annotated[bool, Parameter(help="Fail unless the committed fixture matches")] = False,
    write: Annotated[bool, Parameter(help="Rewrite the committed fixture")] = False,
) -> None:
    """Print the derived fixture, or check or write it.

    Raises
    ------
    SystemExit
        When ``--check`` finds the committed fixture stale.
    """
    if write and check:
        raise SystemExit("--write and --check are mutually exclusive")
    derived = fixture()
    if write:
        FIXTURE.write_text(json.dumps(derived, indent=2) + "\n", encoding="utf-8")
    if check and json.loads(FIXTURE.read_text(encoding="utf-8")) != derived:
        raise SystemExit(
            "the committed admission digest is stale; run "
            "`uv run --script scripts/evidence_gate_digest.py --write`"
        )
    print(json.dumps(derived, indent=2))


if __name__ == "__main__":
    app()