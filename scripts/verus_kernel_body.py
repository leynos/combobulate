"""Build the body-tier mutant roots the kernel proofs verify.

The body tier exists to show that each shipped body's own annotations catch a
wrong body, not only a wrong wrapper. That needs two things kept together: the
mutation of the shipped source, and the generated root that compiles it. They
live here rather than in the driver so the driver stays a pipeline over
verdicts, and so each mutation can be unit-tested without a solver.

Every mutation replaces an exact text the shipped source still contains. A
source edit that would make the replacement match nothing raises instead of
silently producing an unmutated copy, because an unmutated copy verifies and
the run would then be read as a mutant that was not rejected.

Nothing here runs a verifier or writes outside the caller's scratch directory.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable


def wrapping_body(shipped: str) -> str:
    """Replace the shipped elementwise arithmetic with wrapping addition.

    The plan's mutant is `checked_add` replaced by `wrapping_add`, so the
    body adds with wrapping arithmetic and detects an overflow only where the
    wrapping sum lands on `i64::MIN` — the one value a wrapping add can reach
    from many pairs. Both the detection and the write are replaced: with only
    the detection wrong, pass 2 still proves each write in range and the run
    would say nothing about wrapping behaviour.

    Raises
    ------
    RuntimeError
        When the shipped source no longer has the shapes being replaced,
        since a mutation that matched nothing would verify the shipped body
        and call it a rejected mutant.
    """
    sites = (
        (
            "lhs[scan].checked_add(rhs[scan]).is_none()",
            "lhs[scan].wrapping_add(rhs[scan]) == i64::MIN",
        ),
        (
            "out[write_at] = lhs[write_at] + rhs[write_at];",
            "out[write_at] = lhs[write_at].wrapping_add(rhs[write_at]);",
        ),
    )
    return _replace(shipped, sites, "elementwise addition")


def wrapping_cardinality(shipped: str) -> str:
    """Replace the shipped checked product with a wrapping one.

    The invariant states that the accumulator is the mathematical prefix
    product. A wrapping multiplication keeps the same control flow but reaches
    a value that is not that product once the machine width is exceeded, so the
    mutated body's own loop invariant is the obligation that fails. The proof
    assertion that licensed the refusal is removed with the `None` arm it sat
    in, because a wrapping product has no overflow arm to prove.

    Raises
    ------
    RuntimeError
        When the shipped source no longer has the statement being replaced.
    """
    original = """        match acc.checked_mul(extents[index]) {
            Some(next) => {
                acc = next;
            }
            None => {
                // An overflowing product already exceeds every limit, so the
                // prefix lemma at this step is what licenses the refusal.
                #[cfg(verus_keep_ghost)]
                proof! { lemma_product_monotone(extents@, index as int + 1); }
                return Err(CardinalityFailure::ExceedsLimit);
            }
        }"""
    replacement = """        let next = acc.wrapping_mul(extents[index]);
        acc = next;"""
    return _replace(shipped, ((original, replacement),), "cardinality product")


def _replace(shipped: str, sites: tuple[tuple[str, str], ...], subject: str) -> str:
    """Apply each exact replacement, refusing a site the source no longer has.

    Raises
    ------
    RuntimeError
        When one of the sites does not occur in ``shipped``.
    """
    mutated = shipped
    for original, replacement in sites:
        if original not in mutated:
            raise RuntimeError(
                f"the {subject} body mutation no longer matches {original!r}; "
                "the mutation must fail rather than silently producing an "
                "unmutated copy"
            )
        mutated = mutated.replace(original, replacement)
    return mutated


@dataclass(frozen=True)
class BodyMutation:
    """One body-tier mutation and the root that compiles it.

    ``scratch`` is repository-relative, so the driver can place a mutation
    without this module resolving the checkout. Each kernel has its own scratch
    directory: a shared one would let a later kernel overwrite the copy whose
    diagnostic the previous verdict named.
    """

    candidate: str
    scratch: str
    source_name: str
    root_name: str
    mutate: Callable[[str], str]
    root: str


ADD_WRAP_ROOT = """//! Generated root for the body-tier wrapping mutant.
#![no_std]
#![feature(proc_macro_hygiene)]
use vstd::prelude::*;

#[path = "contract.rs"]
mod contract;
#[path = "elementwise_add.rs"]
mod elementwise_add;

verus! {
pub fn wrap(lhs: &[i64], rhs: &[i64], out: &mut [i64]) -> (r: Result<(), elementwise_add::AddFailure>) {
    elementwise_add::add_i64_into(lhs, rhs, out)
}
}
"""

CARDINALITY_WRAP_ROOT = """//! Generated root for the cardinality body-tier wrapping mutant.
#![no_std]
#![feature(proc_macro_hygiene)]
use vstd::prelude::*;

#[path = "contract.rs"]
mod contract;
#[path = "cardinality.rs"]
mod cardinality;

verus! {
pub fn wrap(extents: &[usize], limit: usize) -> (r: Result<usize, cardinality::CardinalityFailure>) {
    cardinality::checked_cardinality_within(extents, limit)
}
}
"""

MUTATIONS: dict[str, BodyMutation] = {
    "elementwise-add": BodyMutation(
        candidate="wrap",
        scratch="target/verus-kernel-wrap",
        source_name="elementwise_add.rs",
        root_name="wrap.rs",
        mutate=wrapping_body,
        root=ADD_WRAP_ROOT,
    ),
    "cardinality": BodyMutation(
        candidate="wrap",
        scratch="target/verus-kernel-wrap-cardinality",
        source_name="cardinality.rs",
        root_name="wrap.rs",
        mutate=wrapping_cardinality,
        root=CARDINALITY_WRAP_ROOT,
    ),
}