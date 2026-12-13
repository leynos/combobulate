"""Write one kernel proof record: observations, digests and identity.

The record is the artefact a reader checks a verdict against: it names the
command, the log, the log's SHA-256, the identity tuple DL-14 fixes, and a
structural digest of every script and kernel source that decided the
observation. Writing it here rather than in the driver keeps the driver a
pipeline of verdicts and keeps this file a statement about a record.

Every script that moves a verdict is bound, including the table that names the
kernel and this writer itself. Splitting one of them into a new file without
adding it here would leave a deciding rule outside the record.

For example, ``make verus-kernel`` writes ``provenance.json`` into each
kernel's observation directory.
"""

from __future__ import annotations

import json
from pathlib import Path

from kernel_record import (
    ROOT,
    exact_digest,
    is_structural_digest,
    portable_argument,
    structural_digest,
)
from verus_kernel_identity import identity
from verus_kernel_table import KernelProof

VERDICTS = ROOT / "scripts/verus_kernel_verdicts.py"
# The reader that pairs each diagnostic with the line it names. The verdict
# rules are only as strong as that pairing, so a change to it must move the
# record rather than leave a verdict attributed to an unbound rule.
DIAGNOSTIC = ROOT / "scripts/verus_kernel_diagnostic.py"
DRIVER = ROOT / "scripts/verus_kernel.py"
IDENTITY = ROOT / "scripts/verus_kernel_identity.py"
RECORD = ROOT / "scripts/kernel_record.py"
# The rule that builds each wrap mutant, and the table that names which kernel
# a verdict belongs to. Both decide an observation, so the record names both.
BODY = ROOT / "scripts/verus_kernel_body.py"
TABLE = ROOT / "scripts/verus_kernel_table.py"
WRITER = ROOT / "scripts/verus_kernel_record.py"


def write_record(
    entry: KernelProof, version: str, z3_path: Path, observations: list[dict]
) -> None:
    """Write one kernel's observations, digests and tool identities.

    Parameters
    ----------
    entry
        The kernel whose proof produced ``observations``.
    version
        The pinned Verus release that ran the proof.
    z3_path
        The solver binary the helper was told to use.
    observations
        One record per candidate, each carrying its command, log and verdict.

    Raises
    ------
    RuntimeError
        When a bound source cannot produce a structural digest.
    """
    entry.observations.mkdir(parents=True, exist_ok=True)
    sources = [
        entry.contract,
        entry.production,
        entry.positive_root,
        entry.mutant_root,
        DRIVER,
        VERDICTS,
        DIAGNOSTIC,
        BODY,
        IDENTITY,
        RECORD,
        TABLE,
        WRITER,
    ]
    # A source the digest rule cannot read leaves the record describing rules
    # nobody can re-run, so it is a failed write rather than a partial record.
    try:
        digests = {
            str(source.relative_to(ROOT)): structural_digest(source)
            for source in sources
        }
    except ValueError as error:
        raise RuntimeError(
            f"a bound source has no structural digest: {error}"
        ) from error
    if not all(is_structural_digest(value) for value in digests.values()):
        raise RuntimeError("every bound source must carry a structural digest")
    (entry.observations / "provenance.json").write_text(
        json.dumps(
            {
                "verus": version,
                "z3": portable_argument(str(z3_path)),
                "z3_sha256": exact_digest(z3_path),
                "admission": entry.admission,
                # DL-14: the tuple says which operation these observations are
                # about, so a later release cannot read them as evidence for a
                # different body.
                "identity": identity(
                    entry.identity,
                    structural_digest(entry.production),
                    structural_digest(entry.contract),
                ),
                "source_digests": digests,
                "observations": observations,
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )