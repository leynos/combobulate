//! Re-encode a decoded case into the document's own shape.
//!
//! H-5 asks whether decoding is lossless. Comparing a typed case with raw JSON
//! needs one side to be converted, and converting the *decoded* side is the only
//! direction that proves anything: an encoder built from the raw document would
//! agree with itself. [`encode_case`] is therefore written against
//! [`DecodedCase`] alone, and [`canonical_source`] against the raw document
//! alone, so agreement means every operand and modifier crossed the decode.
//!
//! Scalars are re-encoded canonically — an I64 always as an `i64` tag and an F64
//! always as its bit pattern — because the document's own decimal spellings are
//! Python's, not this crate's, and comparing those would fail for reasons that
//! are not losses.

use combobulate_reference::{Operand, Operation};
use serde_json::{Value, json};

use super::{
    decode::{DecodedCase, Expected},
    scalar::{encode, encode_i64_lane, encode_lane},
};

/// Encodes a decoded case back to the document's shape, canonically.
///
/// Every scalar becomes the canonical encoding, so the result is comparable with
/// `canonical_source` and not with the document's own spelling. A field the case
/// does not carry is omitted, exactly as the document omits it.
pub(crate) fn encode_case(case: &DecodedCase) -> Value {
    let mut object = serde_json::Map::new();
    object.insert(String::from("id"), Value::String(case.case.id().to_owned()));
    object.insert(
        String::from("contract"),
        Value::String(case.case.contract().to_owned()),
    );
    encode_operation(case.case.operation(), &mut object);
    match &case.expected {
        Expected::Value(Operand::Scalar(scalar)) => {
            object.insert(String::from("expected"), encode(*scalar));
        }
        Expected::Value(Operand::I64s(values)) => {
            object.insert(String::from("expected"), encode_i64_lane(values));
        }
        Expected::Error { code, position } => {
            let text = position.map_or_else(
                || code.clone(),
                |index| format!("{code} at position {index}"),
            );
            object.insert(String::from("expected_error"), Value::String(text));
        }
    }
    Value::Object(object)
}

/// Inserts one field, so each arm states only its key and value.
fn insert(object: &mut serde_json::Map<String, Value>, key: &str, value: Value) {
    object.insert(key.to_owned(), value);
}

/// The document name of one operation, as the corpus spells it.
fn operation_name(operation: &Operation) -> &'static str {
    match operation {
        Operation::Binary { op, .. } => op.name(),
        Operation::ElementwiseAdd { .. } => "elementwise_add",
        Operation::Reduce { .. } => "reduce",
        Operation::FoldLeft { .. } => "fold_left",
        Operation::Aggregate { op, .. } => op.name(),
        Operation::Cast { .. } => "cast",
        Operation::Dispersion { is_deviation, .. } => {
            if *is_deviation {
                "stddev"
            } else {
                "variance"
            }
        }
        Operation::MeanCount { .. } => "mean_count",
        Operation::BatchAxis { .. } => "batch_axis",
        Operation::AtomicCommit { .. } => "atomic_commit",
    }
}

/// Writes one operation's name, operands and modifiers into `object`.
///
/// The name is written once, from [`operation_name`], so no arm repeats it and
/// the match below states only the operands and modifiers that differ.
fn encode_operation(operation: &Operation, object: &mut serde_json::Map<String, Value>) {
    insert(
        object,
        "operation",
        Value::String(operation_name(operation).to_owned()),
    );
    match operation {
        Operation::Binary { lhs, rhs, .. } => {
            insert(
                object,
                "args",
                Value::Array(vec![encode(*lhs), encode(*rhs)]),
            );
        }
        Operation::ElementwiseAdd { lhs, rhs } => {
            insert(
                object,
                "args",
                Value::Array(vec![encode_i64_lane(lhs), encode_i64_lane(rhs)]),
            );
        }
        Operation::Reduce { op, input } | Operation::FoldLeft { op, input } => {
            insert(object, "binary", Value::String(op.name().to_owned()));
            insert(object, "input", encode_lane(input));
        }
        Operation::Aggregate { .. } => encode_aggregate(operation, object),
        Operation::Cast { value, target } => {
            insert(object, "input", encode(*value));
            insert(object, "to", Value::String(target.name().to_owned()));
        }
        Operation::Dispersion {
            input,
            ddof,
            skip_nulls,
            ..
        } => {
            insert(object, "input", encode_lane(input));
            if *ddof != 0 {
                insert(object, "ddof", Value::Number((*ddof).into()));
            }
            insert_if(object, "skip_nulls", *skip_nulls);
        }
        Operation::MeanCount { count } => {
            insert(object, "count", Value::Number((*count).into()));
        }
        Operation::BatchAxis { shape, axis } => {
            insert(object, "cell", Value::String(String::from("DVec3")));
            insert(object, "shape", encode_shape(shape));
            insert(object, "axis", Value::Number((*axis).into()));
        }
        Operation::AtomicCommit { .. } => encode_commit(operation, object),
    }
}

