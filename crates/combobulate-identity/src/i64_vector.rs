//! The rank-one I64 view, its checked constructor, and the identity operation.
//!
//! The module states the whole certified slice in one place so the executable
//! bodies and the contracts that govern them cannot drift: every function here
//! is plain Rust, and its specification is a `cfg_attr`-gated attribute on the
//! same item. The `verus!` block at the end of the file holds only specification
//! material: the exported `View` implementation and the lemmas a consumer
//! needs — which is erased from every ordinary build.
//!
//! Three facts are certified, and each has a negative control elsewhere in the
//! repository:
//!
//! - **Construction.** `checked_i64_vector(values, limit)` succeeds exactly when `values.len() <=
//!   limit`, and its view on success is the caller's sequence. A refusal names
//!   [`VectorLimit::ExceedsLimit`] and publishes no handle.
//! - **Observation.** `read_i64` is the certified read: inside the view it yields `Some` of the
//!   cell at the index and outside it `None`. The inherent `len`, `get` and `as_slice` are
//!   ordinary-Rust accessors; cells stay private.
//! - **Execution.** `identity_i64` returns a view whose cells are the operand's cells, at every
//!   index, in order. It is catalogue operation V032.
//!
//! The contracts are written for a consumer crate, so they mention only
//! exported names: the view goes through `View`, never through a field.

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Why a collection was refused.
///
/// The variants are the whole refusal set for this release: there is one way to
/// fail, and it says which. The type is `#[non_exhaustive]` because a later
/// release will add a refusal rather than because this one has an unused arm.
///
/// ```
/// use combobulate_identity::{VectorLimit, checked_i64_vector};
///
/// let refused = checked_i64_vector(&[1, 2, 3], 2);
/// assert_eq!(
///     refused.err(),
///     Some(VectorLimit::ExceedsLimit),
///     "three cells do not fit a limit of two"
/// );
/// ```
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorLimit {
    /// The cell count exceeds the caller's inclusive limit.
    ExceedsLimit,
}

impl core::fmt::Display for VectorLimit {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ExceedsLimit => formatter.write_str("the vector is longer than its limit"),
        }
    }
}

impl core::error::Error for VectorLimit {}

/// An immutable rank-one view over typed I64 cells.
///
/// A view borrows the cells it describes and never copies them. Its length is
/// the number of cells, which is also its single axis extent, so an empty view
/// has shape `[0]` and no cells. The cells are private: ordinary Rust reads
/// them through [`I64Vector::len`], [`I64Vector::get`] or [`I64Vector::as_slice`];
/// a proof reads a cell through the exported [`read_i64`] contract.
///
/// ```
/// use combobulate_identity::checked_i64_vector;
///
/// let cells = [7_i64, -3, 7, 0];
/// let view = checked_i64_vector(&cells, 4).expect("four cells fit a limit of four");
/// assert_eq!(view.len(), 4, "the view reports one cell per element");
/// assert_eq!(view.get(1), Some(-3), "the cells keep their order");
/// ```
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub struct I64Vector<'a> {
    /// The cells, borrowed for the view's whole life.
    ///
    /// `pub(crate)` so the exported contract module can state the view over the
    /// field it is about. A caller outside this crate still cannot read it: the
    /// whole point of the exported `View` is that a consumer proves through the
    /// model rather than through representation.
    pub(crate) values: &'a [i64],
}

impl<'a> I64Vector<'a> {
    /// The cells as a slice.
    ///
    /// The slice borrows the caller's own buffer, so this reads without
    /// copying. It is the plain-Rust observation route; a proof about the
    /// cells goes through the exported spec view instead, because Verus does
    /// not verify an inherent method declared outside its own block.
    ///
    /// ```
    /// use combobulate_identity::checked_i64_vector;
    ///
    /// let cells = [42_i64];
    /// let view = checked_i64_vector(&cells, 1).expect("one cell fits");
    /// assert_eq!(
    ///     view.as_slice().as_ptr(),
    ///     cells.as_ptr(),
    ///     "the view shares the caller's buffer instead of copying it"
    /// );
    /// ```
    #[must_use]
    pub const fn as_slice(&self) -> &'a [i64] { self.values }

    /// The number of cells.
    ///
    /// ```
    /// use combobulate_identity::checked_i64_vector;
    ///
    /// let view = checked_i64_vector(&[], 0).expect("the empty view fits zero");
    /// assert_eq!(view.len(), 0, "an empty view has no cells");
    /// assert!(view.is_empty(), "and it reports itself empty");
    /// ```
    #[must_use]
    pub const fn len(&self) -> usize { self.values.len() }

    /// Whether the view holds no cells.
    ///
    /// ```
    /// use combobulate_identity::checked_i64_vector;
    ///
    /// let view = checked_i64_vector(&[7_i64], 1).expect("one cell fits");
    /// assert!(!view.is_empty(), "a singleton is not empty");
    /// ```
    #[must_use]
    pub const fn is_empty(&self) -> bool { self.values.is_empty() }

    /// The cell at `index`, or `None` when `index` is outside the view.
    ///
    /// ```
    /// use combobulate_identity::checked_i64_vector;
    ///
    /// let cells = [7_i64, -3, 7, 0];
    /// let view = checked_i64_vector(&cells, 4).expect("four cells fit");
    /// assert_eq!(view.get(3), Some(0), "the last cell is readable");
    /// assert_eq!(view.get(4), None, "one past the end is absent");
    /// ```
    #[must_use]
    pub fn get(&self, index: usize) -> Option<i64> { self.values.get(index).copied() }
}

