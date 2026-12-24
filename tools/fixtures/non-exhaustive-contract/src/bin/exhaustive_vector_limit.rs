//! A downstream exhaustive match on [`VectorLimit`] must not compile.
//!
//! `VectorLimit` is `#[non_exhaustive]`, so a caller's match must tolerate a
//! refusal a later release adds. `tests/non_exhaustive_contract.rs` requires
//! this build to fail with E0004; a successful build would mean the attribute
//! had been dropped and downstream matches would break on the next release.
//!
//! The value arrives as a parameter rather than being constructed here,
//! deliberately: constructing a non-exhaustive enum variant is itself a
//! compile-time contract, and one binary states one contract.

#[cfg(nonexhaustive_contract)]
fn main() {
    use combobulate_identity::VectorLimit;

    fn describe(limit: VectorLimit) -> &'static str {
        match limit {
            VectorLimit::ExceedsLimit => "exceeds-limit",
        }
    }

    let _ = describe;
}

#[cfg(not(nonexhaustive_contract))]
fn main() {}
