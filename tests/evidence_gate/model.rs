//! One Rust interpreter of the admission rule table.
//!
//! The table is data: ordered domains, validity rules with a then/else
//! condition, blocking rules with an optional kind filter, an exception-active
//! level, and first-match base levels. This module parses that data and decides
//! one state, in the same order the Python gate applies the rules, so the two
//! can be compared by one digest over every state.

use std::collections::BTreeSet;

use serde_json::Value;

/// The abstract fields in the order the Python gate names them.
///
/// The table's `domains` object is JSON, and a default `serde_json` map does
/// not preserve its order. The Python gate reads a `dict`, which does, so the
/// replay states the order rather than inheriting a sorted one: a different
/// order would be a different product stream and therefore a different digest.
pub const FIELD_ORDER: [&str; 10] = [
    "kind",
    "outcome",
    "bounds",
    "witness",
    "controls",
    "trust",
    "exception",
    "binding",
    "run_mode",
    "verdict_source",
];

/// One domain: a field name and its values in order.
#[derive(Clone, Debug)]
pub struct Field {
    /// The field's name, as the state vector is ordered.
    pub name: String,
    /// The values, in product order.
    pub values: Vec<String>,
}

/// A condition on one field: a set of values, optionally negated.
#[derive(Clone, Debug)]
pub struct Condition {
    /// The field the condition reads.
    pub field: String,
    /// The values the condition names.
    pub values: Vec<String>,
    /// Whether the condition holds when the value is *outside* the set.
    pub negated: bool,
}

impl Condition {
    /// Whether the condition holds of the state's value for its field.
    fn holds(&self, rules: &Rules, state: &[usize]) -> bool {
        let value = rules.value(state, &self.field);
        let inside = self.values.iter().any(|candidate| candidate == value);
        inside != self.negated
    }
}

/// One validity rule: `if`, then `then`, else `otherwise`.
#[derive(Clone, Debug)]
pub struct Validity {
    /// The condition selecting the `then` branch.
    pub condition: Condition,
    /// The required condition when the selector holds.
    pub then: Condition,
    /// The required condition when the selector does not hold.
    pub otherwise: Condition,
}

/// A level with the reasons that accompany it.
#[derive(Clone, Debug)]
pub struct Verdict {
    /// The level name.
    pub level: String,
    /// The reason codes, in the table's order.
    pub reasons: Vec<String>,
}

/// One blocking rule: a value of `field` that adds `reason`, for some kinds.
#[derive(Clone, Debug)]
pub struct Blocking {
    /// The field the rule reads.
    pub field: String,
    /// The kinds the rule applies to, or `None` for every kind.
    pub kinds: Option<BTreeSet<String>>,
    /// The value-to-reason pairs, in the table's order.
    pub bad: Vec<(String, String)>,
}

/// One base-level row: the first whose `when` map matches gives the level.
#[derive(Clone, Debug)]
pub struct BaseLevel {
    /// Field/value requirements; every one must match.
    pub when: Vec<(String, String)>,
    /// The level this row admits.
    pub level: String,
}

/// The whole parsed rule table.
#[derive(Clone, Debug)]
pub struct Rules {
    /// The domains, in product order.
    pub domains: Vec<Field>,
    /// The validity rules.
    pub validity: Vec<Validity>,
    /// The verdict for a state no validity rule admits.
    pub invalid: Verdict,
    /// The blocking rules.
    pub blocking: Vec<Blocking>,
    /// The level a blocking reason produces.
    pub blocked: String,
    /// The verdict for an active exception, if the table has one.
    pub exception_active: Option<Verdict>,
    /// The base levels, in first-match order.
    pub base_levels: Vec<BaseLevel>,
}

/// Parse the rule table from its JSON document.
///
/// # Panics
///
/// Panics when the committed table lacks a required field; the table is
/// repository data, and a test that cannot parse it must fail rather than
/// silently decide nothing.
pub fn parse(document: &Value) -> Rules {
    let domains = FIELD_ORDER
        .iter()
        .map(|name| Field {
            name: (*name).to_owned(),
            values: strings(
                document
                    .get("domains")
                    .and_then(|domains| domains.get(name))
                    .expect("the table must hold every domain"),
                "a domain",
            ),
        })
        .collect();
    let validity = document["validity"]
        .as_array()
        .expect("the table must hold validity rules")
        .iter()
        .map(parse_validity)
        .collect();
    let blocking = document["blocking"]
        .as_array()
        .expect("the table must hold blocking rules")
        .iter()
        .map(parse_blocking)
        .collect();
    let base_levels = document["base_levels"]
        .as_array()
        .expect("the table must hold base levels")
        .iter()
        .map(|entry| BaseLevel {
            when: entry["when"]
                .as_object()
                .expect("a base level must hold a when map")
                .iter()
                .map(|(field, value)| (field.clone(), string(value)))
                .collect(),
            level: string(&entry["level"]),
        })
        .collect();
    Rules {
        domains,
        validity,
        invalid: verdict(&document["invalid"]),
        blocking,
        blocked: document
            .get("blocked")
            .and_then(|blocked| blocked.get("level"))
            .map(string)
            .expect("the table must name a blocked level"),
        exception_active: document.get("exception_active").map(verdict),
        base_levels,
    }
}

