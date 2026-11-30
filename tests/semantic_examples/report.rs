//! The route report: what the library did with every golden case.
//!
//! A replay that only says "pass" cannot show whether a case was executed on a
//! real route or merely agreed with the reference while no route existed. The
//! report makes that visible: one line per case, sorted by identifier, naming the
//! observation kind, the executor, the kernels, and the judgement.
//!
//! The rendered report is snapshotted, so a change to what the library does with
//! any case has to be accepted deliberately. The snapshot is paired with
//! semantic assertions, because a snapshot records a shape while the assertions
//! record the rule: the executed set, the refused set, and the fact that every
//! executed case names the SC-12 kernel.
//!
//! Nothing here reads the build profile, so the same report and the same
//! snapshot hold under both gate profiles (PROFILE-1).

use combobulate_reference::{Judgement, evaluate};
use insta::{assert_snapshot, with_settings};

use super::{
    decode::{DecodedCase, read_examples},
    replay::recorded_observation,
    route::{NativeSequential, Observation, RouteUnderTest},
};

/// One case's entry in the report.
struct Entry {
    /// The case identifier.
    id: String,
    /// The contract the case belongs to.
    contract: String,
    /// What the production route did.
    observation: Observation,
    /// How the reference judged it.
    judgement: Judgement,
}

/// Builds one entry per golden case, sorted by identifier.
fn entries() -> Vec<Entry> {
    let cases = read_examples().expect("the golden-case document must decode");
    let route = NativeSequential;
    let mut entries: Vec<Entry> = cases.iter().map(|case| entry_for(case, &route)).collect();
    entries.sort_by(|left, right| left.id.cmp(&right.id));
    entries
}

/// Builds one case's entry.
///
/// An unsupported case has no production observation to judge, so its judgement
/// is the recorded expectation judged against the reference alone. That is what
/// "reference only" means: the reference was checked, no route was.
fn entry_for(case: &DecodedCase, route: &NativeSequential) -> Entry {
    let verdict = evaluate(&case.case);
    let observation = route.observe(&case.case);
    let judged = match &observation {
        Observation::Ran { observed, .. } | Observation::Refused { observed, .. } => {
            verdict.judge(observed)
        }
        Observation::Unsupported | Observation::Panicked => {
            verdict.judge(&recorded_observation(case))
        }
    };
    Entry {
        id: case.case.id().to_owned(),
        contract: case.case.contract().to_owned(),
        observation,
        judgement: judged,
    }
}

impl Entry {
    /// Renders the entry as one report line.
    ///
    /// The columns are fixed so a reader can scan the observation kind, and the
    /// route follows it: `ran` and `refused` name what the library reported,
    /// while `reference-only` says no route exists and names none.
    fn render(&self) -> String {
        let route = match &self.observation {
            Observation::Ran { route, .. } => route.to_string(),
            Observation::Refused { executor, .. } => format!("{executor} (refused)"),
            Observation::Unsupported | Observation::Panicked => String::from("-"),
        };
        format!(
            "{} {} {:<14} {:<62} {}",
            self.id,
            self.contract,
            self.observation_kind(),
            route,
            self.judgement
        )
    }

    /// The observation kind, as the report spells it.
    fn observation_kind(&self) -> &'static str {
        match &self.observation {
            Observation::Ran { .. } => "ran",
            Observation::Refused { .. } => "refused",
            Observation::Unsupported => "reference-only",
            Observation::Panicked => "panicked",
        }
    }
}

/// Renders the whole report.
fn render_report() -> String {
    entries()
        .iter()
        .map(Entry::render)
        .collect::<Vec<String>>()
        .join("\n")
}

/// The route report, snapshotted and checked against the contract's rule.
#[test]
fn route_report() {
    let report = render_report();
    assert_report_rule(&report, &entries());
    with_settings!({ snapshot_path => "../snapshots" }, {
        assert_snapshot!("route_report", report);
    });
}

