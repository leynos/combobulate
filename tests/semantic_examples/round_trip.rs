//! H-5: decoding the golden document is lossless.
//!
//! A decoder that silently dropped a wide integer, rounded a float, or ignored
//! an unknown field would let a case be "checked" against a value the document
//! never recorded. The round trip rules that out: every decoded operand
//! re-encodes to a canonical value that decodes back to the same operand, so
//! nothing was lost; every expected error parses to a code the contracts
//! register and a position that is a decimal integer; and the case count is the
//! document's own.
//!
//! The controls are the other half. Each perturbs a case in a way the decoder
//! must catch — one digit of a wide integer, an unregistered code, a malformed
//! position, both expectations, neither, an unknown field, an unknown operation
//! — and requires the rejection, naming the case.

use combobulate_reference::{Operand, Scalar, is_registered_code};
use rstest::rstest;
use serde_json::{Value, json};

use super::{
    case_json::{canonical_source, encode_case},
    decode::{DecodedCase, Expected, decode_document, read_examples},
    scalar::{decode, decode_lane, encode, encode_i64_lane},
};

/// The canonical encoding of one decoded operand.
///
/// The encoding is this crate's, not the document's: Rust and the documentation
/// model format floats differently, so a byte comparison with the source would
/// fail for reasons that are not losses. Canonical form makes every scalar's
/// identity explicit, so re-decoding it must recover exactly that operand.
fn encode_operand(operand: &Operand) -> Value {
    match operand {
        Operand::Scalar(scalar) => encode(*scalar),
        Operand::I64s(values) => encode_i64_lane(values),
    }
}

/// Decodes one canonical encoding back to the operand it denotes.
fn decode_operand(encoded: &Value) -> Option<Operand> {
    match encoded {
        Value::Array(items) => decode_lane(items)
            .ok()
            .and_then(|lane| lane_to_i64(&lane))
            .map(Operand::I64s),
        Value::String(_) => None,
        other => decode(other).ok().map(Operand::Scalar),
    }
}

/// Requires every element of a decoded lane to be an I64.
fn lane_to_i64(lane: &[Scalar]) -> Option<Vec<i64>> {
    lane.iter()
        .map(|scalar| match scalar {
            Scalar::I64(number) => Some(*number),
            _ => None,
        })
        .collect()
}

/// The operand a case expects, when it records a value rather than a failure.
fn expected_operand(case: &DecodedCase) -> Option<&Operand> {
    match &case.expected {
        Expected::Value(operand) => Some(operand),
        Expected::Error { .. } => None,
    }
}

/// H-5: every case in the live document decodes without error.
#[test]
fn every_case_decodes() {
    let cases = read_examples().expect("the golden-case document must decode");
    assert_eq!(
        cases.len(),
        75,
        "spec/examples.json records 75 contract cases, and every one must decode"
    );
}

/// H-5: a decoded operand re-encodes and re-decodes to itself.
///
/// The property is stated over the live document rather than over chosen
/// examples, so a value the document holds but a hand-picked test omitted is
/// still covered.
#[test]
fn decoded_operands_round_trip() {
    let cases = read_examples().expect("the golden-case document must decode");
    let checked = cases
        .iter()
        .filter(|case| expected_operand(case).is_some())
        .count();
    assert!(
        checked > 0,
        "the document records value expectations, so this check must examine some"
    );
    for case in &cases {
        let Some(original) = expected_operand(case) else {
            continue;
        };
        let canonical = encode_operand(original);
        let redecoded = decode_operand(&canonical);
        assert_eq!(
            redecoded.as_ref(),
            Some(original),
            "{} re-encoded to {canonical} and must decode back to {original:?}",
            case.case.id()
        );
    }
}

