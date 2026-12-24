//! Seeded mutants for the identity consumer evidence record.
//!
//! Each mutant breaks exactly one exported contract clause: identity
//! preservation, the in-range read, the admission equivalence, or the
//! consumer's concrete second-cell claim. A control log must reject its own
//! mutant at that clause and nowhere else, so the evidence record shows the
//! clauses discriminate those defects rather than merely failing to prove some
//! unrelated fact.
//!
//! The file is included by `#[path]` into the producer's source module, the
//! same way the producer's own Verus proofs include it, and each mutant is
//! verified alone with `--verify-root --verify-function=<name>`. The functions
//! therefore take `'static` views rather than generic lifetimes: the log
//! parser binds a diagnostic to the exact `fn <name>(` declaration line.

#![feature(proc_macro_hygiene)]

use vstd::prelude::*;

#[path = "../../../../crates/combobulate-identity/src/i64_vector.rs"]
mod i64_vector;

verus! {

use crate::i64_vector::{I64Vector, VectorLimit, checked_i64_vector, identity_i64, read_i64};

/// M1: identity returns an empty view while its contract promises preservation.
///
/// The sole postcondition fails for every non-empty operand, so the run rejects
/// the mutant at `r@ == view@`.
pub fn mutant_identity_returns_empty(view: I64Vector<'static>) -> (r: I64Vector<'static>)
    ensures
        r@ == view@,
{
    I64Vector { values: &[] }
}

/// M2: a read returns zero for every index instead of the stored cell.
///
/// The in-range clause is false for any operand whose indexed cell is non-zero,
/// so the run rejects the mutant at its own read clause.
pub fn mutant_read_returns_zero(view: I64Vector<'static>, index: usize) -> (r: Option<i64>)
    ensures
        (index as int) < view@.len() ==> r == Some(view@[index as int]),
{
    let _ = (view, index);
    Some(0i64)
}

/// M3: the constructor admits every length regardless of the limit.
///
/// The equivalence is false whenever the cell count exceeds `limit`, so the
/// run rejects the mutant at the admission clause.
pub fn mutant_admits_everything(
    values: &'static [i64],
    limit: usize,
) -> (r: Result<I64Vector<'static>, VectorLimit>)
    ensures
        (values@.len() <= limit as int) <==> r is Ok,
{
    let _ = limit;
    Ok(I64Vector { values })
}

/// M4: a consumer proof claims the witness's second cell is `7`.
///
/// The body calls the producer's public functions exactly as the consumer does
/// and returns the actual `-3`, so the postcondition fails at `r == Some(7i64)`.
pub fn mutant_consumer_reads_seventh() -> (r: Option<i64>)
    ensures
        r == Some(7i64),
{
    let cells = [7i64, -3i64, 7i64, 0i64];
    let admitted = checked_i64_vector(&cells, 4);
    let view = match admitted {
        Ok(view) => view,
        Err(_) => {
            assert(false);
            panic!()
        }
    };
    let kept = identity_i64(view);
    read_i64(kept, 1)
}

}
