//! The replay's behaviour described for a reader of the report.
//!
//! The scenarios state what a person relying on the report needs to be true: an
//! executed case names the engine and the kernel that ran, a shape disagreement
//! is refused before any kernel is chosen, and a case with no production route is
//! never counted as passing. The steps assert observation kinds and identities,
//! never rendered text, so a wording change in the report cannot make a scenario
//! pass or fail.
//!
//! The negative controls stay as `rstest` tests: they exist to show the harness
//! has teeth, which is a property of the tests rather than a behaviour a reader
//! of the report observes.

use combobulate_reference::{Judgement, evaluate};
use combobulate_test_macros::allow_fixture_expansion_lints;
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

use super::{
    decode::{DecodedCase, read_examples},
    replay::recorded_observation,
    route::{NativeSequential, Observation, RouteUnderTest},
};

/// The scenario's world: the case under test and what the replay observed.
#[derive(Debug, Default)]
struct World {
    /// The golden case named by the `Given` step.
    case: Option<DecodedCase>,
    /// What the production route did with it.
    observation: Option<Observation>,
}

/// Supplies the scenario's world.
#[allow_fixture_expansion_lints]
#[fixture]
fn world() -> World { World::default() }

#[given("the golden case \"EX89\"")]
fn a_value_case(world: &mut World) { world.case = Some(golden("EX89")); }

#[given("the golden case \"EX94\"")]
fn a_refused_case(world: &mut World) { world.case = Some(golden("EX94")); }

#[given("the golden case \"EX21\"")]
fn an_unrouted_case(world: &mut World) { world.case = Some(golden("EX21")); }

#[when("the case is replayed on the native sequential route")]
fn replay(world: &mut World) {
    let case = world.case.as_ref().expect("the Given step must run first");
    world.observation = Some(NativeSequential.observe(&case.case));
}

#[then("the reference accepts the route's outcome")]
fn reference_accepts_the_route(world: &World) {
    let case = case_of(world);
    let observed = match observation_of(world) {
        Observation::Ran { observed, .. } | Observation::Refused { observed, .. } => observed,
        other => panic!("the route must produce a value or a refusal, got {other:?}"),
    };
    assert_eq!(
        evaluate(&case.case).judge(observed),
        Judgement::Agrees,
        "{}: the reference must accept what the route reported",
        case.case.id()
    );
}

#[then("the reference accepts the recorded expectation")]
fn reference_accepts_the_record(world: &World) {
    let case = case_of(world);
    let verdict = evaluate(&case.case);
    if !verdict.is_evaluated() {
        // A family the reference does not port yet states no expectation at
        // all. That is not acceptance and not rejection, and the replay counts
        // it as unverified; once the family is ported this branch is dead and
        // the assertion below is the whole step.
        assert!(
            super::replay::PENDING_CONTRACTS.contains(&case.case.contract()),
            "{}: the reference has no verdict, so its contract must be one it has not ported",
            case.case.id()
        );
        return;
    }
    assert_eq!(
        verdict.judge(&recorded_observation(case)),
        Judgement::Agrees,
        "{}: the reference must agree with the recorded expectation",
        case.case.id()
    );
}

#[then("the report records an executed observation on executor \"native.sequential\"")]
fn reports_executed_on_native(world: &World) {
    match observation_of(world) {
        Observation::Ran { route, .. } => assert_eq!(
            route.executor().name(),
            "native.sequential",
            "an executed case must name the engine that ran it"
        ),
        other => panic!("the report must record an executed observation, got {other:?}"),
    }
}

#[then("the report records a refused observation on executor \"native.sequential\"")]
fn reports_refused_on_native(world: &World) {
    match observation_of(world) {
        Observation::Refused { executor, .. } => assert_eq!(
            executor.name(),
            "native.sequential",
            "a refused case must name the engine that refused it"
        ),
        other => panic!("the report must record a refused observation, got {other:?}"),
    }
}

#[then("the report records an unsupported observation")]
fn reports_unsupported(world: &World) {
    assert!(
        matches!(observation_of(world), Observation::Unsupported),
        "a case with no production route must be recorded as unsupported, not as a pass"
    );
}

#[then("the report names kernel \"combobulate_kernel::elementwise_add::add_i64_into\"")]
fn names_the_kernel(world: &World) {
    match observation_of(world) {
        Observation::Ran { route, .. } => {
            let symbols: Vec<&str> = route
                .kernels()
                .iter()
                .map(|kernel| kernel.symbol())
                .collect();
            assert_eq!(
                symbols,
                ["combobulate_kernel::elementwise_add::add_i64_into"],
                "an executed addition must name the verified kernel it dispatched to"
            );
        }
        other => panic!("only an executed case names a kernel, got {other:?}"),
    }
}

#[then("the report names no kernel")]
fn names_no_kernel(world: &World) {
    assert!(
        !matches!(observation_of(world), Observation::Ran { .. }),
        "a refused case never selected a kernel, so the report must name none"
    );
}

/// Looks one golden case up in the live document.
fn golden(id: &str) -> DecodedCase {
    let cases = read_examples().expect("the golden-case document must decode");
    cases
        .into_iter()
        .find(|candidate| candidate.case.id() == id)
        .unwrap_or_else(|| panic!("{id} must appear in the golden-case document"))
}

/// The case the `Given` step selected.
fn case_of(world: &World) -> &DecodedCase {
    world
        .case
        .as_ref()
        .expect("the Given step must run before any Then step")
}

/// The observation the `When` step recorded.
fn observation_of(world: &World) -> &Observation {
    world
        .observation
        .as_ref()
        .expect("the When step must run before any Then step")
}

#[scenario(
    path = "tests/features/semantic_examples.feature",
    name = "An executed case reports the route that ran"
)]
fn an_executed_case_reports_the_route(world: World) {
    assert!(
        world.observation.is_some(),
        "every Then step depends on the When step recording an observation"
    );
}

#[scenario(
    path = "tests/features/semantic_examples.feature",
    name = "A shape disagreement is refused before any kernel is chosen"
)]
fn a_shape_disagreement_is_refused(world: World) {
    assert!(
        world.observation.is_some(),
        "every Then step depends on the When step recording an observation"
    );
}

#[scenario(
    path = "tests/features/semantic_examples.feature",
    name = "A case without a production route is reference only"
)]
fn a_case_without_a_route_is_reference_only(world: World) {
    assert!(
        world.observation.is_some(),
        "every Then step depends on the When step recording an observation"
    );
}