/// Asserts the rule the report must satisfy, independently of its rendering.
///
/// A snapshot records a shape; this records the claim. The executed set, the
/// refused set, and the kernel named by every executed case are each stated
/// here, so a snapshot accepted by mistake still fails this check.
fn assert_report_rule(report: &str, entries: &[Entry]) {
    assert_eq!(
        entries.len(),
        75,
        "the report must cover every golden case, or a case could be silently omitted"
    );
    assert!(
        report.lines().count() == entries.len(),
        "every entry must render exactly one line"
    );

    let executed: Vec<&str> = entries
        .iter()
        .filter(|entry| matches!(entry.observation, Observation::Ran { .. }))
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(
        executed,
        ["EX89", "EX90", "EX91", "EX92", "EX93"],
        "the executed set must be exactly SC-12's evaluable cases"
    );

    let refused: Vec<&str> = entries
        .iter()
        .filter(|entry| matches!(entry.observation, Observation::Refused { .. }))
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(
        refused,
        ["EX94", "EX95"],
        "the refused set must be exactly SC-12's shape disagreements"
    );

    assert_every_executed_case_names_the_kernel(entries);
    assert_no_case_panicked(entries);
    assert_every_judgement_agrees(entries);
}

/// Asserts each executed case reports the engine and the SC-12 kernel.
fn assert_every_executed_case_names_the_kernel(entries: &[Entry]) {
    for entry in entries {
        let Observation::Ran { route, .. } = &entry.observation else {
            continue;
        };
        assert_eq!(
            route.executor().name(),
            "native.sequential",
            "{} must run on the sequential engine",
            entry.id
        );
        let symbols: Vec<&str> = route
            .kernels()
            .iter()
            .map(|kernel| kernel.symbol())
            .collect();
        assert_eq!(
            symbols,
            ["combobulate_kernel::elementwise_add::add_i64_into"],
            "{} must name the verified SC-12 kernel",
            entry.id
        );
    }
}

/// Asserts no case panicked, which is never an agreement.
fn assert_no_case_panicked(entries: &[Entry]) {
    let panicked: Vec<&str> = entries
        .iter()
        .filter(|entry| matches!(entry.observation, Observation::Panicked))
        .map(|entry| entry.id.as_str())
        .collect();
    assert!(
        panicked.is_empty(),
        "no golden case may panic the production route: {panicked:?}"
    );
}

/// Asserts every entry that could be judged was, and that it agreed.
///
/// A reference-only entry in an unported family has no expectation to meet:
/// [`Judgement::NotEvaluated`] is the honest record of that, and it is never
/// counted as a pass. Every other entry — executed or refused — must agree.
fn assert_every_judgement_agrees(entries: &[Entry]) {
    for entry in entries {
        let is_unported = matches!(entry.judgement, Judgement::NotEvaluated);
        if is_unported {
            assert!(
                matches!(entry.observation, Observation::Unsupported),
                "{} has no expectation but a production route observed it, so its family must \
                 have been ported",
                entry.id
            );
            continue;
        }
        assert!(
            entry.judgement.is_agreement(),
            "{} must agree, got {}",
            entry.id,
            entry.judgement
        );
    }
}

/// The report marks only unported families as reference only.
#[test]
fn a_reference_only_entry_belongs_to_an_unported_family() {
    for entry in entries() {
        if matches!(entry.observation, Observation::Unsupported) {
            assert_ne!(
                entry.contract, "SC-12",
                "{} is reference only, but SC-12 has a production route",
                entry.id
            );
        }
    }
}

/// The reference-only count is the number of cases outside SC-12.
///
/// Stating it as a count rather than a set makes the report's own claim
/// checkable: 68 cases have no production route, and the report must say so for
/// exactly those.
#[test]
fn the_reference_only_count_is_every_case_outside_sc12() {
    let reference_only = entries()
        .iter()
        .filter(|entry| matches!(entry.observation, Observation::Unsupported))
        .count();
    assert_eq!(
        reference_only, 68,
        "68 of the 75 golden cases have no production route, so the report must mark exactly \
         those reference only"
    );
}
