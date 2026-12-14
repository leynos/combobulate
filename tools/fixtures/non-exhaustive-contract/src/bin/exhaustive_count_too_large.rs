//! A downstream construction of [`Failure::CountTooLarge`] must not compile.
//!
//! The variant is `#[non_exhaustive]` like its siblings, so a caller may not
//! write one field by field: a later release may add a field, and the caller's
//! expression would then be wrong for a reason it could not see.
//! `tests/non_exhaustive_contract.rs` requires this build to fail with E0639.

#[cfg(nonexhaustive_contract)]
fn main() {
    use combobulate::Failure;

    let _ = Failure::CountTooLarge { rank: 2 };
}

#[cfg(not(nonexhaustive_contract))]
fn main() {}
