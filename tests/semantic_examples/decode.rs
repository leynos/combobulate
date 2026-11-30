//! Read `spec/examples.json` into the reference's case vocabulary.
//!
//! The document is the golden-case contract: 75 tagged-scalar cases, each with
//! an operation, its operands, and exactly one of an expected value or an
//! expected error. Decoding is the only place that file is interpreted, so every
//! rejection it makes is stated once, naming the case that caused it: an unknown
//! field, an unknown operation, both or neither expectation, and a malformed
//! error string are all refused here rather than surfacing later as a mystery.
//!
//! The file is read through `cap_std`, like the diagnostic suite's contract
//! read, so the path is resolved from the manifest directory rather than the
//! process's working directory.

use std::error::Error;

use camino::Utf8Path;
use combobulate_reference::{
    AggregateOp,
    BinaryOp,
    Case,
    Dtype,
    Operand,
    Operation,
    Scalar,
    is_registered_code,
};
use serde_json::{Map, Value};

use super::scalar::{CodecError, decode, decode_i64_lane, decode_lane};

/// The path of the golden-case document, relative to the repository root.
pub(crate) const EXAMPLES_PATH: &str = "spec/examples.json";

/// The expected outcome a case records.
///
/// The two forms are kept apart by construction, so a case cannot carry both or
/// neither: the decoder builds exactly the variant the document's keys select.
/// The value form holds an [`Operand`] rather than a [`Scalar`] because SC-12
/// records whole lanes, and a one-element lane is a different answer from a
/// scalar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Expected {
    /// The case records the value the contract requires.
    Value(Operand),
    /// The case records the failure the contract requires.
    Error {
        /// The registered code the document names.
        code: String,
        /// The position the document names, when it names one.
        position: Option<usize>,
    },
}

/// One golden case, decoded and ready to evaluate.
#[derive(Clone, Debug)]
pub(crate) struct DecodedCase {
    /// The case the reference evaluates.
    pub(crate) case: Case,
    /// The outcome the document records for it.
    pub(crate) expected: Expected,
}

/// Why a case could not be decoded.
#[derive(Debug)]
pub(crate) struct DecodeError {
    /// The case identifier, or `<unknown>` when the id itself is unreadable.
    id: String,
    /// What was wrong.
    detail: String,
}

impl DecodeError {
    /// Names the case and what was wrong with it.
    fn new(id: &str, detail: impl Into<String>) -> Self {
        Self {
            id: id.to_owned(),
            detail: detail.into(),
        }
    }
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}: {}", self.id, self.detail)
    }
}

impl Error for DecodeError {}

impl From<CodecError> for DecodeError {
    fn from(error: CodecError) -> Self { Self::new("<scalar>", error.to_string()) }
}

/// Reads and decodes every contract case in the golden-case document.
///
/// # Errors
///
/// Returns an error when the document cannot be read, is not valid JSON, has no
/// `contract_cases` array, or when any case is malformed. The message names the
/// case, so a failure points at the record to repair.
pub(crate) fn read_examples() -> Result<Vec<DecodedCase>, Box<dyn Error>> {
    let root = cap_std::fs_utf8::Dir::open_ambient_dir(
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")),
        cap_std::ambient_authority(),
    )?;
    let text = root.read_to_string(EXAMPLES_PATH)?;
    let document: Value = serde_json::from_str(&text)?;
    decode_document(&document).map_err(Into::into)
}

/// Decodes the `contract_cases` array of an already-parsed document.
pub(crate) fn decode_document(document: &Value) -> Result<Vec<DecodedCase>, DecodeError> {
    let cases = document
        .get("contract_cases")
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::new(EXAMPLES_PATH, "must hold a contract_cases array"))?;
    cases.iter().map(decode_case).collect()
}

/// The keys every case may carry, whatever its operation.
///
/// The expectation keys belong here rather than to any one operation: every case
/// records exactly one of them, and [`decode_expected`] is what enforces that.
const COMMON_KEYS: [&str; 5] = ["id", "contract", "operation", "expected", "expected_error"];