/// H-5: every recorded error names a registered code with a well-formed position.
#[test]
fn recorded_errors_name_registered_codes() {
    let cases = read_examples().expect("the golden-case document must decode");
    let checked = cases
        .iter()
        .filter(|case| matches!(case.expected, Expected::Error { .. }))
        .count();
    assert!(
        checked > 0,
        "the document records error expectations, so this check must examine some"
    );
    for case in &cases {
        if let Expected::Error { code, position } = &case.expected {
            assert!(
                is_registered_code(code),
                "{} names the unregistered code {code:?}",
                case.case.id()
            );
            if let Some(index) = *position {
                assert!(
                    index <= 75,
                    "{} names position {index}, which no case of this size could reach",
                    case.case.id()
                );
            }
        }
    }
}

/// A minimal well-formed case, used as the base for each perturbation.
fn base_document() -> Value {
    json!({
        "contract_cases": [{
            "id": "EX89",
            "contract": "SC-12",
            "operation": "elementwise_add",
            "args": [[1, 2], [3, 4]],
            "expected": [4, 6]
        }]
    })
}

/// The rejection a perturbed document must produce.
fn rejection(document: &Value) -> String {
    decode_document(document)
        .err()
        .map_or_else(|| String::from("<accepted>"), |error| error.to_string())
}

/// H-5 control: the base document decodes, so the perturbations are the cause.
#[test]
fn the_base_document_is_accepted() {
    let cases = decode_document(&base_document()).expect("the base document must decode");
    assert_eq!(cases.len(), 1, "the base document holds exactly one case");
}

/// H-5 non-vacuity: a wide integer survives its tag exactly.
///
/// One digit separates the tagged value from its neighbour, so a decoder that
/// lost the tag or truncated the integer would produce the neighbour and this
/// case would see it.
#[test]
fn a_tagged_wide_integer_decodes_exactly() {
    let decoded = decode(&json!({ "i64": "9223372036854775806" }))
        .expect("a tagged wide integer must decode");
    let neighbour =
        decode(&json!({ "i64": "9223372036854775807" })).expect("the neighbour decodes");
    assert_eq!(
        decoded,
        Scalar::I64(9_223_372_036_854_775_806),
        "the tagged wide integer must decode to the exact value the text names"
    );
    assert_ne!(
        decoded, neighbour,
        "changing one digit must change the decoded scalar, so the round trip can tell them apart"
    );
}

/// H-5 non-vacuity: malformed expectations are rejected, naming the case.
#[rstest]
#[case::unregistered_code(json!({"expected_error": "NoSuchCode"}))]
#[case::malformed_position(json!({"expected_error": "IntegerOverflow at position one"}))]
#[case::negative_position(json!({"expected_error": "IntegerOverflow at position -1"}))]
fn malformed_expectations_are_rejected(#[case] expectation: Value) {
    let document = document_with_expectation(&expectation);
    let message = rejection(&document);
    assert!(
        message.starts_with("EX89:"),
        "the rejection must name the case, got {message:?}"
    );
}

/// H-5: an unknown field or operation is rejected, naming what was refused.
///
/// Both rows insert a key the vocabulary does not hold and require the
/// diagnostic to quote it alongside the case identifier, so a reader learns
/// which value caused the rejection rather than only that one occurred.
#[rstest]
#[case::unknown_field("surprise", json!(true))]
#[case::unknown_operation("operation", json!("teleport"))]
fn an_unknown_key_is_rejected(#[case] key: &str, #[case] value: Value) {
    let mut document = base_document();
    first_case_mut(&mut document).insert(String::from(key), value);
    let message = rejection(&document);
    assert!(
        message.contains(key) && message.starts_with("EX89:"),
        "the rejection must name {key:?} and the case, got {message:?}"
    );
    // The operation row additionally proves the value is quoted, not just the
    // key: `teleport` appears only if the diagnostic renders what it found.
    if key == "operation" {
        assert!(
            message.contains("teleport"),
            "an unknown operation must be quoted, got {message:?}"
        );
    }
}

