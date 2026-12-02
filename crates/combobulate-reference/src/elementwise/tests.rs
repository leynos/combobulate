//! SC-12's reference addition, against inputs chosen to break a wrong one.
//!
//! Each case names the plausible incorrect implementation it rejects: a scan
//! that reports the *last* overflowing position, a check that lets the I64
//! boundaries fail, or an addition that wraps. Nothing here reuses the kernel's
//! technique, so a defect shared between them cannot make these cases agree.
//!
//! The cases are plain `#[test]` functions rather than `rstest` tables because
//! the crate declares no dependencies at all (OIB-1), so no test framework is
//! available to it. The table form is kept by looping one list inside a test,
//! which reports every case in one failure message.

use super::{RefFailure, elementwise_add};

/// One accepted row: two operand lanes and the sums they must produce.
struct SuccessCase {
    /// The left operand.
    lhs: &'static [i64],
    /// The right operand.
    rhs: &'static [i64],
    /// The sums the reference must return.
    expected: &'static [i64],
}

/// The rows a pointwise addition must satisfy.
const SUCCESS_CASES: &[SuccessCase] = &[
    SuccessCase {
        lhs: &[1, 2, 3],
        rhs: &[10, 20, 30],
        expected: &[11, 22, 33],
    },
    SuccessCase {
        lhs: &[],
        rhs: &[],
        expected: &[],
    },
    SuccessCase {
        lhs: &[i64::MAX],
        rhs: &[0],
        expected: &[i64::MAX],
    },
    SuccessCase {
        lhs: &[i64::MIN],
        rhs: &[0],
        expected: &[i64::MIN],
    },
    SuccessCase {
        lhs: &[i64::MAX, i64::MIN],
        rhs: &[i64::MIN, i64::MAX],
        expected: &[-1, -1],
    },
];

#[test]
fn equal_lengths_add_pointwise() {
    for case in SUCCESS_CASES {
        assert_eq!(
            elementwise_add(case.lhs, case.rhs),
            Ok(case.expected.to_vec()),
            "adding {:?} and {:?} must produce {:?}, including at both I64 boundaries",
            case.lhs,
            case.rhs,
            case.expected
        );
    }
}

#[test]
fn unequal_lengths_are_a_shape_failure() {
    let cases: [(&[i64], &[i64], usize, usize); 4] = [
        (&[1, 2, 3], &[1, 2], 3, 2),
        (&[1], &[1, 2], 1, 2),
        (&[], &[1], 0, 1),
        (&[1], &[], 1, 0),
    ];
    for (lhs, rhs, lhs_len, rhs_len) in cases {
        assert_eq!(
            elementwise_add(lhs, rhs),
            Err(RefFailure::Shape { lhs_len, rhs_len }),
            "a length disagreement between {lhs:?} and {rhs:?} must name both lengths and fail \
             before any sum is computed"
        );
    }
}

#[test]
fn the_least_overflowing_position_is_reported() {
    let cases: [(&[i64], &[i64], usize); 4] = [
        (&[i64::MAX], &[1], 0),
        (&[0, i64::MAX, 0], &[0, 1, 0], 1),
        (&[0, i64::MAX], &[0, 1], 1),
        (&[i64::MIN], &[-1], 0),
    ];
    for (lhs, rhs, position) in cases {
        assert_eq!(
            elementwise_add(lhs, rhs),
            Err(RefFailure::Overflow { position }),
            "adding {lhs:?} and {rhs:?} must report position {position}, the least one that \
             overflows under any scan order"
        );
    }
}

#[test]
fn two_overflowing_positions_report_the_earlier_one() {
    // A scanner that stops at the last candidate, or that reports the position
    // it drained its queue at, would answer 1 here.
    assert_eq!(
        elementwise_add(&[i64::MAX, i64::MAX], &[1, 1]),
        Err(RefFailure::Overflow { position: 0 }),
        "EX93's shape: the least of two overflowing positions is position 0"
    );
}

#[test]
fn a_shape_failure_is_reported_even_when_a_prefix_would_overflow() {
    // Length agreement is settled first, so a prefix that would overflow cannot
    // turn a shape disagreement into an overflow.
    assert_eq!(
        elementwise_add(&[i64::MAX, i64::MAX], &[1]),
        Err(RefFailure::Shape {
            lhs_len: 2,
            rhs_len: 1,
        }),
        "the length check must precede the sum, as SC-12 states"
    );
}

#[test]
fn the_failure_codes_and_positions_match_the_contract() {
    let shape = RefFailure::Shape {
        lhs_len: 2,
        rhs_len: 1,
    };
    let overflow = RefFailure::Overflow { position: 3 };
    assert_eq!(
        (shape.code(), shape.position()),
        ("ShapeAgreement", None),
        "a shape disagreement names its registered code and no position"
    );
    assert_eq!(
        (overflow.code(), overflow.position()),
        ("IntegerOverflow", Some(3)),
        "an overflow names its registered code and the position it reports"
    );
}
