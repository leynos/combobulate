//! The producer's exported proof interface.
//!
//! This module holds the specification material the identity crate publishes:
//! the rank-one shape function and its lemma, the general preservation claim, and
//! the executable witnesses that inhabit the constructor's and operation's
//! contracts. The `View` implementation itself stays with the type in
//! [`super::i64_vector`], because a body's contract is checked against it there
//! and Verus does not resolve an implementation declared in a sibling module.
//!
//! It is compiled only under `cfg(verus_keep_ghost)`, so an ordinary build
//! carries none of it and needs no verifier. Every item here is specification or
//! witness code; the executable bodies it is about live in
//! [`super::i64_vector`], so a witness calls the shipped body rather than a copy
//! of it.
//!
//! The types and the shipped functions are named from the parent module, and the
//! private field is reached through `super::` because the modules share a crate:
//! a specification may read it, while a consumer cannot. That split is what lets
//! the contract be stated over the exported view rather than over representation.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
use super::i64_vector::{
    I64Vector,
    VectorLimit,
    checked_i64_vector,
    identity_i64,
    read_i64,
    total_i64_vector,
};

#[cfg(verus_keep_ghost)]
verus! {

/// The rank-one shape of a view: one axis holding its cell count.
///
/// The empty view's shape is `[0]`, not `[]`: it is a rank-one collection with
/// no cells, which is a different object from a rank-zero scalar.
///
/// ```text
/// shape_of(seq![7i64, -3]) == seq![2usize]
/// shape_of(Seq::<i64>::empty()) == seq![0usize]
/// ```
pub open spec fn shape_of(cells: Seq<i64>) -> Seq<usize> {
    seq![cells.len() as usize]
}

/// Lemma: a view's shape has rank one and its extent is the cell count.
///
/// A consumer that has established a view's cells can read the axis extent from
/// this lemma instead of re-deriving it from the concrete sequence, which keeps
/// its own proof independent of how the cells were produced.
pub proof fn lemma_shape(cells: Seq<i64>)
    requires cells.len() <= usize::MAX,
    ensures
        shape_of(cells).len() == 1,
        shape_of(cells)[0] as int == cells.len(),
{
    // The premise is what makes the extent cast lossless; a real slice always
    // satisfies it, because its length is a `usize` by construction. The
    // assertion then unfolds the `seq!` literal, as the cardinality witnesses
    // spell out their concrete products.
    assert(shape_of(cells) == seq![cells.len() as usize]);
}

/// The general preservation claim, discharged by the shipped operation.
///
/// This is a universal statement over every admitted view, and it is what rules
/// out a conditional claim about an unreachable success branch: the premise is
/// only that the argument is a view, which every admitted value satisfies. It
/// is an `exec` function rather than a `proof fn` because a specification
/// clause cannot call an executable operation — Verus reports that as "cannot
/// call function with mode exec" — so the operation is called in the body and
/// its contract supplies the fact.
pub fn preserves_every_view<'a>(view: I64Vector<'a>) -> (kept: I64Vector<'a>)
    ensures kept@ == view@,
{
    let result = identity_i64(view);
    assert(result@ == view@);
    result
}

/// A witness: this four-cell vector is admitted at its exact limit.
///
/// The cells arrive as a parameter rather than a local literal so the returned
/// view borrows a value that outlives the call; a local array would make the
/// witness return a reference to its own stack frame, which Rust rejects and
/// which would prove nothing about a caller's storage anyway.
pub fn witness_admits_four<'a>(
    cells: &'a [i64; 4],
) -> (r: Result<I64Vector<'a>, VectorLimit>)
    requires cells@ == seq![7i64, -3i64, 7i64, 0i64],
    ensures
        r is Ok,
        r->Ok_0@ == seq![7i64, -3i64, 7i64, 0i64],
        shape_of(r->Ok_0@) == seq![4usize],
{
    let admitted = checked_i64_vector(cells, 4);
    match admitted {
        Ok(view) => {
            assert(view@ == seq![7i64, -3i64, 7i64, 0i64]);
            assert(shape_of(view@) == seq![4usize]);
            admitted
        }
        Err(_) => {
            assert(false);
            admitted
        }
    }
}

/// A witness: three below the length refuses, for a vector of that shape.
pub fn witness_refuses_three<'a>(
    cells: &'a [i64; 4],
) -> (r: Result<I64Vector<'a>, VectorLimit>)
    requires cells@ == seq![7i64, -3i64, 7i64, 0i64],
    ensures r == Err(VectorLimit::ExceedsLimit),
{
    let refused = checked_i64_vector(cells, 3);
    match refused {
        Ok(_) => {
            assert(false);
            refused
        }
        Err(failure) => {
            assert(failure == VectorLimit::ExceedsLimit);
            refused
        }
    }
}

/// A witness: an empty vector is admitted at a zero limit.
pub fn witness_empty_at_zero<'a>(
    cells: &'a [i64; 0],
) -> (r: Result<I64Vector<'a>, VectorLimit>)
    ensures
        r is Ok,
        r->Ok_0@ == Seq::<i64>::empty(),
        shape_of(r->Ok_0@) == seq![0usize],
{
    let admitted = checked_i64_vector(cells, 0);
    match admitted {
        Ok(view) => {
            assert(view@ == Seq::<i64>::empty());
            assert(shape_of(view@) == seq![0usize]);
            admitted
        }
        Err(_) => {
            assert(false);
            admitted
        }
    }
}

/// A witness: identity on the four-cell vector keeps index one.
pub fn witness_identity_reads_second<'a>(cells: &'a [i64; 4]) -> (r: Option<i64>)
    requires cells@ == seq![7i64, -3i64, 7i64, 0i64],
    ensures r == Some(-3i64),
{
    let view = total_i64_vector(cells);
    let kept = identity_i64(view);
    assert(kept@ == seq![7i64, -3i64, 7i64, 0i64]);
    let read = read_i64(kept, 1).expect("index one is in range");
    assert(read == -3i64);
    Some(read)
}

}