/// H-5: both expectations, or neither, is rejected.
#[rstest]
#[case::both(true, true)]
#[case::neither(false, false)]
fn exactly_one_expectation_is_required(#[case] keep_value: bool, #[case] keep_error: bool) {
    let mut document = base_document();
    let case = first_case_mut(&mut document);
    if !keep_value {
        case.remove("expected");
    }
    if keep_error {
        case.insert(String::from("expected_error"), json!("ShapeAgreement"));
    }
    let message = rejection(&document);
    assert!(
        message.starts_with("EX89:"),
        "the rejection must name the case, got {message:?}"
    );
}

/// Returns the base document's one case, ready to perturb.
fn first_case_mut(document: &mut Value) -> &mut serde_json::Map<String, Value> {
    document
        .get_mut("contract_cases")
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .and_then(Value::as_object_mut)
        .expect("the base document holds one object case")
}

/// Replaces the base document's expectation with `expectation`.
fn document_with_expectation(expectation: &Value) -> Value {
    let mut document = base_document();
    let case = first_case_mut(&mut document);
    case.remove("expected");
    if let Some((key, value)) = expectation.as_object().and_then(|map| map.iter().next()) {
        case.insert(key.clone(), value.clone());
    }
    document
}

/// H-5: every decoded case re-encodes to the document's own shape.
///
/// `encode_case` is built from the typed case alone, and `canonical_source` from
/// the raw document alone, so agreement means the decoder carried every operand
/// and modifier across rather than only the expectation.
#[test]
fn decoded_cases_re_encode_to_their_source() {
    let root = cap_std::fs_utf8::Dir::open_ambient_dir(
        camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR")),
        cap_std::ambient_authority(),
    )
    .expect("the repository root must be openable");
    let text = root
        .read_to_string("spec/examples.json")
        .expect("the golden-case document must be readable");
    let document: Value = serde_json::from_str(&text).expect("the document must be valid JSON");
    let sources = document
        .get("contract_cases")
        .and_then(Value::as_array)
        .expect("the document must hold a contract_cases array");
    let decoded = read_examples().expect("the golden-case document must decode");

    assert_eq!(
        sources.len(),
        decoded.len(),
        "every source case must have exactly one decoded case"
    );
    for (source, case) in sources.iter().zip(&decoded) {
        assert_eq!(
            encode_case(case),
            canonical_source(source),
            "{}: the decoded case must re-encode to the document's own shape",
            case.case.id()
        );
    }
}

/// H-5 non-vacuity: a modifier the decoder dropped is visible.
#[test]
fn a_dropped_modifier_breaks_the_re_encoding() {
    let source = json!({
        "id": "EX58",
        "contract": "SC-02",
        "operation": "sum",
        "input": [null],
        "dtype": "I64",
        "skip_nulls": true,
        "expected": 0
    });
    let cases = decode_document(&json!({"contract_cases": [source.clone()]}))
        .expect("the source case must decode");
    let decoded = cases.first().expect("one source case decodes to one case");
    assert_eq!(
        encode_case(decoded),
        canonical_source(&source),
        "the control case must round-trip before it is perturbed"
    );
    let without = json!({
        "id": "EX58",
        "contract": "SC-02",
        "operation": "sum",
        "input": [null],
        "dtype": "I64",
        "expected": 0
    });
    assert_ne!(
        encode_case(decoded),
        canonical_source(&without),
        "dropping skip_nulls must change the re-encoding, or the check is vacuous"
    );
}

/// H-5 non-vacuity: a present but non-Boolean `skip_nulls` is rejected.
#[test]
fn a_non_boolean_skip_nulls_is_rejected() {
    let source = json!({
        "contract_cases": [{
            "id": "EX58",
            "contract": "SC-02",
            "operation": "sum",
            "input": [null],
            "dtype": "I64",
            "skip_nulls": 1,
            "expected": 0
        }]
    });
    let message = rejection(&source);
    assert!(
        message.contains("skip_nulls") && message.starts_with("EX58:"),
        "a non-Boolean skip_nulls must be reported against its case, got {message:?}"
    );
}
