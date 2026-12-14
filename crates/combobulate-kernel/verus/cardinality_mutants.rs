//! The seeded-mutant Verus root: each wrong body must fail its named clause.
//!
//! Every wrapper below states C1 to C6 for the shipped specification and then
//! runs a deliberately wrong implementation. A mutant "rejects" only when the
//! failing obligation is a postcondition inside that wrapper's own source
//! region and the intended clause is among the failures, which is what makes
//! the verdict evidence about the contract rather than about some other line.
//!
//! The mutants are loop-free and over a fixed arity, because the verdict rule
//! admits only a located postcondition failure: a looping mutant would fail a
//! loop invariant instead. They are a sanity sample rather than the whole
//! discrimination argument; the contract's clauses are the statement the
//! shipped body is proved against.
//!
//! Each wrapper is verified separately, with `--verify-root
//! --verify-function=<name>`, so the names share no substring and one mutant's
//! failure cannot be attributed to another.

#![feature(proc_macro_hygiene)]

use vstd::prelude::*;

#[path = "../src/cardinality.rs"]
mod cardinality;

#[path = "cardinality_contract.rs"]
mod contract;

verus! {

use crate::cardinality::CardinalityFailure;
use crate::contract::{c1, c2, c3, c4, c5, c6};

/// M1: multiply the leading extents before looking for a zero extent.
///
/// The roadmap's required seeded defect. An overflowing leading prefix is
/// refused even when a later zero makes the true product zero, so C1, C3 and
/// C4 reject it: the run reports `Err` where the model admits `Ok(0)`.
pub fn mutant_multiply_before_zero(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(b) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if c == 0 {
        return Ok(0);
    }
    match acc.checked_mul(c) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if acc > limit { Err(CardinalityFailure::ExceedsLimit) } else { Ok(acc) }
}

/// M2: multiply with wrapping arithmetic.
///
/// C2 rejects it: an overflowing product wraps to a value that is no longer
/// the mathematical product, and one such input is enough to falsify the
/// clause.
pub fn mutant_wrapping_product(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    let mut acc: usize = 1;
    acc = acc.wrapping_mul(a);
    acc = acc.wrapping_mul(b);
    acc = acc.wrapping_mul(c);
    if acc > limit { Err(CardinalityFailure::ExceedsLimit) } else { Ok(acc) }
}

/// M3: look for a zero extent in the first position only.
///
/// C1, C3 and C4 reject it: a zero in a later position is treated as an
/// ordinary factor, so an overflowing prefix is refused although the product
/// is zero.
pub fn mutant_first_extent_only(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    if a == 0 {
        return Ok(0);
    }
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(b) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(c) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if acc > limit { Err(CardinalityFailure::ExceedsLimit) } else { Ok(acc) }
}

/// M4: compare the product with the limit strictly.
///
/// C3 and C4 reject it: a product equal to the limit fits and must be
/// published, where the mutant refuses it.
pub fn mutant_strict_limit(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(b) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(c) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if acc >= limit { Err(CardinalityFailure::ExceedsLimit) } else { Ok(acc) }
}

/// M5: start the empty product at zero instead of one.
///
/// C2, C4 and C6 reject it: the scalar under an admitting limit is reported
/// as zero cells, and the empty shape under a zero limit as a successful zero
/// rather than a refusal.
pub fn mutant_empty_zero(limit: usize) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(Seq::<usize>::empty(), limit, r),
        c2(Seq::<usize>::empty(), limit, r),
        c3(Seq::<usize>::empty(), limit, r),
        c4(Seq::<usize>::empty(), limit, r),
        c5(Seq::<usize>::empty(), limit, r),
        c6(Seq::<usize>::empty(), limit, r),
{
    let _ = limit;
    Ok(0)
}

/// M6: ignore the limit once the product fits.
///
/// C4 rejects it: a product above the limit is published rather than refused.
pub fn mutant_ignores_limit(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    let _ = limit;
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(b) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(c) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    Ok(acc)
}

/// M7: saturate an over-limit product to the limit itself.
///
/// C2 rejects it: `Ok(limit)` claims a cell count that is not the
/// mathematical product.
pub fn mutant_saturates(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(b) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(c) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if acc > limit { Ok(limit) } else { Ok(acc) }
}

/// M8: drop the last extent from the product.
///
/// C2 rejects it: the reported count is the product of a prefix rather than
/// the product of the shape.
pub fn mutant_drops_last(
    a: usize,
    b: usize,
    c: usize,
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a, b, c], limit, r),
        c2(seq![a, b, c], limit, r),
        c3(seq![a, b, c], limit, r),
        c4(seq![a, b, c], limit, r),
        c5(seq![a, b, c], limit, r),
        c6(seq![a, b, c], limit, r),
{
    let _ = c;
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    match acc.checked_mul(b) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if acc > limit { Err(CardinalityFailure::ExceedsLimit) } else { Ok(acc) }
}

/// M9: report one cell for the empty shape under a zero limit.
///
/// C6 rejects it: the scalar is refused by a zero limit, not published.
pub fn mutant_ignore_zero_limit(limit: usize) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(Seq::<usize>::empty(), limit, r),
        c2(Seq::<usize>::empty(), limit, r),
        c3(Seq::<usize>::empty(), limit, r),
        c4(Seq::<usize>::empty(), limit, r),
        c5(Seq::<usize>::empty(), limit, r),
        c6(Seq::<usize>::empty(), limit, r),
{
    let _ = limit;
    Ok(1)
}

/// M10: refuse a zero limit before looking for a zero extent.
///
/// C1 rejects it: an empty frame under a zero limit has cardinality zero and
/// must be published, where the mutant refuses it.
pub fn mutant_zero_limit_first(a: usize, limit: usize) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(seq![a], limit, r),
        c2(seq![a], limit, r),
        c3(seq![a], limit, r),
        c4(seq![a], limit, r),
        c5(seq![a], limit, r),
        c6(seq![a], limit, r),
{
    if limit == 0 {
        return Err(CardinalityFailure::ExceedsLimit);
    }
    if a == 0 {
        return Ok(0);
    }
    let mut acc: usize = 1;
    match acc.checked_mul(a) {
        Some(next) => acc = next,
        None => return Err(CardinalityFailure::ExceedsLimit),
    }
    if acc > limit { Err(CardinalityFailure::ExceedsLimit) } else { Ok(acc) }
}

}