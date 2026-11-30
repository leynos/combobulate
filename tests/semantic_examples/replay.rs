//! H-1 and H-3: every listed golden case is replayed and judged, and the list
//! is complete.
//!
//! Each golden case becomes one named `rstest` row, so a failure names the case
//! it belongs to rather than a row number. The rows are generated from one
//! `macro_rules!` list together with the [`LISTED`] constant, and a two-way
//! completeness test compares that constant with the document: a case cannot be
//! silently dropped from the replay, and an identifier cannot be invented.
//!
//! A case whose contract is not ported yet is listed in [`PENDING_CONTRACTS`]
//! instead. A pending case is never counted as passing — [`Verdict::is_evaluated`]
//! says so — because an unverified case is exactly what the replay exists to
//! expose.

use combobulate_reference::{Judgement, Observed, Operand, Scalar, evaluate};
use rstest::rstest;

use super::{
    decode::{DecodedCase, Expected, read_examples},
    route::{NativeSequential, Observation, RouteUnderTest, route_mismatch},
};

/// The contract families the reference does not port yet.
///
/// Every case of a family named here must appear in neither [`LISTED`] nor the
/// replay's rows, and every case of a family *not* named here must appear in
/// [`LISTED`]. The final EP-M4 commit empties this list.
pub(crate) const PENDING_CONTRACTS: &[&str] = &[
    "SC-01", "SC-02", "SC-03", "SC-04", "SC-05", "SC-06", "SC-07", "SC-08", "SC-09", "SC-10",
    "SC-11",
];

/// Declares the replay's case list and the identifiers it covers.
///
/// One list feeds both the `rstest` rows and [`LISTED`], so the two cannot
/// disagree. `rstest` 0.27 accepts the case description from an `ident`
/// metavariable, and `macro_rules!` expansion completes before the attribute is
/// parsed, which is what lets `#[case::ex89("EX89")]` come from a macro.
macro_rules! listed_cases {
    ($($case:ident => $id:literal),+ $(,)?) => {
        /// Every case identifier the replay lists, in document order.
        pub(crate) const LISTED: &[&str] = &[$($id),+];

        /// Replays one listed golden case and judges the production route.
        #[rstest]
        $(
            #[case::$case($id)]
        )+
        fn replays_contract_case(#[case] id: &str) {
            replay_one(id);
        }
    };
}

listed_cases! {
    ex89 => "EX89",
    ex90 => "EX90",
    ex91 => "EX91",
    ex92 => "EX92",
    ex93 => "EX93",
    ex94 => "EX94",
    ex95 => "EX95",
}

/// Replays one case: the reference against the record, then the route against
/// the reference.
///
/// The two comparisons are kept separate so a failure says which side is wrong.
/// The first is H-1 for this case: the reference must agree with the expectation
/// the document records, which is the only thing that makes it an oracle. The
/// second is the differential claim: the production route must agree with the
/// reference.
pub(crate) fn replay_one(id: &str) {
    let cases = read_examples().expect("the golden-case document must decode");
    let case = cases
        .iter()
        .find(|candidate| candidate.case.id() == id)
        .unwrap_or_else(|| panic!("{id} must appear in the golden-case document"));

    let verdict = evaluate(&case.case);
    assert!(
        verdict.is_evaluated(),
        "{id} belongs to a contract the reference must have ported by the time it is listed"
    );

    let recorded = recorded_observation(case);
    assert_eq!(
        verdict.judge(&recorded),
        Judgement::Agrees,
        "{id}: the reference must agree with the recorded expectation {recorded:?}"
    );

    let route = NativeSequential;
    let observation = route.observe(&case.case);
    assert_route_agrees(&route, case, &verdict, &observation);
}

/// Asserts that one route's observation agrees with the reference.
///
/// The route the library reported must equal the one the adapter declared —
/// otherwise the comparison proves nothing about the declared route — and the
/// observation must agree with the reference. An unsupported observation is not
/// a pass and is rejected here, because a listed case must run.
fn assert_route_agrees(
    route: &impl RouteUnderTest,
    case: &DecodedCase,
    verdict: &combobulate_reference::Verdict,
    observation: &Observation,
) {
    let id = case.case.id();
    let declared = route.declared(&case.case);
    assert_eq!(
        route_mismatch(&declared, observation),
        None,
        "{id}: the library must report the route the adapter declared"
    );
    match observation {
        Observation::Ran { observed, .. } | Observation::Refused { observed, .. } => {
            assert_eq!(
                verdict.judge(observed),
                Judgement::Agrees,
                "{id}: the route's observation {observed:?} must agree with the reference"
            );
        }
        Observation::Unsupported => {
            panic!("{id}: a listed case must run on the production route, not be reference only")
        }
        Observation::Panicked => panic!("{id}: the production route must not panic"),
    }
}

/// The recorded expectation, as an observation the reference can judge.
///
/// This is how H-1 is stated without letting a route define the expected side:
/// the document's own record becomes an `Observed`, and the reference's
/// `Verdict` — which only `evaluate` can produce — is what judges it.
pub(crate) fn recorded_observation(case: &DecodedCase) -> Observed {
    match &case.expected {
        Expected::Value(operand) => Observed::Value(operand.clone()),
        Expected::Error { code, position } => Observed::Error {
            code: code.clone(),
            position: *position,
        },
    }
}