/// Read one validity rule.
fn parse_validity(entry: &Value) -> Validity {
    let selector = &entry["if"];
    Validity {
        condition: Condition {
            field: string(&selector["field"]),
            values: strings(&selector["in"], "a validity selector"),
            negated: false,
        },
        then: parse_condition(&entry["then"]),
        otherwise: parse_condition(&entry["else"]),
    }
}

/// Read one then/else condition.
fn parse_condition(entry: &Value) -> Condition {
    let negated = entry.get("not_in").is_some();
    Condition {
        field: string(&entry["field"]),
        values: strings(&entry[if negated { "not_in" } else { "in" }], "a condition"),
        negated,
    }
}

/// Read one blocking rule.
fn parse_blocking(entry: &Value) -> Blocking {
    let kinds = match &entry["kinds"] {
        Value::String(word) if word == "any" => None,
        value => Some(strings(value, "blocking kinds").into_iter().collect()),
    };
    Blocking {
        field: string(&entry["field"]),
        kinds,
        bad: entry["bad"]
            .as_object()
            .expect("a blocking rule must hold a bad map")
            .iter()
            .map(|(value, reason)| (value.clone(), string(reason)))
            .collect(),
    }
}

/// Read one level-and-reasons verdict.
fn verdict(entry: &Value) -> Verdict {
    Verdict {
        level: string(&entry["level"]),
        reasons: strings(&entry["reasons"], "a verdict"),
    }
}

/// Read one table string.
fn string(value: &Value) -> String { value.as_str().expect("a table string").to_owned() }

/// Read a string array, naming the subject in a parse failure.
fn strings(value: &Value, subject: &str) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("{subject} must be a string array"))
        .iter()
        .map(string)
        .collect()
}

impl Rules {
    /// The state vector's value for `field`.
    pub fn value<'a>(&'a self, state: &[usize], field: &str) -> &'a str {
        self.domains
            .iter()
            .zip(state)
            .find(|(domain, _)| domain.name == field)
            .and_then(|(domain, &index)| domain.values.get(index))
            .map_or_else(
                || panic!("the table names no field {field:?}"),
                String::as_str,
            )
    }

    /// The state's kind, which the blocking rules filter on.
    fn kind<'a>(&'a self, state: &[usize]) -> &'a str { self.value(state, "kind") }

    /// Whether the state is admitted by every validity rule (MS-0).
    pub fn is_valid(&self, state: &[usize]) -> bool {
        self.validity.iter().all(|rule| {
            let branch = if rule.condition.holds(self, state) {
                &rule.then
            } else {
                &rule.otherwise
            };
            branch.holds(self, state)
        })
    }

    /// The reasons the blocking rules add (MS-1), in table order.
    pub fn blocking_reasons(&self, state: &[usize]) -> Vec<String> {
        let kind = self.kind(state);
        self.blocking
            .iter()
            .filter(|rule| rule.kinds.as_ref().is_none_or(|kinds| kinds.contains(kind)))
            .flat_map(|rule| {
                let value = self.value(state, &rule.field);
                rule.bad
                    .iter()
                    .filter(move |(bad, _)| bad == value)
                    .map(|(_, reason)| reason.clone())
            })
            .collect()
    }

    /// The base level of a valid, unblocked state (MS-2).
    pub fn base_level(&self, state: &[usize]) -> String {
        self.base_levels
            .iter()
            .find(|row| {
                row.when
                    .iter()
                    .all(|(field, value)| self.value(state, field) == value)
            })
            .map_or_else(
                || panic!("no base level matches state {state:?}"),
                |row| row.level.clone(),
            )
    }

    /// Admit one state: validity, blocking reasons, exception, base level.
    pub fn admit(&self, state: &[usize]) -> (String, Vec<String>) {
        if !self.is_valid(state) {
            return (self.invalid.level.clone(), self.invalid.reasons.clone());
        }
        let reasons = self.blocking_reasons(state);
        if !reasons.is_empty() {
            return (self.blocked.clone(), reasons);
        }
        if self.value(state, "exception") == "active"
            && let Some(active) = &self.exception_active
        {
            return (active.level.clone(), active.reasons.clone());
        }
        (self.base_level(state), Vec::new())
    }

    /// The number of states in the product domain.
    pub fn state_count(&self) -> usize {
        self.domains
            .iter()
            .map(|domain| domain.values.len())
            .product()
    }

    /// Call `visit` once per state in product order, last field fastest.
    pub fn for_each_state(&self, mut visit: impl FnMut(&[usize])) {
        let mut indices = vec![0; self.domains.len()];
        loop {
            visit(&indices);
            if !self.advance(&mut indices) {
                return;
            }
        }
    }

    /// Advance the product odometer, returning `false` once it wraps.
    fn advance(&self, indices: &mut [usize]) -> bool {
        for (index, domain) in indices.iter_mut().zip(&self.domains).rev() {
            *index += 1;
            if *index < domain.values.len() {
                return true;
            }
            *index = 0;
        }
        false
    }
}
