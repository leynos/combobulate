//! The positive Verus root: the shipped cardinality body satisfies its contract.
//!
//! The root includes the contract module and the production file, so the
//! verified body and the executed body are one source. It runs with no
//! `--verify-*` flag, because `--verify-root` would select only this module and
//! leave the included body unchecked.
//!
//! Besides the wrappers, the file holds executable witnesses that call the
//! shipped functions inside the root, and applies the A2 width lemma. A
//! witness is a concrete input the solver checks, so a contract whose premises
//! are unsatisfiable cannot pass by being vacuously true.

#![feature(proc_macro_hygiene)]

use vstd::prelude::*;

#[path = "cardinality_contract.rs"]
mod contract;
#[path = "../src/cardinality.rs"]
mod cardinality;

verus! {

use crate::cardinality::{
    CardinalityFailure, checked_cardinality, checked_cardinality_within,
};
use crate::contract::{
    c1, c2, c3, c4, c5, c6, lemma_usize_width, product,
};

/// The exported contract: every clause holds of the shipped bounded call.
///
/// This is the wrapper the acceptance evidence names. It restates C1 to C6 as
/// separate conjuncts, so a reader can see that the production `verus_spec`
/// implies the exported specification rather than restating it by hand.
pub fn checked_cardinality_within_contract(
    extents: &[usize],
    limit: usize,
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(extents@, limit, r),
        c2(extents@, limit, r),
        c3(extents@, limit, r),
        c4(extents@, limit, r),
        c5(extents@, limit, r),
        c6(extents@, limit, r),
{
    checked_cardinality_within(extents, limit)
}

/// The exported contract for the whole-`usize` convenience call.
pub fn checked_cardinality_contract(
    extents: &[usize],
) -> (r: Result<usize, CardinalityFailure>)
    ensures
        c1(extents@, usize::MAX, r),
        c2(extents@, usize::MAX, r),
        c3(extents@, usize::MAX, r),
        c4(extents@, usize::MAX, r),
        c5(extents@, usize::MAX, r),
        c6(extents@, usize::MAX, r),
{
    checked_cardinality(extents)
}

/// A2 is applied in this root, and its width disjunction is inhabited.
pub proof fn witness_width() {
    lemma_usize_width();
    assert(usize::MAX == u32::MAX || usize::MAX == u64::MAX);
}

/// The scalar is one cell through the shipped call.
pub fn exec_witness_scalar() -> (r: Result<usize, CardinalityFailure>)
    ensures
        r == Ok(1),
{
    let r = checked_cardinality(&[]);
    assert(r == Ok(1));
    r
}

/// The empty frame is zero cells through the shipped call.
pub fn exec_witness_empty_frame() -> (r: Result<usize, CardinalityFailure>)
    ensures
        r == Ok(0),
{
    let r = checked_cardinality(&[0]);
    assert(r == Ok(0));
    r
}

/// A two-by-three matrix is six cells through the shipped call.
///
/// The concrete product is unfolded step by step: a single `reveal_with_fuel`
/// assertion does not discharge a concrete `drop_last` product beside the
/// contract's other spec functions.
pub fn exec_witness_matrix() -> (r: Result<usize, CardinalityFailure>)
    ensures
        r == Ok(6),
{
    proof! { reveal_with_fuel(product, 4); }
    assert(seq![2usize, 3usize].drop_last() == seq![2usize]);
    assert(product(seq![2usize, 3usize]) == product(seq![2usize]) * 3);
    assert(seq![2usize].drop_last() == Seq::<usize>::empty());
    assert(product(seq![2usize]) == 2);
    let r = checked_cardinality(&[2, 3]);
    assert(r == Ok(6));
    r
}

/// The largest extent under its own limit is published unchanged.
pub fn exec_witness_max_one() -> (r: Result<usize, CardinalityFailure>)
    ensures
        r == Ok(usize::MAX),
{
    proof! { reveal_with_fuel(product, 4); }
    assert(seq![usize::MAX, 1usize].drop_last() == seq![usize::MAX]);
    assert(
        product(seq![usize::MAX, 1usize]) == product(seq![usize::MAX]) * 1
    );
    assert(seq![usize::MAX].drop_last() == Seq::<usize>::empty());
    assert(product(seq![usize::MAX]) == usize::MAX as int);
    let r = checked_cardinality_within(&[usize::MAX, 1], usize::MAX);
    assert(r == Ok(usize::MAX));
    r
}

/// An unrepresentable product is refused through the shipped call.
pub fn exec_witness_refusal() -> (r: Result<usize, CardinalityFailure>)
    ensures
        r == Err(CardinalityFailure::ExceedsLimit),
{
    proof! { reveal_with_fuel(product, 4); }
    assert(seq![usize::MAX, 2usize].drop_last() == seq![usize::MAX]);
    assert(
        product(seq![usize::MAX, 2usize]) == product(seq![usize::MAX]) * 2
    );
    assert(seq![usize::MAX].drop_last() == Seq::<usize>::empty());
    assert(product(seq![usize::MAX]) == usize::MAX as int);
    assert(product(seq![usize::MAX, 2usize]) > usize::MAX as int);
    let r = checked_cardinality(&[usize::MAX, 2]);
    assert(r is Err);
    // The failure enumeration has one variant, so an `Err` is that variant.
    match r {
        Err(failure) => {
            assert(failure == CardinalityFailure::ExceedsLimit);
            r
        }
        Ok(_) => {
            assert(false);
            r
        }
    }
}

}