/// H-3: the listed identifiers plus the pending families' cover the document.
///
/// Both directions are checked: a case in the document that is neither listed
/// nor pending would be silently unverified, and an identifier in `LISTED` that
/// the document does not hold would be a stale row.
#[test]
fn completeness_matches_the_document() {
    let cases = read_examples().expect("the golden-case document must decode");
    let diagnostics = completeness_diagnostics(&cases, LISTED, PENDING_CONTRACTS);
    assert!(
        diagnostics.is_empty(),
        "the replay's coverage must match the golden-case document exactly:\n{}",
        diagnostics.join("\n")
    );
}

/// Reports every way the listed and pending sets fail to cover the document.
///
/// Kept separate from the test so it can be exercised against a fixture list
/// with one extra and one missing identifier.
pub(crate) fn completeness_diagnostics(
    cases: &[DecodedCase],
    listed: &[&str],
    pending: &[&str],
) -> Vec<String> {
    let mut diagnostics = Vec::new();
    diagnostics.extend(duplicate_diagnostics(listed, "listed"));
    for case in cases {
        let id = case.case.id();
        if listed.contains(&id) {
            if pending.contains(&case.case.contract()) {
                diagnostics.push(format!(
                    "{id} is listed but its contract {} is pending",
                    case.case.contract()
                ));
            }
        } else if !pending.contains(&case.case.contract()) {
            diagnostics.push(format!(
                "{id} is neither listed nor in a pending contract family, so it is unverified"
            ));
        }
    }
    for id in listed {
        if !cases.iter().any(|case| case.case.id() == *id) {
            diagnostics.push(format!("{id} is listed but the document does not hold it"));
        }
    }
    diagnostics
}

/// Reports identifiers that appear more than once in `ids`.
fn duplicate_diagnostics(ids: &[&str], label: &str) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut duplicates = Vec::new();
    for id in ids {
        if seen.contains(id) {
            duplicates.push(format!("{id} appears more than once in the {label} set"));
        }
        seen.push(id);
    }
    duplicates
}

/// H-3 non-vacuity: an extra and a missing identifier are both reported.
#[test]
fn completeness_reports_missing_and_extra() {
    let cases = read_examples().expect("the golden-case document must decode");
    let mut listed: Vec<&str> = LISTED.to_vec();
    listed.push("EX999");
    listed.retain(|id| *id != "EX89");
    let diagnostics = completeness_diagnostics(&cases, &listed, PENDING_CONTRACTS);
    let joined = diagnostics.join("\n");
    assert!(
        joined.contains("EX89 is neither listed"),
        "a case dropped from the list must be reported: {joined}"
    );
    assert!(
        joined.contains("EX999 is listed but the document does not hold it"),
        "an identifier the document does not hold must be reported: {joined}"
    );
}

/// H-3 non-vacuity: a case listed under a pending family is reported.
#[test]
fn completeness_reports_a_listed_pending_case() {
    let cases = read_examples().expect("the golden-case document must decode");
    let mut listed: Vec<&str> = LISTED.to_vec();
    listed.push("EX21");
    let diagnostics = completeness_diagnostics(&cases, &listed, PENDING_CONTRACTS);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic
                .contains("EX21 is listed but its contract SC-01 is pending")),
        "listing a pending case would count it as verified, so it must be reported: \
         {diagnostics:?}"
    );
}

/// H-3 non-vacuity: a duplicated identifier is reported.
#[test]
fn completeness_reports_a_duplicate() {
    let cases = read_examples().expect("the golden-case document must decode");
    let mut listed: Vec<&str> = LISTED.to_vec();
    listed.push("EX89");
    let diagnostics = completeness_diagnostics(&cases, &listed, PENDING_CONTRACTS);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("EX89 appears more than once")),
        "a duplicated row must be reported: {diagnostics:?}"
    );
}

/// H-1: the reference agrees with every case it is asked to evaluate.
///
/// This is the whole document, not only the listed rows, so a ported family
/// cannot hide a disagreement behind an unlisted case. Pending families are
/// excluded because the reference states no expectation for them.
#[test]
fn the_reference_agrees_with_every_portable_case() {
    let cases = read_examples().expect("the golden-case document must decode");
    let mut checked = 0;
    for case in &cases {
        let verdict = evaluate(&case.case);
        if !verdict.is_evaluated() {
            continue;
        }
        checked += 1;
        assert_eq!(
            verdict.judge(&recorded_observation(case)),
            Judgement::Agrees,
            "{}: the reference must agree with the recorded expectation",
            case.case.id()
        );
    }
    assert!(
        checked > 0,
        "the reference ports at least SC-12, so this check must examine some case"
    );
}

/// The recorded expectation's own shape is preserved by the observation.
///
/// A lane and a scalar are different answers, so the adapter's `Observed` must
/// keep the distinction the document made.
#[test]
fn a_lane_expectation_stays_a_lane() {
    let cases = read_examples().expect("the golden-case document must decode");
    let case = cases
        .iter()
        .find(|candidate| candidate.case.id() == "EX89")
        .expect("EX89 must appear in the document");
    assert_eq!(
        recorded_observation(case),
        Observed::Value(Operand::I64s(vec![11, 22, 33])),
        "EX89 records a lane, and the observation must not flatten it to a scalar"
    );
    assert_ne!(
        recorded_observation(case),
        Observed::Value(Operand::Scalar(Scalar::I64(11))),
        "a one-element lane and a scalar are different answers"
    );
}
