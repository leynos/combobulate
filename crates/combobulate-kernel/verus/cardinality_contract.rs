//! The specification the shipped cardinality kernel is checked against.
//!
//! The model is independent of any Rust body. `product` is the mathematical
//! product of the extents with one for the empty product, and `outcome` says
//! which machine result that product and the inclusive limit admit. Each `c`
//! function states one clause of the contract: `c1` the zero product, `c2`
//! exactness, `c3` completeness, `c4` refusal, `c5` representability, and `c6`
//! the scalar case. The production function and the seeded mutants state these
//! same clauses, so a mutant is wrong only because its body violates a shared
//! statement rather than because a second, drifting contract was written for
//! it.
//!
//! The lemmas `lemma_zero_extent`, `lemma_product_positive`,
//! `lemma_product_step` and `lemma_product_monotone` are the decomposition the
//! shipped body's loop invariants need. `lemma_usize_width` records A2: Verus
//! treats `usize` as 32 or 64 bits wide unless a `global` directive fixes it,
//! so the product theorem holds for either width without one.
//!
//! This file is included by the positive and mutant Verus roots and by no
//! production build.

use super::cardinality::CardinalityFailure;
use vstd::prelude::*;

verus! {

/// The mathematical product of `s`, with one for the empty product.
///
/// # Examples
///
/// ```text
/// product(seq![2usize, 3]) == 6
/// product(seq![]) == 1
/// ```
pub open spec fn product(s: Seq<usize>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 1 } else { product(s.drop_last()) * (s.last() as int) }
}

/// The result the model admits for `s` under the inclusive `limit`.
///
/// # Examples
///
/// ```text
/// outcome(seq![2usize, 3], 5) == Err(CardinalityFailure::ExceedsLimit)
/// outcome(seq![2usize, 3], 6) == Ok(6)
/// ```
pub open spec fn outcome(
    s: Seq<usize>,
    limit: usize,
) -> Result<usize, CardinalityFailure> {
    if product(s) <= limit as int {
        Ok(product(s) as usize)
    } else {
        Err(CardinalityFailure::ExceedsLimit)
    }
}

/// C1: a zero extent makes the result zero, whatever the limit is.
///
/// The existential is the premise a wrong body can falsify: a body that
/// refuses an overflowing prefix before noticing a later zero extent reports
/// `Err` where this clause requires `Ok(0)`.
pub open spec fn c1(
    extents: Seq<usize>,
    limit: usize,
    r: Result<usize, CardinalityFailure>,
) -> bool {
    (exists|i: int| 0 <= i < extents.len() && #[trigger] extents[i] == 0) ==> r == Ok(0)
}

/// C2: a published count is the exact product and fits the limit.
///
/// This is what a wrapping product or a saturated `Ok(limit)` breaks: the
/// value would no longer be the mathematical product for some input.
pub open spec fn c2(
    extents: Seq<usize>,
    limit: usize,
    r: Result<usize, CardinalityFailure>,
) -> bool {
    r is Ok ==> r->Ok_0 as int == product(extents) && product(extents) <= limit as int
}

/// C3: a product that fits the limit is published.
///
/// With C2 this makes `Ok` hold exactly when the product fits, which is what
/// rules out an always-refusing body.
pub open spec fn c3(
    extents: Seq<usize>,
    limit: usize,
    r: Result<usize, CardinalityFailure>,
) -> bool {
    product(extents) <= limit as int ==> r is Ok
}

/// C4: refusal happens exactly when the product exceeds the limit.
///
/// An overflowing product exceeds every `usize` limit, so the checked
/// multiplication's refusal is the same refusal this clause states.
pub open spec fn c4(
    extents: Seq<usize>,
    limit: usize,
    r: Result<usize, CardinalityFailure>,
) -> bool {
    (r is Err) <==> product(extents) > limit as int
}

/// C5: every published count is within the limit, and the limit within `usize`.
///
/// Stated separately from C2 because representability is the property a
/// saturation mutant violates without changing which mathematical product it
/// claims.
pub open spec fn c5(
    extents: Seq<usize>,
    limit: usize,
    r: Result<usize, CardinalityFailure>,
) -> bool {
    r is Ok ==> r->Ok_0 <= limit
}

/// C6: the scalar case is one cell when the limit admits it.
///
/// The empty shape is not the empty frame: `[]` has cardinality one, and a
/// zero limit refuses it. A body that special-cases the empty shape as zero,
/// or that ignores a zero limit, breaks this clause alone.
pub open spec fn c6(
    extents: Seq<usize>,
    limit: usize,
    r: Result<usize, CardinalityFailure>,
) -> bool {
    extents.len() == 0 ==> (limit >= 1 <==> r == Ok(1))
}

/// L1: an in-range zero extent makes the whole product zero.
///
/// The base case needs `s.last() == s[i]` explicitly: for `usize` extents the
/// solver does not discharge that index identity on its own.
///
/// # Examples
///
/// ```text
/// For s = seq![4usize, 0, 7] and i = 1, this proves product(s) == 0.
/// ```
pub proof fn lemma_zero_extent(s: Seq<usize>, i: int)
    requires
        0 <= i < s.len(),
        s[i] == 0,
    ensures
        product(s) == 0,
    decreases s.len(),
{
    if i < s.len() - 1 {
        lemma_zero_extent(s.drop_last(), i);
    } else {
        assert(s.last() == s[i]);
    }
}

/// L2: a sequence of positive extents has a positive product.
///
/// # Examples
///
/// ```text
/// For s = seq![2usize, 3], this proves product(s) >= 1.
/// ```
pub proof fn lemma_product_positive(s: Seq<usize>)
    requires
        forall|k: int| 0 <= k < s.len() ==> s[k] >= 1,
    ensures
        product(s) >= 1,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_product_positive(s.drop_last());
        vstd::arithmetic::mul::lemma_mul_increases(s.last() as int, product(s.drop_last()));
        vstd::arithmetic::mul::lemma_mul_is_commutative(
            s.last() as int,
            product(s.drop_last()),
        );
    }
}

