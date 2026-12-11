//! Kani harnesses over the shipped kernel's public bodies.
//!
//! The crate is a proof subject, not a product crate: it depends on the kernel
//! by path and calls only its public functions, so each harness checks exactly
//! what a consumer links. `make kani` runs `cargo-kani kani` in this directory.
//!
//! No harness multiplies two symbolic extents. AC-02 scopes Kani to structural
//! harnesses and machine-width witnesses, and the unbounded product theorem is
//! Verus's (AC-01). Each harness bounds its slice length, declares its
//! unwinding explicitly, and names every `kani::cover!` it must reach, because
//! a harness passes while a cover is unsatisfied.

#[cfg(kani)]
mod verification {
    //! The proof harnesses, one per promised observation.

    use combobulate_kernel::cardinality::{
        CardinalityFailure, checked_cardinality, checked_cardinality_within,
    };
    use combobulate_kernel::elementwise_add::add_i64_into;

    /// A zero extent wins over every other extent and over the limit.
    ///
    /// The extents are fully symbolic and the zero is placed at a symbolic
    /// index, so the zero scan is checked for each position without ever
    /// multiplying two symbolic values. The covers name each position, a
    /// neighbouring extent at the largest value, and the zero limit, so a
    /// vacuous harness fails.
    #[kani::proof]
    #[kani::unwind(4)]
    fn zero_extent_wins() {
        let first = kani::any::<usize>();
        let second = kani::any::<usize>();
        let third = kani::any::<usize>();
        let limit = kani::any::<usize>();
        let index = usize::from(kani::any::<u8>() % 3);
        let mut extents = [first, second, third];
        extents[index] = 0;

        let result = checked_cardinality_within(&extents, limit);

        assert_eq!(
            result,
            Ok(0),
            "a zero extent must win over every other extent and the limit"
        );
        kani::cover!(index == 0, "the first extent can be the zero");
        kani::cover!(index == 1, "the middle extent can be the zero");
        kani::cover!(index == 2, "the last extent can be the zero");
        kani::cover!(
            extents[(index + 1) % 3] == usize::MAX,
            "a neighbour can be the largest extent"
        );
        kani::cover!(limit == 0, "the zero limit reaches the zero product");
    }

    /// The scalar is one cell exactly when the limit admits it.
    #[kani::proof]
    #[kani::unwind(1)]
    fn scalar_is_one() {
        let limit = kani::any::<usize>();

        let result = checked_cardinality_within(&[], limit);

        assert_eq!(
            result == Ok(1),
            limit >= 1,
            "the empty shape is one cell exactly when the limit admits it"
        );
        assert_eq!(
            result == Err(CardinalityFailure::ExceedsLimit),
            limit == 0,
            "the empty shape is refused exactly by a zero limit"
        );
        kani::cover!(result == Ok(1), "an admitting limit reaches the scalar");
        kani::cover!(
            result == Err(CardinalityFailure::ExceedsLimit),
            "the zero limit reaches the refusal"
        );
    }

    /// One extent is its own cardinality, admitted exactly when it fits.
    #[kani::proof]
    #[kani::unwind(2)]
    fn single_extent_is_identity() {
        let extent = kani::any::<usize>();
        let limit = kani::any::<usize>();

        let result = checked_cardinality_within(&[extent], limit);

        if extent <= limit {
            assert_eq!(
                result,
                Ok(extent),
                "an extent within the limit is its own cardinality"
            );
        } else {
            assert_eq!(
                result,
                Err(CardinalityFailure::ExceedsLimit),
                "an extent above the limit is refused"
            );
        }
        kani::cover!(extent == usize::MAX, "the largest extent is reachable");
        kani::cover!(extent == limit, "the inclusive boundary is reachable");
        kani::cover!(extent > limit, "a refusal is reachable");
        kani::cover!(extent == 0, "the empty frame is reachable");
    }

    /// Concrete machine-width witnesses at the target width.
    ///
    /// These are the cases a wrapping or zero-late body would get wrong. They
    /// are concrete rather than symbolic because a symbolic product is outside
    /// AC-02's scope; the exact acceptance value is checked, not only the
    /// success flag.
    #[kani::proof]
    #[kani::unwind(4)]
    fn overflow_witnesses() {
        const HALF: usize = 1 << (usize::BITS >> 1);

        assert_eq!(
            checked_cardinality(&[usize::MAX, 2]),
            Err(CardinalityFailure::ExceedsLimit),
            "the largest extent times two is refused"
        );
        assert_eq!(
            checked_cardinality(&[HALF, HALF]),
            Err(CardinalityFailure::ExceedsLimit),
            "two half-width factors overflow the target"
        );
        assert_eq!(
            checked_cardinality(&[HALF, HALF - 1]),
            Ok(HALF * (HALF - 1)),
            "that factor times one less is accepted with its exact value"
        );
        assert_eq!(
            checked_cardinality(&[usize::MAX, usize::MAX, 0]),
            Ok(0),
            "the zero extent wins over an overflowing prefix"
        );
    }

    /// The `checked_add` cross-check deferred by task 1.2.2 (OD-7).
    ///
    /// Two-element symbolic operands exercise the shipped two-pass addition:
    /// the success flag must agree with the I64 range of both positions, a
    /// success writes the exact sums, and a failure writes nothing.
    #[kani::proof]
    #[kani::unwind(3)]
    fn add_i64_into_cross_check() {
        let lhs = [kani::any::<i64>(), kani::any::<i64>()];
        let rhs = [kani::any::<i64>(), kani::any::<i64>()];
        let mut out = [0_i64; 2];

        let result = add_i64_into(&lhs, &rhs, &mut out);
        let in_range = lhs[0].checked_add(rhs[0]).is_some()
            && lhs[1].checked_add(rhs[1]).is_some();

        assert_eq!(
            result.is_ok(),
            in_range,
            "the addition succeeds exactly when both sums fit I64"
        );
        // Element-wise comparisons rather than array equality: an array
        // comparison compiles to `memcmp`, whose internal loop would then need
        // its own unwinding bound and obscure the kernel's loops.
        if in_range {
            assert_eq!(
                out[0],
                lhs[0].wrapping_add(rhs[0]),
                "a success publishes the first exact sum"
            );
            assert_eq!(
                out[1],
                lhs[1].wrapping_add(rhs[1]),
                "a success publishes the second exact sum"
            );
        } else {
            assert_eq!(out[0], 0, "a refusal must not publish the first position");
            assert_eq!(out[1], 0, "a refusal must not publish the second position");
        }
    }
}