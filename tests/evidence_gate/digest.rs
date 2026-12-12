//! Enumerate the product, hash the canonical stream, and run the controls.
//!
//! The digest is one SHA-256 over every state's `(values, level, sorted
//! reasons)` line, in domain product order. The Python gate emits the same
//! stream from the production rules; a replay that reproduces the digest has
//! classified every state, and one that does not has disagreed somewhere the
//! digest cannot hide. The hash itself lives in `sha256`, whose standard-vector
//! tests run beside this replay's tests.

use serde_json::Value;

use super::{
    model::{Rules, parse},
    sha256::{Sha256, hex},
};

/// The committed digest fixture.
const FIXTURE: &str = include_str!("../../scripts/tests/fixtures/evidence_gate_digest.json");
/// The committed rule table.
const RULES: &str = include_str!("../../scripts/tests/fixtures/evidence_gate_rules.json");

/// Return the rule table parsed from the committed fixture.
pub fn rules() -> Rules { parse(&json(RULES)) }

/// Return the committed digest fixture parsed as JSON.
pub fn fixture() -> Value { json(FIXTURE) }

/// Parse a committed JSON document.
fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("the committed fixture must be valid JSON")
}

/// Return the canonical stream digest of one rule table.
pub fn digest(rules: &Rules) -> String {
    let mut hasher = Sha256::new();
    rules.for_each_state(|state| {
        let mut line = String::new();
        for (index, value) in state.iter().enumerate() {
            if index > 0 {
                line.push('|');
            }
            let column = rules
                .domains
                .get(index)
                .and_then(|domain| domain.values.get(*value))
                .map(String::as_str)
                .expect("a product state indexes its own domains");
            line.push_str(column);
        }
        let (level, mut reasons) = rules.admit(state);
        reasons.sort_unstable();
        line.push('|');
        line.push_str(&level);
        line.push('|');
        line.push_str(&reasons.join(","));
        line.push('\n');
        hasher.update(line.as_bytes());
    });
    hex(&hasher.finish())
}

#[cfg(test)]
mod tests {
    //! The digest replay and its negative controls.

    use serde_json::Value;

    use super::{
        super::{model::Rules, sha256::hash},
        digest,
        fixture,
        rules,
    };

    /// The replay reproduces the digest the Python gate committed.
    #[test]
    fn the_replay_reproduces_the_committed_digest() {
        let table = rules();
        let recorded = fixture();
        let computed = digest(&table);

        assert_eq!(
            recorded.get("states").and_then(Value::as_u64),
            Some(345_600),
            "the product domain must hold 345,600 states"
        );
        assert_eq!(
            recorded.get("valid").and_then(Value::as_u64),
            Some(86_400),
            "the validity rules must admit 86,400 states"
        );
        assert_eq!(
            table.state_count(),
            345_600,
            "the parsed product must hold every state"
        );
        assert_eq!(
            computed,
            recorded
                .get("sha256")
                .and_then(Value::as_str)
                .expect("the fixture records a digest"),
            "the Rust replay must reproduce the Python digest over every state"
        );
    }

    /// The fixture binds the rule table it was derived from.
    #[test]
    fn the_fixture_binds_the_rule_table() {
        assert_eq!(
            fixture()
                .get("rules_sha256")
                .and_then(Value::as_str)
                .map(str::to_owned),
            Some(hash(include_bytes!(
                "../../scripts/tests/fixtures/evidence_gate_rules.json"
            ))),
            "a changed rule table must move the fixture's rules digest"
        );
    }

    /// Making `skipped` non-blocking must change the digest.
    #[test]
    fn a_non_blocking_skipped_outcome_changes_the_digest() {
        let mut table = rules();
        let before = digest(&table);
        for rule in &mut table.blocking {
            rule.bad.retain(|(value, _)| value != "skipped");
        }
        assert_ne!(
            digest(&table),
            before,
            "a rule that stops blocking must change the digest"
        );
    }

    /// Promoting partial bounds to `proof` must change the digest.
    #[test]
    fn a_changed_base_level_changes_the_digest() {
        let mut table = rules();
        let before = digest(&table);
        let row = table
            .base_levels
            .iter_mut()
            .find(|row| {
                row.when
                    .iter()
                    .any(|(field, value)| field == "kind" && value == "bounded")
                    && row
                        .when
                        .iter()
                        .any(|(field, value)| field == "bounds" && value == "partial")
            })
            .expect("the table must hold a bounded/partial base level");
        row.level = String::from("proof");
        assert_ne!(
            digest(&table),
            before,
            "a strengthened base level must change the digest"
        );
    }

    /// Moving the exception-active level must change the digest.
    #[test]
    fn a_changed_exception_level_changes_the_digest() {
        let mut table = rules();
        let before = digest(&table);
        table
            .exception_active
            .as_mut()
            .expect("the table must hold an exception-active verdict")
            .level = String::from("tested");
        assert_ne!(
            digest(&table),
            before,
            "an exception level that no longer restricts must change the digest"
        );
        assert_eq!(
            table.state_count(),
            345_600,
            "changing a level must not change the product domain"
        );
    }

    /// A rule table cloned but unmodified is the digest it was derived from.
    #[test]
    fn an_unmodified_clone_keeps_the_digest() {
        let table: Rules = rules();
        let clone = table.clone();
        assert_eq!(
            digest(&clone),
            digest(&table),
            "cloning a table must not change its decisions"
        );
    }
}