/// Decodes one case, rejecting any field the operation's vocabulary lacks.
fn decode_case(value: &Value) -> Result<DecodedCase, DecodeError> {
    let record = value
        .as_object()
        .ok_or_else(|| DecodeError::new("<unknown>", "a case must be a JSON object"))?;
    let id = required_str(record, "id", "<unknown>")?;
    let contract = required_str(record, "contract", id)?;
    let operation_name = required_str(record, "operation", id)?;
    let (operation, separated) = decode_operation(record, id, operation_name)?;
    let expected = decode_expected(record, id)?;
    reject_unknown_keys(record, id, &separated)?;
    Ok(DecodedCase {
        case: Case::new(id.to_owned(), contract.to_owned(), operation),
        expected,
    })
}

/// Decodes the operation and returns the operand keys it consumed.
///
/// The consumed keys are returned so the caller can reject every remaining key
/// as unknown without maintaining a second copy of the vocabulary.
fn decode_operation(
    record: &Map<String, Value>,
    id: &str,
    name: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    match name {
        "elementwise_add" => decode_elementwise_add(record, id),
        "reduce" | "fold_left" => decode_reduction(record, id, name),
        "cast" => decode_cast(record, id),
        "variance" | "stddev" => decode_dispersion(record, id, name),
        "mean_count" => decode_mean_count(record, id),
        "batch_axis" => decode_batch_axis(record, id),
        "atomic_commit" => decode_atomic_commit(record, id),
        other => decode_aggregate_or_binary(record, id, other),
    }
}

/// Decodes SC-12's elementwise addition.
fn decode_elementwise_add(
    record: &Map<String, Value>,
    id: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let [lhs, rhs] = two_lanes(record, id)?;
    Ok((
        Operation::ElementwiseAdd { lhs, rhs },
        vec![String::from("args")],
    ))
}

/// Decodes SC-01's right reduction and left fold.
fn decode_reduction(
    record: &Map<String, Value>,
    id: &str,
    name: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let binary = required_str(record, "binary", id)?;
    let op = binary_op(binary, id)?;
    let input = scalar_lane(record, id)?;
    let operation = match name {
        "reduce" => Operation::Reduce { op, input },
        _ => Operation::FoldLeft { op, input },
    };
    Ok((
        operation,
        vec![String::from("binary"), String::from("input")],
    ))
}

/// Decodes SC-04's explicit dtype conversion.
fn decode_cast(
    record: &Map<String, Value>,
    id: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let value = scalar_of(record, id, "input")?;
    let target = dtype(record, id)?;
    Ok((
        Operation::Cast { value, target },
        vec![String::from("input"), String::from("to")],
    ))
}

/// Decodes SC-11's variance and standard deviation.
fn decode_dispersion(
    record: &Map<String, Value>,
    id: &str,
    name: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let input = scalar_lane(record, id)?;
    let ddof = record.get("ddof").map_or(Ok(0), |value| {
        value
            .as_i64()
            .ok_or_else(|| DecodeError::new(id, "ddof must be an I64"))
    })?;
    let skip_nulls = skip_nulls(record);
    Ok((
        Operation::Dispersion {
            is_deviation: name == "stddev",
            input,
            ddof,
            skip_nulls,
        },
        vec![
            String::from("input"),
            String::from("ddof"),
            String::from("skip_nulls"),
        ],
    ))
}

/// Decodes SC-07's mean-count bound.
fn decode_mean_count(
    record: &Map<String, Value>,
    id: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let count = record
        .get("count")
        .and_then(Value::as_i64)
        .ok_or_else(|| DecodeError::new(id, "mean_count needs an I64 count"))?;
    Ok((Operation::MeanCount { count }, vec![String::from("count")]))
}

/// Decodes SC-08's cell cardinality and axis check.
fn decode_batch_axis(
    record: &Map<String, Value>,
    id: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let shape = record
        .get("shape")
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::new(id, "batch_axis needs a shape array"))?
        .iter()
        .map(|extent| {
            extent
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .ok_or_else(|| {
                    DecodeError::new(id, "every shape extent must be a non-negative integer")
                })
        })
        .collect::<Result<Vec<usize>, DecodeError>>()?;
    let axis = record
        .get("axis")
        .and_then(Value::as_i64)
        .ok_or_else(|| DecodeError::new(id, "batch_axis needs an I64 axis"))?;
    Ok((
        Operation::BatchAxis { shape, axis },
        vec![
            String::from("shape"),
            String::from("axis"),
            String::from("cell"),
        ],
    ))
}

