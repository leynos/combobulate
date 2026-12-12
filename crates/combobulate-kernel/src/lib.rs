//! Target facts that checked rules must evaluate for the compilation target.
//!
//! The crate is `#![no_std]` without `alloc`: it may be compiled for a target
//! that has neither, and it must never substitute the host's pointer width for
//! the target's. Allocation can be admitted later only by an ADR-0010
//! amendment.
#![no_std]
#![deny(clippy::std_instead_of_core, clippy::alloc_instead_of_core)]

pub mod cardinality;
pub mod elementwise_add;

/// Bind Kani's vocabulary when the verifier compiles this crate.
///
/// Kani refuses a `#![no_std]` input that never names it, and the kernel is
/// compiled as a dependency of the proof subject in
/// `tools/verifier-fixtures/kani-kernel`, so the declaration is what makes it
/// a legal codegen subject for the AC-02 profile. It adds no dependency:
/// `cfg(kani)` is false in every ordinary build, no Cargo dependency edge is
/// created, and the workspace already declares `cfg(kani)` in its
/// `unexpected_cfgs` table. It replaces no production body, which is the
/// substitution technical design §17.7 forbids.
#[cfg(kani)]
extern crate kani;

/// Facts about the compilation target that checked rules must use.
///
/// ```
/// use combobulate_kernel::TargetFacts;
///
/// const BITS: u32 = TargetFacts::current().usize_bits();
/// assert_eq!(
///     BITS,
///     usize::BITS,
///     "the kernel reports the target's usize width"
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetFacts {
    /// Width of `usize` on the target, in bits.
    usize_bits: u32,
}

/// A target whose pointer width has no pinned proof coverage.
///
/// The runtime rules remain available on every target, because they are
/// checked arithmetic. What this type reports is that no pinned evidence
/// covers the width, so a consumer that needs certification refuses before
/// relying on the rule rather than substituting an unchecked checker.
///
/// ```
/// use combobulate_kernel::TargetFacts;
///
/// let facts = TargetFacts::current();
/// assert_eq!(
///     facts.proof_coverage().is_ok(),
///     facts.usize_bits() == TargetFacts::PINNED_PROOF_BITS,
///     "coverage is reported for exactly the pinned pointer width"
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsupportedTarget {
    /// Width of `usize` on the refused target, in bits.
    usize_bits: u32,
}

impl UnsupportedTarget {
    /// Width of `usize` on the refused target, in bits.
    #[must_use]
    pub const fn usize_bits(self) -> u32 { self.usize_bits }
}

impl TargetFacts {
    /// Facts for the target this crate is compiled for.
    #[must_use]
    pub const fn current() -> Self {
        Self {
            usize_bits: usize::BITS,
        }
    }

    /// Width of `usize` on the target, in bits.
    #[must_use]
    pub const fn usize_bits(self) -> u32 { self.usize_bits }
}

impl TargetFacts {
    /// The pointer width whose checked rules have pinned proof coverage.
    ///
    /// The value is tied to `spec/toolchain-profiles.json`'s target
    /// (`x86_64-unknown-linux-gnu`, 64-bit `usize`) by a root integration test,
    /// so a pin bump that changes the target fails there rather than silently
    /// widening the certified set. The Verus theorem covers 32-bit `usize` as
    /// well, but no 32-bit build, Kani run or hosted job exists (owner decision
    /// OD-2).
    pub const PINNED_PROOF_BITS: u32 = 64;

    /// Whether the checked rules for this target are covered by pinned evidence.
    ///
    /// # Errors
    ///
    /// Returns [`UnsupportedTarget`] naming the width it saw when no pinned
    /// evidence covers it. The runtime functions stay callable; this reports
    /// coverage, it does not disable the rule.
    ///
    /// ```
    /// use combobulate_kernel::{TargetFacts, UnsupportedTarget};
    ///
    /// let facts = TargetFacts::current();
    /// if let Err(unsupported) = facts.proof_coverage() {
    ///     assert_eq!(
    ///         unsupported.usize_bits(),
    ///         facts.usize_bits(),
    ///         "the refusal names the width it saw"
    ///     );
    /// }
    /// # let _: Option<UnsupportedTarget> = None;
    /// ```
    pub const fn proof_coverage(self) -> Result<(), UnsupportedTarget> {
        if self.usize_bits == Self::PINNED_PROOF_BITS {
            Ok(())
        } else {
            Err(UnsupportedTarget {
                usize_bits: self.usize_bits,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    //! Checks that the kernel reports the target pointer width.

    use super::{TargetFacts, UnsupportedTarget};

    #[test]
    fn current_reports_the_target_pointer_width() {
        assert_eq!(
            TargetFacts::current().usize_bits(),
            usize::BITS,
            "the kernel must report the target's usize width, not a host constant"
        );
    }

    #[test]
    fn coverage_is_reported_for_exactly_the_pinned_width() {
        assert_eq!(
            TargetFacts::current().proof_coverage(),
            Ok(()),
            "the repository's target is the pinned pointer width"
        );
        for bits in [16_u32, 32] {
            let facts = TargetFacts { usize_bits: bits };
            let refused = facts.proof_coverage();
            assert_eq!(
                refused,
                Err(UnsupportedTarget { usize_bits: bits }),
                "a {bits}-bit target has no pinned proof coverage"
            );
            assert_eq!(
                refused.map_err(UnsupportedTarget::usize_bits),
                Err(bits),
                "the refusal must name the width it saw"
            );
        }
        assert_eq!(
            TargetFacts { usize_bits: 64 }.proof_coverage(),
            Ok(()),
            "the pinned width is accepted even when built for another host"
        );
    }
}