/// Writes an aggregate's lane, dtype, identity and null policy.
fn encode_aggregate(operation: &Operation, object: &mut serde_json::Map<String, Value>) {
    let Operation::Aggregate {
        input,
        dtype: lane_dtype,
        identity,
        skip_nulls,
        ..
    } = operation
    else {
        return;
    };
    insert(object, "input", encode_lane(input));
    insert(object, "dtype", Value::String(lane_dtype.name().to_owned()));
    if let Some(value) = identity {
        insert(object, "identity", encode(*value));
    }
    insert_if(object, "skip_nulls", *skip_nulls);
}

/// Writes a commit's destination, output and failure position.
fn encode_commit(operation: &Operation, object: &mut serde_json::Map<String, Value>) {
    let Operation::AtomicCommit {
        destination,
        output,
        fail_at,
    } = operation
    else {
        return;
    };
    insert(object, "destination", encode_i64_lane(destination));
    insert(object, "output", encode_i64_lane(output));
    insert(
        object,
        "fail_at",
        fail_at.map_or(Value::Null, |index| Value::Number((index as u64).into())),
    );
}

/// Inserts a `true` flag, and omits the field when the flag is `false`.
///
/// The document omits a defaulted modifier rather than writing `false`, so
/// encoding a `false` would make an otherwise identical case disagree.
fn insert_if(object: &mut serde_json::Map<String, Value>, key: &str, flag: bool) {
    if flag {
        insert(object, key, Value::Bool(true));
    }
}

/// Encodes a frame's extents as a JSON array of non-negative integers.
fn encode_shape(shape: &[usize]) -> Value {
    Value::Array(
        shape
            .iter()
            .map(|extent| Value::Number((*extent as u64).into()))
            .collect(),
    )
}

/// Canonicalises one source case so it can be compared with [`encode_case`].
///
/// Scalar-bearing fields are decoded and re-encoded canonically; every other
/// field is copied unchanged. That keeps the comparison structural in the
/// document's own vocabulary while removing the spelling differences between
/// Python's float rendering and this crate's.
pub(crate) fn canonical_source(source: &Value) -> Value {
    let Some(record) = source.as_object() else {
        return source.clone();
    };
    let mut object = record.clone();
    for key in ["input", "destination", "output"] {
        if let Some(value) = record.get(key) {
            let canonical = match value {
                Value::Array(items) => Value::Array(items.iter().map(canonical_scalar).collect()),
                scalar => canonical_scalar(scalar),
            };
            object.insert(key.to_owned(), canonical);
        }
    }
    if let Some(Value::Array(items)) = record.get("expected") {
        object.insert(
            String::from("expected"),
            Value::Array(items.iter().map(canonical_scalar).collect()),
        );
    } else if let Some(expected) = record.get("expected") {
        object.insert(String::from("expected"), canonical_scalar(expected));
    }
    if let Some(identity) = record.get("identity") {
        object.insert(String::from("identity"), canonical_scalar(identity));
    }
    if let Some(Value::Array(args)) = record.get("args") {
        let encoded = args
            .iter()
            .map(|arg| match arg {
                Value::Array(items) => Value::Array(items.iter().map(canonical_scalar).collect()),
                other => canonical_scalar(other),
            })
            .collect();
        object.insert(String::from("args"), Value::Array(encoded));
    }
    Value::Object(object)
}

/// Canonicalises one scalar-bearing JSON value.
fn canonical_scalar(value: &Value) -> Value {
    match value {
        Value::Number(number) => number
            .as_i64()
            .map_or_else(|| value.clone(), |wide| json!({ "i64": wide.to_string() })),
        Value::Object(tags) => canonical_tagged(tags).unwrap_or_else(|| value.clone()),
        _ => value.clone(),
    }
}

/// Canonicalises one single-tag object using `serde_json`'s own parsing.
fn canonical_tagged(tags: &serde_json::Map<String, Value>) -> Option<Value> {
    let [(tag, text)] = tags.iter().collect::<Vec<_>>()[..] else {
        return None;
    };
    let content = text.as_str()?;
    match tag.as_str() {
        "i64" => content
            .parse::<i64>()
            .ok()
            .map(|number| json!({ "i64": number.to_string() })),
        "f64" => content
            .parse::<f64>()
            .ok()
            .map(|number| json!({ "f64_bits": format!("0x{:016x}", number.to_bits()) })),
        "f64_bits" => {
            let digits = content.strip_prefix("0x").unwrap_or(content);
            u64::from_str_radix(digits, 16)
                .ok()
                .map(|bits| json!({ "f64_bits": format!("0x{bits:016x}") }))
        }
        _ => None,
    }
}

/// Collects every tag string of one kind from a document fragment.
pub(crate) fn tag_strings(value: &Value, tag: &str) -> Vec<String> {
    let mut found = Vec::new();
    collect_tags(value, tag, &mut found);
    found
}

/// Walks `value`, appending every `tag` string it holds.
fn collect_tags(value: &Value, tag: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(tags) => {
            if let Some(Value::String(text)) = tags.get(tag) {
                found.push(text.clone());
            }
            for nested in tags.values() {
                collect_tags(nested, tag, found);
            }
        }
        Value::Array(items) => {
            for nested in items {
                collect_tags(nested, tag, found);
            }
        }
        _ => (),
    }
}
