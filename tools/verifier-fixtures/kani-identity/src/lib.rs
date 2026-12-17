//! Bounded Kani harnesses over the certified rank-one I64 view.
//!
//! The crate is a proof subject, not a product crate: it depends on
//! `combobulate-identity` by path and calls only its public functions, so each
//! harness checks what a downstream consumer links. `make kani-identity` runs
//! `cargo-kani kani` in this directory.
//!
//! Every harness bounds its slice to at most two cells and declares its
//! unwinding, because the certified slice is rank one and the unbounded claim is
//! Verus's. Each names the `kani::cover!` it must reach: an empty success, an
//! exact-limit success, an unequal ordered pair and a refusal. A harness passes
//! while a cover is unsatisfied, so the covers are what make these runs
//! non-vacuous.

#[cfg(kani)]
mod verification {
    //! The proof harnesses, one per promised observation.

    use combobulate_identity::{
        VectorLimit, checked_i64_vector, identity_i64, read_i64, total_i64_vector,
    };

    /// Reads one cell through the certified read the consumer's proof uses.
    ///
    /// The ordinary consumer and its Verus proof both call `read_i64`, so the
    /// harnesses call it too: the bounded check then exercises the same body the
    /// consumer links, not the unverified inherent `get`.
    fn read(view: combobulate_identity::I64Vector<'_>, index: usize) -> Option<i64> {
        read_i64(view, index)
    }

    /// Admission is the length comparison, from zero through two cells.
    ///
    /// The cells are symbolic, the length is symbolic within the bound, and the
    /// limit is fully symbolic, so the exact-limit case and both sides of it are
    /// all reachable. A refusal must happen exactly when the length exceeds the
    /// limit.
    #[kani::proof]
    #[kani::unwind(4)]
    fn admission_is_the_length_comparison() {
        let first = kani::any::<i64>();
        let second = kani::any::<i64>();
        let length = usize::from(kani::any::<u8>() % 3);
        let limit = kani::any::<usize>();
        let cells = [first, second];
        let observed = &cells[..length];

        let admitted = checked_i64_vector(observed, limit);

        assert_eq!(
            admitted.is_ok(),
            length <= limit,
            "admission must hold exactly when the cell count fits the limit"
        );
        match admitted {
            Ok(view) => {
                assert_eq!(
                    view.len(),
                    length,
                    "an admitted view must report the symbolic length"
                );
                assert_eq!(
                    read(view, 0),
                    observed.first().copied(),
                    "the first cell must read back as the input's first cell"
                );
            }
            Err(failure) => {
                assert_eq!(
                    failure,
                    VectorLimit::ExceedsLimit,
                    "a refusal must name the limit failure"
                );
            }
        }
        kani::cover!(length == 0 && admitted.is_ok(), "empty success");
        kani::cover!(length == limit && admitted.is_ok(), "exact limit");
        kani::cover!(length > limit, "refusal above the limit");
    }

    /// Identity preserves an ordered pair of symbolic cells.
    ///
    /// The harness drives the same certified route the consumer's ordinary run
    /// does: `checked_i64_vector -> identity_i64 -> read`. The two cells are
    /// independent, so an unequal ordered pair is reachable; the cover requires
    /// it, and reading index one must return the input's second cell rather than
    /// its first. That is what rejects a route that repeated one cell or swapped
    /// them.
    #[kani::proof]
    #[kani::unwind(4)]
    fn identity_preserves_an_ordered_pair() {
        let first = kani::any::<i64>();
        let second = kani::any::<i64>();
        let cells = [first, second];

        let admitted = checked_i64_vector(&cells, 2);
        assert_eq!(admitted.is_ok(), true, "two cells fit a limit of two");
        let view = match admitted {
            Ok(view) => view,
            Err(_) => panic!("the pair must be admitted"),
        };
        let kept = identity_i64(view);

        assert_eq!(kept.len(), 2, "the pair keeps both cells");
        assert_eq!(
            read(kept, 0),
            Some(first),
            "index zero must read the input's first cell"
        );
        assert_eq!(
            read(kept, 1),
            Some(second),
            "index one must read the input's second cell"
        );
        assert_eq!(
            read(kept, 2),
            None,
            "a read one past the pair must be absent"
        );
        kani::cover!(first != second, "an unequal ordered pair is reachable");
        kani::cover!(first == second, "a repeated pair is reachable");
    }

    /// The empty view is admitted at a zero limit and preserved.
    ///
    /// The zero limit is fully symbolic in the admission harness, but the empty
    /// pair is reached only when the length draw is zero there; this harness
    /// pins the empty case so its cover cannot depend on that draw.
    #[kani::proof]
    #[kani::unwind(2)]
    fn empty_view_is_admitted_at_zero() {
        let cells: [i64; 0] = [];

        let admitted = checked_i64_vector(&cells, 0);

        // A refusal would be a defect; stating it as a successful branch keeps
        // the harness total without an unreachable tail after an assertion.
        let view = match admitted {
            Ok(view) => view,
            Err(failure) => panic!("the empty view must be admitted, not {failure:?}"),
        };
        let kept = identity_i64(view);
        assert_eq!(kept.len(), 0, "the empty view has no cells");
        assert_eq!(read(kept, 0), None, "and no cell is readable");
        kani::cover!(kept.len() == 0, "the zero limit reaches the empty success");
    }

    /// A concrete wrong second value fails, and only that assertion.
    ///
    /// This is the plan's concrete negative witness, kept separate from the
    /// symbolic domain: the four-cell vector's second cell is `-3`, so asserting
    /// it is `7` must fail. The harness is expected to fail, and
    /// `scripts/check_kani_identity.py` decides that outcome from the log rather
    /// than from an exit status.
    #[kani::proof]
    #[kani::unwind(4)]
    fn wrong_second_value_is_rejected() {
        let cells = [7_i64, -3, 7, 0];

        let kept = identity_i64(total_i64_vector(&cells));

        assert_eq!(
            read(kept, 1),
            Some(7),
            "the seeded wrong expectation must fail this named assertion"
        );
    }
}