/// Wraps `values` as a rank-one view, whatever their length.
///
/// The total constructor exists for a caller that already knows its length is
/// admissible — a slice it built itself, or storage whose extent came from a
/// checked source. It cannot fail, so a consumer that wants the checked
/// boundary at run time calls [`checked_i64_vector`] instead.
///
/// ```
/// use combobulate_identity::total_i64_vector;
///
/// let cells = [1_i64, 2, 3];
/// let view = total_i64_vector(&cells);
/// assert_eq!(view.len(), 3, "the total constructor keeps every cell");
/// ```
#[must_use]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@ == values@))]
pub const fn total_i64_vector(values: &[i64]) -> I64Vector<'_> { I64Vector { values } }

/// Admits `values` as a rank-one view when it fits `limit` cells.
///
/// The predicate is the rank-one form of the repository's cardinality policy: a
/// shape of one extent is its own product, the product is compared against the
/// inclusive limit, and a count above it is refused rather than truncated. An
/// empty slice has zero cells, which fits any limit including zero: the
/// admission decision is exactly `values.len() <= limit`.
///
/// # Errors
///
/// Returns [`VectorLimit::ExceedsLimit`] when the cell count is greater than
/// `limit`. Nothing is published then: the caller gets the refusal, not a
/// partial view.
///
/// # Examples
///
/// ```
/// use combobulate_identity::{VectorLimit, checked_i64_vector};
///
/// let cells = [7_i64, -3, 7, 0];
/// assert!(
///     checked_i64_vector(&cells, 4).is_ok(),
///     "the exact limit admits"
/// );
/// assert_eq!(
///     checked_i64_vector(&cells, 3).err(),
///     Some(VectorLimit::ExceedsLimit),
///     "one below the cell count refuses"
/// );
/// assert!(checked_i64_vector(&[], 0).is_ok(), "nothing fits zero");
/// ```
#[cfg_attr(
    verus_keep_ghost,
    verus_spec(r =>
        ensures
            (values@.len() <= limit as int) <==> r is Ok,
            r is Ok ==> r->Ok_0@ == values@,
            r is Err ==> r->Err_0 == VectorLimit::ExceedsLimit,
    )
)]
pub const fn checked_i64_vector(
    values: &[i64],
    limit: usize,
) -> Result<I64Vector<'_>, VectorLimit> {
    if values.len() <= limit {
        Ok(I64Vector { values })
    } else {
        Err(VectorLimit::ExceedsLimit)
    }
}

/// Catalogue operation V032 over a rank-one I64 view: the view, unchanged.
///
/// The operation returns the operand itself rather than a node or a copy, which
/// is what V032's "shares the input handle; no evaluation or copy" requires. A
/// consumer reads the result's cells with [`I64Vector::get`] in ordinary Rust
/// or [`read_i64`] in a proof through the exported view.
///
/// # Examples
///
/// ```
/// use combobulate_identity::{checked_i64_vector, identity_i64};
///
/// let cells = [7_i64, -3, 7, 0];
/// let view = checked_i64_vector(&cells, 4).expect("four cells fit");
/// let kept = identity_i64(view);
/// assert_eq!(
///     kept.as_slice().as_ptr(),
///     cells.as_ptr(),
///     "identity shares the operand's buffer"
/// );
/// assert_eq!(kept.get(1), Some(-3), "and keeps every cell in place");
/// ```
#[must_use]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@ == view@))]
pub const fn identity_i64(view: I64Vector<'_>) -> I64Vector<'_> { view }

/// Reads the cell at `index`, or reports it absent when outside the view.
///
/// This is the certified read: it is a free function so its contract travels
/// with it into a consumer crate, which an inherent method's cannot — Verus
/// ignores a method declared outside its own block, so a consumer calling
/// [`I64Vector::get`] would have no specification to rely on. The inherent
/// method remains the ergonomic route for ordinary Rust; a proof reads through
/// this one.
///
/// # Examples
///
/// ```
/// use combobulate_identity::{read_i64, total_i64_vector};
///
/// let cells = [7_i64, -3, 7, 0];
/// let view = total_i64_vector(&cells);
/// assert_eq!(read_i64(view, 1), Some(-3), "index one is the second cell");
/// assert_eq!(read_i64(view, 4), None, "one past the end is absent");
/// ```
#[must_use]
// The guard bounds the only index, and Verus discharges that bound as part of
// this function's contract, so the indexed read is total rather than unchecked.
// `slice::get` would avoid the lint, but it is not a stable `const fn` and vstd
// carries no specification for it, so the proof could not use it; the kernel's
// own loop bodies take the same indexed, guard-bounded, expected form.
#[expect(
    clippy::indexing_slicing,
    reason = "the guard bounds the index and Verus discharges that bound"
)]
#[cfg_attr(
    verus_keep_ghost,
    verus_spec(r => ensures
        (index as int) < view@.len() ==> r == Some(view@[index as int]),
        (index as int) >= view@.len() ==> r is None,
    )
)]
pub const fn read_i64(view: I64Vector<'_>, index: usize) -> Option<i64> {
    if index < view.values.len() {
        Some(view.values[index])
    } else {
        None
    }
}

#[cfg(verus_keep_ghost)]
verus! {

impl<'a> View for I64Vector<'a> {
    type V = Seq<i64>;

    closed spec fn view(&self) -> Seq<i64> { self.values@ }
}
}