/// Decodes SC-09's all-or-nothing commit.
fn decode_atomic_commit(
    record: &Map<String, Value>,
    id: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    let destination = i64_lane(record, id, "destination")?;
    let output = i64_lane(record, id, "output")?;
    let fail_at = match record.get("fail_at") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .and_then(|index| usize::try_from(index).ok())
                .ok_or_else(|| DecodeError::new(id, "fail_at must be a position or null"))?,
        ),
    };
    Ok((
        Operation::AtomicCommit {
            destination,
            output,
            fail_at,
        },
        vec![
            String::from("destination"),
            String::from("output"),
            String::from("fail_at"),
        ],
    ))
}

/// Decodes an aggregate (`sum`, `minimum`, …) or a binary scalar operation.
fn decode_aggregate_or_binary(
    record: &Map<String, Value>,
    id: &str,
    name: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    if let Some(op) = AggregateOp::from_name(name) {
        let input = scalar_lane(record, id)?;
        let dtype = dtype(record, id)?;
        let identity = record.get("identity").map(decode).transpose()?;
        let operation = Operation::Aggregate {
            op,
            input,
            dtype,
            identity,
            skip_nulls: skip_nulls(record),
        };
        return Ok((
            operation,
            vec![
                String::from("input"),
                String::from("dtype"),
                String::from("identity"),
                String::from("skip_nulls"),
            ],
        ));
    }
    let op = binary_op(name, id)?;
    let [lhs, rhs] = two_scalars(record, id)?;
    Ok((
        Operation::Binary { op, lhs, rhs },
        vec![String::from("args")],
    ))
}

/// Decodes the recorded expectation, which is exactly one of a value or an error.
fn decode_expected(record: &Map<String, Value>, id: &str) -> Result<Expected, DecodeError> {
    match (record.get("expected"), record.get("expected_error")) {
        (Some(value), None) => decode_expected_value(value, id).map(Expected::Value),
        (None, Some(text)) => parse_error(text, id),
        (Some(_), Some(_)) => Err(DecodeError::new(
            id,
            "records both expected and expected_error; a case has exactly one",
        )),
        (None, None) => Err(DecodeError::new(
            id,
            "records neither expected nor expected_error; a case has exactly one",
        )),
    }
}

/// Decodes an `expected` value, which is a scalar or a whole lane.
///
/// The two are distinguished by the JSON shape, which is unambiguous: a lane is
/// an array and a scalar is never one, since the tag vocabulary holds no
/// array-valued scalar.
fn decode_expected_value(value: &Value, id: &str) -> Result<Operand, DecodeError> {
    if let Value::Array(items) = value {
        let lane = decode_lane(items).map_err(|error| DecodeError::new(id, error.to_string()))?;
        Ok(Operand::I64s(lane_to_i64(&lane, id)?))
    } else {
        decode(value)
            .map(Operand::Scalar)
            .map_err(|error| DecodeError::new(id, error.to_string()))
    }
}

/// Requires every element of a decoded lane to be an I64, and unwraps it.
///
/// A scalar lane's elements are already decoded, so this is the dtype check the
/// lane operations need rather than a second parse.
fn lane_to_i64(lane: &[Scalar], id: &str) -> Result<Vec<i64>, DecodeError> {
    lane.iter()
        .map(|scalar| match scalar {
            Scalar::I64(number) => Ok(*number),
            other => Err(DecodeError::new(
                id,
                format!("has the lane element {other:?}, which is not an I64"),
            )),
        })
        .collect()
}

/// Parses an `expected_error` string against the strict grammar the plan states.
///
/// The grammar is `Code` or `Code at position N`, and the code must be one the
/// contracts register. A looser reading would accept `IntegerOverflow at 1x` as
/// a code with no position, which is exactly the kind of drift the round trip
/// exists to catch.
fn parse_error(value: &Value, id: &str) -> Result<Expected, DecodeError> {
    let text = value
        .as_str()
        .ok_or_else(|| DecodeError::new(id, "expected_error must be a string"))?;
    let (code, position) = match text.split_once(" at position ") {
        Some((code, digits)) => (code, Some(parse_position(digits, id)?)),
        None => (text, None),
    };
    if !is_registered_code(code) {
        return Err(DecodeError::new(
            id,
            format!("expected_error names the unregistered code {code:?}"),
        ));
    }
    Ok(Expected::Error {
        code: code.to_owned(),
        position,
    })
}

