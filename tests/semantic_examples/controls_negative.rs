//! The always-failing control and the declaration rendering it relies on.
//!
//! `controls` carries the wrapping, perturbing and misreporting routes; this
//! module carries the route that never succeeds, the declaration rendering the
//! mismatch diagnostic uses, and the row that checks the reference rejects a
//! wrapped result.

use combobulate_reference::{Case, Judgement, Observed, Operand, evaluate};

use super::{
    controls::{golden, judge_recorded, observed_of, wrapping_sums},
    route::{Declared, NativeSequential, Observation, RouteUnderTest, render},
};

/// NC-5: a route that fails every case fails every value case.
///
/// This is TDD §17.2's always-`Err` witness: an implementation that never
/// succeeds cannot pass a success expectation, however plausible its failure.
#[test]
fn an_always_failing_route_fails_the_value_cases() {
    let failing = AlwaysFails;
    for id in ["EX89", "EX90", "EX91"] {
        let case = golden(id);
        let observation = failing.observe(&case.case);
        let observed = observed_of(&observation);
        let judgement = evaluate(&case.case).judge(&observed);
        assert!(
            matches!(judgement, Judgement::ErrorWhereValueExpected { .. }),
            "{id} requires a value, so an always-failing route must fail it, got {judgement}"
        );
    }
}

/// NC-5: the always-failing route is judged on what it actually reports.
///
/// The route answers `IntegerOverflow at position 0` whatever the case asks
/// for, so it agrees only with the case that requirement names, and every other
/// required-error case must fail with `ErrorMismatch`. Judging a separately
/// constructed error instead would show nothing about the adapter.
#[test]
fn an_always_failing_route_is_judged_on_its_own_observation() {
    let failing = AlwaysFails;
    let agreed = ["EX93"];
    for id in ["EX92", "EX93", "EX94", "EX95"] {
        let case = golden(id);
        let observed = observed_of(&failing.observe(&case.case));
        let judgement = evaluate(&case.case).judge(&observed);
        if agreed.contains(&id) {
            assert_eq!(
                judgement,
                Judgement::Agrees,
                "{id} requires IntegerOverflow at position 0, which is exactly what the route \
                 reports, so it must agree"
            );
        } else {
            assert!(
                matches!(judgement, Judgement::ErrorMismatch { .. }),
                "{id} must fail with an error mismatch, because the route reports the same \
                 failure for every case rather than the one {id} requires; got {judgement}"
            );
        }
    }
}

/// A route that reports the same failure for every case.
struct AlwaysFails;

impl RouteUnderTest for AlwaysFails {
    fn declared(&self, case: &Case) -> Declared { NativeSequential.declared(case) }

    fn observe(&self, _case: &Case) -> Observation {
        Observation::Refused {
            executor: combobulate::NativeExecutor::sequential().id(),
            observed: Observed::error_at("IntegerOverflow", 0),
        }
    }
}

/// The control's own declaration renders the way the production route does.
#[test]
fn a_declaration_renders_like_the_library_route() {
    let case = golden("EX89");
    let declared = NativeSequential.declared(&case.case);
    assert_eq!(
        declared.describe(),
        render(declared.executor, &declared.kernels),
        "the declaration's rendering must be the one the mismatch diagnostic uses"
    );
    assert_eq!(
        declared.describe(),
        "native.sequential [combobulate_kernel::elementwise_add::add_i64_into]",
        "an evaluable case declares the engine and the kernel its addition dispatches to"
    );
    let refused = NativeSequential.declared(&golden("EX94").case);
    assert_eq!(
        refused.describe(),
        "native.sequential",
        "a case refused at preparation declares no kernel"
    );
}

/// NC-1: the reference judges the wrapping sums differently from the contract.
#[test]
fn the_reference_disagrees_with_a_wrapping_result() {
    let case = golden("EX92");
    let judgement = judge_recorded(&case);
    assert!(
        judgement.is_agreement(),
        "the recorded expectation of EX92 must agree with the reference"
    );
    assert_ne!(
        evaluate(&case.case).judge(&Observed::Value(Operand::I64s(wrapping_sums(&case.case)))),
        Judgement::Agrees,
        "the wrapping sums must never agree with EX92's expectation"
    );
}
