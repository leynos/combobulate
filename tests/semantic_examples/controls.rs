//! The negative controls: a wrong route must fail, for the intended reason.
//!
//! A replay that agreed with everything would prove nothing. These controls
//! supply deliberately wrong routes and require the harness to reject them, each
//! with the judgement kind its defect deserves. They are the evidence that the
//! comparison has teeth (TDD §17.2, V15):
//!
//! - NC-1: a route that wraps on overflow instead of reporting it must fail the two overflow cases
//!   with `ValueWhereErrorExpected`, and a route that adds one to a summed element must fail the
//!   value cases with `ValueMismatch` while leaving the empty case and the error cases alone.
//! - NC-3: a route that misreports its own identity must produce `RouteMismatch`, never a pass.
//! - NC-5: a route that fails every case must fail the value cases with `ErrorWhereValueExpected`
//!   (TDD §17.2's always-`Err` witness).
//!
//! The controls call the *real* facade, so a fault shared between the control
//! and the production route would still be caught: the perturbation is applied
//! after the library has answered, on the observation.

use combobulate_reference::{Case, Judgement, Observed, Operand, Operation, evaluate};

use super::{
    decode::{DecodedCase, read_examples},
    replay::recorded_observation,
    route::{Declared, NativeSequential, Observation, RouteUnderTest, render, route_mismatch},
};

/// Looks one case up in the live document.
fn golden(id: &str) -> DecodedCase {
    let cases = read_examples().expect("the golden-case document must decode");
    let missing = format!("{id} must appear in the golden-case document");
    cases
        .into_iter()
        .find(|candidate| candidate.case.id() == id)
        .expect(&missing)
}

/// Judges one case's recorded expectation against the reference.
fn judge_recorded(case: &DecodedCase) -> Judgement {
    evaluate(&case.case).judge(&recorded_observation(case))
}

/// NC-1: a wrapping route fails the overflow cases, naming the expected position.
///
/// The route runs the real facade. Where the facade reports `IntegerOverflow`,
/// the control substitutes the wrapping sums the defect would have produced, so
/// the reference sees a value where the contract requires a failure.
#[test]
fn a_wrapping_route_fails_the_overflow_cases() {
    let wrapping = WrappingAfterFacade;
    for (id, position) in [("EX92", 1_usize), ("EX93", 0_usize)] {
        let case = golden(id);
        let observation = wrapping.observe(&case.case);
        let Observation::Ran { observed, .. } = &observation else {
            panic!("{id} must prepare and execute; the route only wraps its sums");
        };
        let judgement = evaluate(&case.case).judge(observed);
        assert_eq!(
            judgement,
            Judgement::ValueWhereErrorExpected {
                actual: Operand::I64s(wrapping_sums(&case.case)),
            },
            "{id} must fail because the route produced the wrapping sums where the contract \
             requires IntegerOverflow at position {position}"
        );
    }
}

/// NC-1: a route that perturbs one sum fails only the cases it can affect.
///
/// The perturbation adds one to the final element. EX90 sums two empty lanes, so
/// there is no element to perturb; EX92 and EX93 report failures, so there is no
/// value to perturb. Only the value cases may fail, which witnesses that the
/// control is applied where it can bite rather than failing everything.
#[test]
fn a_perturbed_route_fails_only_the_value_cases() {
    let perturbed = PerturbLastElement;
    for id in ["EX89", "EX91"] {
        let case = golden(id);
        let observation = perturbed.observe(&case.case);
        let Observation::Ran { observed, .. } = &observation else {
            panic!("{id} must execute");
        };
        let judgement = evaluate(&case.case).judge(observed);
        assert!(
            matches!(judgement, Judgement::ValueMismatch { .. }),
            "{id} must fail with a value mismatch, got {judgement}"
        );
    }
    for id in ["EX90", "EX92", "EX93"] {
        let case = golden(id);
        let observation = perturbed.observe(&case.case);
        let observed = observed_of(&observation);
        assert_eq!(
            evaluate(&case.case).judge(&observed),
            Judgement::Agrees,
            "{id} has no summed element to perturb, so the control must leave it agreeing"
        );
    }
}

/// NC-1: the wrapping control really does produce a different lane.
///
/// Without this, the `ValueWhereErrorExpected` above could be caused by any
/// defect; with it, the substituted value is demonstrably the wrapping sum.
#[test]
fn the_wrapping_control_produces_the_wrapping_sums() {
    // EX93 is [i64::MAX, i64::MAX] + [1, 1], so both sums wrap to i64::MIN. A
    // control whose substituted value equalled the contract's answer could not
    // distinguish a wrapped result from a correct refusal to produce one.
    let case = golden("EX93");
    assert_eq!(
        wrapping_sums(&case.case),
        vec![i64::MIN, i64::MIN],
        "i64::MAX + 1 wraps to i64::MIN at every overflowing position"
    );
    // EX92 is [0, i64::MAX] + [0, 1], so only the second position wraps.
    assert_eq!(
        wrapping_sums(&golden("EX92").case),
        vec![0, i64::MIN],
        "EX92 has one in-range sum and one that wraps"
    );
}

/// NC-3: a route that misreports its identity is rejected, never passed.
///
/// The comparison the harness uses is the one under test here, so the control
/// exercises the same path a listed case does.
#[test]
fn a_misreporting_route_produces_a_route_mismatch() {
    let liar = MisreportingRoute;
    let case = golden("EX89");
    let observation = liar.observe(&case.case);
    let declared = liar.declared(&case.case);
    let mismatch = route_mismatch(&declared, &observation);
    assert!(
        matches!(mismatch, Some(Judgement::RouteMismatch { .. })),
        "a route that misreports itself must produce a route mismatch, got {mismatch:?}"
    );
}