/// Parses the position half of an `expected_error` string.
fn parse_position(digits: &str, id: &str) -> Result<usize, DecodeError> {
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(DecodeError::new(
            id,
            format!("expected_error names the malformed position {digits:?}"),
        ));
    }
    digits.parse::<usize>().map_err(|_| {
        DecodeError::new(
            id,
            format!("expected_error position {digits:?} is too large"),
        )
    })
}

/// Rejects every key the case did not consume.
fn reject_unknown_keys(
    record: &Map<String, Value>,
    id: &str,
    consumed: &[String],
) -> Result<(), DecodeError> {
    let unknown: Vec<&str> = record
        .keys()
        .filter(|key| {
            !COMMON_KEYS.contains(&key.as_str()) && !consumed.iter().any(|used| used == *key)
        })
        .map(String::as_str)
        .collect();
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(DecodeError::new(
            id,
            format!("carries the unknown field(s) {unknown:?}"),
        ))
    }
}

/// Reads a required string field.
fn required_str<'a>(
    record: &'a Map<String, Value>,
    key: &str,
    id: &str,
) -> Result<&'a str, DecodeError> {
    record
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| DecodeError::new(id, format!("must carry the string field {key}")))
}

/// Reads one scalar field.
fn scalar_of(record: &Map<String, Value>, id: &str, key: &str) -> Result<Scalar, DecodeError> {
    let value = record
        .get(key)
        .ok_or_else(|| DecodeError::new(id, format!("must carry the field {key}")))?;
    decode(value).map_err(|error| DecodeError::new(id, error.to_string()))
}

/// Reads SC-12's two I64 lanes from `args`.
fn two_lanes(record: &Map<String, Value>, id: &str) -> Result<[Vec<i64>; 2], DecodeError> {
    let args = record
        .get("args")
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::new(id, "must carry an args array"))?;
    let [lhs, rhs] = args.as_slice() else {
        return Err(DecodeError::new(
            id,
            format!("args must hold exactly two lanes, got {}", args.len()),
        ));
    };
    let decode_one = |lane: &Value| {
        lane.as_array()
            .ok_or_else(|| DecodeError::new(id, "each args entry must be an array"))
            .and_then(|items| {
                decode_i64_lane(items).map_err(|error| DecodeError::new(id, error.to_string()))
            })
    };
    Ok([decode_one(lhs)?, decode_one(rhs)?])
}

/// Reads a binary operation's two scalars from `args`.
fn two_scalars(record: &Map<String, Value>, id: &str) -> Result<[Scalar; 2], DecodeError> {
    let args = record
        .get("args")
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::new(id, "must carry an args array"))?;
    let [lhs, rhs] = args.as_slice() else {
        return Err(DecodeError::new(
            id,
            format!("args must hold exactly two scalars, got {}", args.len()),
        ));
    };
    let decode_one =
        |value: &Value| decode(value).map_err(|error| DecodeError::new(id, error.to_string()));
    Ok([decode_one(lhs)?, decode_one(rhs)?])
}

/// Reads a scalar lane from `input`.
fn scalar_lane(record: &Map<String, Value>, id: &str) -> Result<Vec<Scalar>, DecodeError> {
    let items = record
        .get("input")
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::new(id, "must carry an input array"))?;
    decode_lane(items).map_err(|error| DecodeError::new(id, error.to_string()))
}

/// Reads an I64 lane from a named field.
fn i64_lane(record: &Map<String, Value>, id: &str, key: &str) -> Result<Vec<i64>, DecodeError> {
    let items = record
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::new(id, format!("must carry a {key} array")))?;
    decode_i64_lane(items).map_err(|error| DecodeError::new(id, error.to_string()))
}

/// Reads the optional `skip_nulls` flag, which defaults to `false`.
fn skip_nulls(record: &Map<String, Value>) -> bool {
    record
        .get("skip_nulls")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Reads the required dtype field, named `dtype` or `to` by the operation.
fn dtype(record: &Map<String, Value>, id: &str) -> Result<Dtype, DecodeError> {
    let field = if record.contains_key("to") {
        "to"
    } else {
        "dtype"
    };
    let name = required_str(record, field, id)?;
    Dtype::from_name(name)
        .ok_or_else(|| DecodeError::new(id, format!("names the unknown dtype {name:?}")))
}

/// Looks up a binary operation by name.
fn binary_op(name: &str, id: &str) -> Result<BinaryOp, DecodeError> {
    BinaryOp::from_name(name)
        .ok_or_else(|| DecodeError::new(id, format!("names the unknown binary operation {name:?}")))
}