/// L4: extending a prefix by one extent multiplies by that extent.
///
/// # Examples
///
/// ```text
/// For s = seq![2usize, 3] and i = 1, product(s.take(2)) == product(s.take(1)) * 3.
/// ```
pub proof fn lemma_product_step(s: Seq<usize>, i: int)
    requires
        0 <= i < s.len(),
    ensures
        product(s.take(i + 1)) == product(s.take(i)) * (s[i] as int),
{
    assert(s.take(i + 1).drop_last() == s.take(i));
}

/// L3: a prefix product is no greater than the whole positive product.
///
/// This licenses the in-loop refusal: when `checked_mul` reports overflow at
/// step `k`, the prefix product already exceeds `usize::MAX`, and the whole
/// product is at least that prefix.
///
/// # Examples
///
/// ```text
/// For s = seq![2usize, 3] and i = 1, product(seq![2]) <= product(s).
/// ```
pub proof fn lemma_product_monotone(s: Seq<usize>, i: int)
    requires
        0 <= i <= s.len(),
        forall|k: int| 0 <= k < s.len() ==> s[k] >= 1,
    ensures
        product(s.take(i)) <= product(s),
    decreases s.len() - i,
{
    if i < s.len() {
        lemma_product_step(s, i);
        lemma_product_positive(s.take(i));
        vstd::arithmetic::mul::lemma_mul_increases(s[i] as int, product(s.take(i)));
        vstd::arithmetic::mul::lemma_mul_is_commutative(
            s[i] as int,
            product(s.take(i)),
        );
        lemma_product_monotone(s, i + 1);
    } else {
        assert(s.take(i) == s);
    }
}

/// A2: Verus leaves the width of `usize` as 32 or 64 bits without a `global`.
///
/// The positive root contains no `global` item, which a root test checks, so
/// this lemma is the statement that the product theorem is not about one
/// pointer width.
pub proof fn lemma_usize_width()
    ensures
        usize::MAX == u32::MAX || usize::MAX == u64::MAX,
{
}

/// A model witness: the scalar under an admitting limit is one cell.
pub proof fn witness_scalar()
    ensures
        outcome(Seq::<usize>::empty(), 1) == Ok(1),
{
}

/// A model witness: the scalar under a zero limit is refused.
pub proof fn witness_scalar_zero_limit()
    ensures
        outcome(Seq::<usize>::empty(), 0) == Err(CardinalityFailure::ExceedsLimit),
{
}

/// A model witness: the empty frame under a zero limit is still zero.
pub proof fn witness_empty_frame()
    ensures
        outcome(seq![0usize], 0) == Ok(0),
{
    assert(product(seq![0usize]) == 0) by { lemma_zero_extent(seq![0usize], 0); };
}

/// A model witness: a two-by-three matrix has six cells.
pub proof fn witness_matrix()
    ensures
        outcome(seq![2usize, 3usize], 6) == Ok(6usize),
{
    reveal_with_fuel(product, 4);
    assert(seq![2usize, 3usize].drop_last() == seq![2usize]);
    assert(product(seq![2usize, 3usize]) == product(seq![2usize]) * 3);
    assert(seq![2usize].drop_last() == Seq::<usize>::empty());
    assert(product(seq![2usize]) == 2);
}

/// A model witness: the same matrix under a smaller limit is refused.
pub proof fn witness_matrix_refused()
    ensures
        outcome(seq![2usize, 3usize], 5) == Err(CardinalityFailure::ExceedsLimit),
{
    reveal_with_fuel(product, 4);
    assert(seq![2usize, 3usize].drop_last() == seq![2usize]);
    assert(product(seq![2usize, 3usize]) == product(seq![2usize]) * 3);
    assert(seq![2usize].drop_last() == Seq::<usize>::empty());
    assert(product(seq![2usize]) == 2);
}

}