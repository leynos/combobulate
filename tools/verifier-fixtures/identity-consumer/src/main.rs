//! An external consumer of the certified rank-one I64 view.
//!
//! This crate depends on `combobulate-identity` by path and calls only its
//! public names. It builds twice from the same source: as an ordinary Rust
//! binary, whose assertions are the executable witnesses, and under the pinned
//! `cargo-verus`, where the `proof` module's calls are checked against the
//! producer's exported contracts.
//!
//! The four-cell vector `[7, -3, 7, 0]` is the witness both builds share: it is
//! not palindromic, it repeats a value, and its second cell differs from its
//! first and its third, so a consumer that concluded the wrong thing about
//! index one would fail. The proof establishes success before indexing, then the
//! bound, then asserts the value — a proof that read index one without first
//! establishing the length would not verify.

use combobulate_identity::{
    I64Vector, VectorLimit, checked_i64_vector, identity_i64, read_i64, total_i64_vector,
};

/// The witness cells, whose second element is the value the proof establishes.
const CELLS: [i64; 4] = [7, -3, 7, 0];

/// The value at index one of [`CELLS`].
const SECOND: i64 = -3;

fn main() {
    // The ordinary run drives the same certified route the proof does:
    // `checked_i64_vector -> identity_i64 -> read_i64`, never the unverified
    // inherent `get`, so the two builds exercise one read body.
    let admitted = checked_i64_vector(&CELLS, CELLS.len()).expect("four cells fit a limit of four");
    let kept = identity_i64(admitted);
    assert_eq!(
        kept.len(),
        4,
        "the admitted view must report the four cells it was given"
    );
    assert_eq!(
        read_i64(kept, 1),
        Some(SECOND),
        "identity must keep the second cell at index one"
    );
    assert_eq!(
        kept.as_slice(),
        &CELLS,
        "identity must present the cells in their original order"
    );
    assert_eq!(
        checked_i64_vector(&CELLS, 3).err(),
        Some(VectorLimit::ExceedsLimit),
        "a limit of three must refuse a four-cell request"
    );
    assert_eq!(
        read_i64(total_i64_vector(&CELLS), 4),
        None,
        "a read one past the end must be absent"
    );
    println!(
        "{}",
        read_i64(kept, 1).expect("index one is in range")
    );
}

#[cfg(verus_keep_ghost)]
mod proof {
    //! The consumer's own proof, over the producer's exported contracts.
    //!
    //! Nothing here replaces a specification: every obligation is discharged by
    //! calling the producer's shipped operations and asserting what their
    //! contracts entitle this crate to conclude.

    use combobulate_identity::{
        I64Vector, VectorLimit, checked_i64_vector, identity_i64, read_i64, shape_of,
        total_i64_vector,
    };
    use vstd::prelude::*;

    verus! {

    /// The witness cells, re-stated inside the block because a constant declared
    /// outside a `verus!` block is invisible to the verifier.
    pub const WITNESS: [i64; 4] = [7i64, -3i64, 7i64, 0i64];

    /// Construction succeeds before anything is read, then the value is read.
    ///
    /// A consumer that indexed first and established the bound afterwards would
    /// not verify, which makes "success before reading" an obligation.
    pub fn reads_second() -> (r: Option<i64>)
        ensures r == Some(-3i64),
    {
        let admitted = checked_i64_vector(&WITNESS, 4);
        assert(admitted is Ok);
        let view = match admitted {
            Ok(view) => view,
            Err(_) => { panic!() }
        };
        assert(view@ == seq![7i64, -3i64, 7i64, 0i64]);
        assert(view@.len() == 4);
        let kept = identity_i64(view);
        assert(kept@ == view@);
        assert(kept@.len() == 4);
        let read = read_i64(kept, 1);
        assert(read == Some(-3i64));
        read
    }

    /// The rank-one shape of the witness is `[4]`, not a scalar and not `[0]`.
    ///
    /// A shape is a specification value, so this is a proof function: an exec
    /// function cannot return a `Seq`.
    pub proof fn the_witness_is_rank_one()
        ensures shape_of(seq![7i64, -3i64, 7i64, 0i64]) == seq![4usize],
    {
    }

    /// Every admitted view is preserved by identity, at every index.
    ///
    /// The premise is only that the argument was admitted, so this is the
    /// general claim rather than a statement about the one witness.
    pub fn identity_preserves_every_admitted_view(view: I64Vector<'_>) {
        let kept = identity_i64(view);
        assert(kept@ == view@);
    }

    /// Admission is exactly the length comparison, including the exact limit.
    pub fn admits(values: &[i64], limit: usize)
        requires values@.len() <= limit as int,
    {
        let admitted = checked_i64_vector(values, limit);
        assert(admitted is Ok);
    }

    /// A refusal names its variant, so a consumer can match on it.
    pub fn refuses(values: &[i64], limit: usize)
        requires values@.len() > limit as int,
    {
        let refused = checked_i64_vector(values, limit);
        assert(refused is Err);
        assert(refused == Err(VectorLimit::ExceedsLimit));
    }

    }
}
