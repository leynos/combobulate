"""The table of kernel proof entries the Verus runner iterates.

One entry names every input and pinned observation of one kernel proof: its
positive root, its mutant root, its contract, its shipped body, the seeded
mutants with the clauses each must fail, the extra arguments its mutant runs
need, the body-tier mutation key, the observation directory, and the identity
the record states.

Adding a kernel is one entry rather than a second driver. The driver reads the
table and decides each candidate with the same rules, so two kernels cannot
drift into two verdict policies. A kernel whose roots need a different clause
alphabet supplies its own pattern; a kernel that owes no seeded mutants is not
represented, because a proof without a negative control is not this runner's
evidence.

The module is imported by the driver and bound into every record it writes, so
a changed entry moves the observation it describes rather than leaving the
record attributed to whichever table happened to be loaded.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

from verus_kernel_identity import ADD_IDENTITY, CARDINALITY_IDENTITY, KernelIdentity

ROOT = Path(__file__).resolve().parents[1]
KERNEL = ROOT / "crates/combobulate-kernel"
OBSERVATIONS = ROOT / "tools/verifier-fixtures/verus-kernel"

# The clause lines the elementwise-add contract states.
ADD_CLAUSE = re.compile(r"(?m)^\s*(?P<clause>k[1-5])\(.*$")
# The clause lines the cardinality contract states.
CARDINALITY_CLAUSE = re.compile(r"(?m)^\s*(?P<clause>c[1-6])\(.*$")

# The table keys. They are also the prefixes of a non-add kernel's report
# lines, so a reader can tell which kernel a verdict belongs to.
ADD = "elementwise-add"
CARDINALITY = "cardinality"


@dataclass(frozen=True)
class KernelProof:
    """One kernel proof: its inputs, its pinned count and its mutants.

    ``mutants`` maps each seeded wrapper to every clause its log must name. A
    mutant that fails an extra clause is still rejected; one that fails none of
    its own is not. ``mutant_arguments`` carries a root-specific argument, such
    as the higher ``--multiple-errors`` bound a root with several failing
    conjuncts needs. ``body_mutation`` names the body-tier mutation in
    :mod:`verus_kernel_body`; a kernel still being proved first has none.
    """

    name: str
    positive_root: Path
    mutant_root: Path
    contract: Path
    production: Path
    observations: Path
    positive_verified: int
    mutants: dict[str, tuple[str, ...]]
    clause_pattern: re.Pattern[str]
    identity: KernelIdentity
    admission: str
    mutant_arguments: tuple[str, ...] = ()
    body_mutation: str | None = None
    write_record: bool = True

    def mutant_request(self, name: str) -> tuple[str, ...]:
        """Return the clauses ``name`` must fail, or raise for an unknown one."""
        try:
            return self.mutants[name]
        except KeyError as error:
            raise KeyError(f"{self.name} has no mutant {name!r}") from error


KERNELS: tuple[KernelProof, ...] = (
    KernelProof(
        name=ADD,
        positive_root=KERNEL / "verus/elementwise_add.rs",
        mutant_root=KERNEL / "verus/elementwise_add_mutants.rs",
        contract=KERNEL / "verus/elementwise_add_contract.rs",
        production=KERNEL / "src/elementwise_add.rs",
        observations=OBSERVATIONS,
        positive_verified=20,
        mutants={
            "mutant_err": ("k2", "k3"),
            "mutant_late": ("k4",),
            "mutant_ok_on_overflow": ("k1",),
            "mutant_mismatch_write": ("k5",),
            "mutant_early_write": ("k5",),
        },
        clause_pattern=ADD_CLAUSE,
        identity=ADD_IDENTITY,
        admission="PF05.proof@2.3.5 re-runs these; they are not admitted evidence",
        body_mutation=ADD,
    ),
    KernelProof(
        name=CARDINALITY,
        positive_root=KERNEL / "verus/cardinality.rs",
        mutant_root=KERNEL / "verus/cardinality_mutants.rs",
        contract=KERNEL / "verus/cardinality_contract.rs",
        production=KERNEL / "src/cardinality.rs",
        observations=OBSERVATIONS / CARDINALITY,
        positive_verified=30,
        mutants={
            "mutant_multiply_before_zero": ("c1", "c3", "c4"),
            "mutant_wrapping_product": ("c2",),
            "mutant_first_extent_only": ("c1", "c3", "c4"),
            "mutant_strict_limit": ("c3", "c4"),
            "mutant_empty_zero": ("c2", "c4", "c6"),
            "mutant_ignores_limit": ("c4",),
            "mutant_saturates": ("c2",),
            "mutant_drops_last": ("c2",),
            "mutant_ignore_zero_limit": ("c6",),
            "mutant_zero_limit_first": ("c1",),
        },
        clause_pattern=CARDINALITY_CLAUSE,
        identity=CARDINALITY_IDENTITY,
        admission=(
            "PF01.proof@1.2.4 re-runs these; the committed result manifest is "
            "the artefact the proof-evidence record admits"
        ),
        body_mutation=CARDINALITY,
        # Each mutant states six conjuncts and Verus reports only one failure
        # per exit with its default bound, so a run that names every intended
        # clause needs a wider bound. It is root-specific: the add kernel's
        # logs are pinned at their single default failure.
        mutant_arguments=("--extra-arg=--multiple-errors=12",),
    ),
)


def by_name(name: str) -> KernelProof:
    """Return the entry called ``name``, or raise for an unknown kernel.

    >>> by_name('elementwise-add').positive_verified
    20
    """
    for entry in KERNELS:
        if entry.name == name:
            return entry
    known = ", ".join(entry.name for entry in KERNELS)
    raise KeyError(f"no kernel proof named {name!r}; known: {known}")