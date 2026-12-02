//! H-5's structural half: a decoded case must re-encode to its source shape.
//!
//! The scalar and expectation round trips live in `round_trip`; these rows check
//! that the *whole* case survives — operands, modifiers and expectation — by
//! encoding the typed case and the raw document independently and comparing the
//! two. That is what makes a dropped or silently defaulted field visible.

use serde_json::{Value, json};

use super::{
    case_json::{canonical_source, encode_case},
    decode::{decode_document, read_examples},
    round_trip::rejection,
};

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
        let encoded = encode_case(case);
        assert_eq!(
            encoded,
            canonical_source(source),
            "{}: the decoded case must re-encode to the document's own shape",
            case.case.id()
        );
        // The plan requires the tagged strings to compare *exactly*, and a
        // canonical re-encoding would otherwise normalise them along with the
        // decimal F64 spellings.
        // The plan requires the tagged strings to compare *exactly*. A
        // canonical re-encoding also tags values the document wrote plainly, so
        // the source's tags must survive verbatim while the encoding may carry
        // more of them.
        for tag in ["i64", "f64_bits"] {
            let mut remaining = crate::case_json::tag_strings(&encoded, tag);
            for original in crate::case_json::tag_strings(source, tag) {
                assert!(
                    remaining.contains(&original),
                    "{}: the {tag} tag {original:?} must survive the decode unchanged, encoded \
                     tags are {remaining:?}",
                    case.case.id()
                );
                drop_tag(&mut remaining, &original);
            }
        }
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

/// Removes one occurrence of `tag`, so a repeated tag needs a repeated source.
fn drop_tag(tags: &mut Vec<String>, tag: &str) {
    if let Some(at) = tags.iter().position(|text| text == tag) {
        tags.swap_remove(at);
    }
}

/// H-5 non-vacuity: one changed digit of a wide I64 breaks the round trip.
#[test]
fn one_changed_digit_of_a_wide_integer_breaks_the_round_trip() {
    let source = json!({
        "id": "EX91",
        "contract": "SC-12",
        "operation": "elementwise_add",
        "args": [[{"i64": "9223372036854775806"}], [0]],
        "expected": [{"i64": "9223372036854775806"}]
    });
    let cases = decode_document(&json!({"contract_cases": [source.clone()]}))
        .expect("the source case must decode");
    let decoded = cases.first().expect("one source case decodes to one case");
    assert_eq!(
        encode_case(decoded),
        canonical_source(&source),
        "the unperturbed case must round-trip before the control perturbs it"
    );
    let perturbed = json!({
        "id": "EX91",
        "contract": "SC-12",
        "operation": "elementwise_add",
        "args": [[{"i64": "9223372036854775807"}], [0]],
        "expected": [{"i64": "9223372036854775806"}]
    });
    assert_ne!(
        encode_case(decoded),
        canonical_source(&perturbed),
        "changing one digit of the operand must make the re-encoding disagree, or the check \
         cannot see a truncated wide integer"
    );
}