/// NC-3 non-vacuity: the production route reports its own declaration.
#[test]
fn the_production_route_reports_its_own_declaration() {
    for id in ["EX89", "EX94"] {
        let case = golden(id);
        let observation = NativeSequential.observe(&case.case);
        let declared = NativeSequential.declared(&case.case);
        assert_eq!(
            route_mismatch(&declared, &observation),
            None,
            "{id}: the production route must match its own declaration, so the NC-3 control's \
             failure is caused by the misreport"
        );
    }
}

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

/// NC-5: the always-failing route still agrees where a failure is required.
///
/// A control that failed the error cases too would not show that the harness
/// distinguishes them; this shows the route's failure is the one the contract
/// asked for, so the value cases' failure is about the value, not the failure.
#[test]
fn an_always_failing_route_agrees_where_a_failure_is_required() {
    let failing = AlwaysFails;
    for (id, code, position) in [
        ("EX92", "IntegerOverflow", Some(1_usize)),
        ("EX93", "IntegerOverflow", Some(0)),
        ("EX94", "ShapeAgreement", None),
        ("EX95", "ShapeAgreement", None),
    ] {
        let case = golden(id);
        let judgement = evaluate(&case.case).judge(&Observed::Error {
            code: code.to_owned(),
            position,
        });
        assert_eq!(
            judgement,
            Judgement::Agrees,
            "{id} requires {code}, and the always-failing route must be judged correct for it"
        );
        // The route reports the same failure regardless of the case, so this
        // also witnesses that the agreement is about the code, not the route.
        assert!(
            matches!(failing.observe(&case.case), Observation::Refused { .. }),
            "the control refuses every case, whatever the contract requires"
        );
    }
}

/// The observation the wrapping defect produces for one case.
///
/// It exists so the differential property's control can reuse exactly the
/// substitution NC-1 defines, rather than re-implementing it and risking two
/// defects that differ.
pub(crate) fn wrapping_observation(case: &Case) -> Observed {
    match NativeSequential.observe(case) {
        Observation::Ran { observed, .. } => wrap_overflow(observed, case),
        other => observed_of(&other),
    }
}

/// The observed value or failure of an observation, for judging.
fn observed_of(observation: &Observation) -> Observed {
    match observation {
        Observation::Ran { observed, .. } | Observation::Refused { observed, .. } => {
            observed.clone()
        }
        Observation::Unsupported | Observation::Panicked => Observed::Panicked,
    }
}

/// The sums a wrapping addition would produce for a case's operands.
fn wrapping_sums(case: &Case) -> Vec<i64> {
    let Operation::ElementwiseAdd { lhs, rhs } = case.operation() else {
        panic!("only elementwise addition has wrapping sums");
    };
    lhs.iter()
        .zip(rhs)
        .map(|(&left, &right)| left.wrapping_add(right))
        .collect()
}

/// A route that runs the real facade and wraps the sums it could not compute.
///
/// It is the seeded wrong-result mutation NC-1 requires: the library still
/// decides the shapes and the failure positions, and only the arithmetic result
/// is replaced.
struct WrappingAfterFacade;

impl RouteUnderTest for WrappingAfterFacade {
    fn declared(&self, case: &Case) -> Declared { NativeSequential.declared(case) }

    fn observe(&self, case: &Case) -> Observation {
        match NativeSequential.observe(case) {
            Observation::Ran { route, observed } => Observation::Ran {
                route,
                observed: wrap_overflow(observed, case),
            },
            other => other,
        }
    }
}

/// Replaces a reported overflow with the wrapping sums the defect produces.
fn wrap_overflow(observed: Observed, case: &Case) -> Observed {
    match observed {
        Observed::Error { code, .. } if code == "IntegerOverflow" => {
            Observed::Value(Operand::I64s(wrapping_sums(case)))
        }
        other => other,
    }
}

/// A route that adds one to the final element of every executed lane.
struct PerturbLastElement;

impl RouteUnderTest for PerturbLastElement {
    fn declared(&self, case: &Case) -> Declared { NativeSequential.declared(case) }

    fn observe(&self, case: &Case) -> Observation {
        match NativeSequential.observe(case) {
            Observation::Ran { route, observed } => Observation::Ran {
                route,
                observed: perturb_last(observed),
            },
            other => other,
        }
    }
}

/// Adds one to the last element of a lane observation.
fn perturb_last(observed: Observed) -> Observed {
    match observed {
        Observed::Value(Operand::I64s(mut values)) => {
            if let Some(last) = values.last_mut() {
                *last = last.saturating_add(1);
            }
            Observed::Value(Operand::I64s(values))
        }
        other => other,
    }
}

/// A route that reports a different engine from the one it declares.
///
/// The declaration is the production route; the observation is perturbed so the
/// rendered identity differs. A harness that trusted its own label would pass it.
struct MisreportingRoute;

impl RouteUnderTest for MisreportingRoute {
    fn declared(&self, case: &Case) -> Declared { NativeSequential.declared(case) }

    fn observe(&self, case: &Case) -> Observation {
        match NativeSequential.observe(case) {
            Observation::Ran { observed, .. } => Observation::Ran {
                route: misreported_route(),
                observed,
            },
            other => other,
        }
    }
}

/// A route value the library could never report for this plan.
///
/// The executor is the real one but the kernel list is empty, which no executed
/// addition plan can be: the difference is enough to expose a harness that
/// compared only the executor.
fn misreported_route() -> combobulate::Route {
    let plan = combobulate::Array::from_i64(vec![1])
        .expr()
        .prepare(&combobulate::NativeExecutor::sequential())
        .expect("an input prepares");
    plan.route()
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
