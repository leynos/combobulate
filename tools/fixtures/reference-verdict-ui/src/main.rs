//! A downstream program that tries to forge the oracle's expected value.
//!
//! OIB-4 says a `Verdict` can only be produced by `combobulate_reference::evaluate`.
//! This file states the one way a caller could try to bypass that: the crate's
//! own constructor. The build failure is the evidence that it is unreachable from
//! outside the crate, and the test that owns this file requires the diagnostic to
//! be the privacy error rather than an unrelated one.
//!
//! The file is deliberately not built by any other target.

use combobulate_reference::{Case, Operation, Verdict, evaluate};

fn main() {
    let case = Case::new(
        "UI-1".to_owned(),
        "SC-12".to_owned(),
        Operation::ElementwiseAdd {
            lhs: Vec::new(),
            rhs: Vec::new(),
        },
    );

    // Allowed: the one route OIB-4 leaves open.
    let _evaluated: Verdict = evaluate(&case);

    // Forbidden: the crate-private constructor. This line must not compile.
    let _forged = Verdict::new();
}
