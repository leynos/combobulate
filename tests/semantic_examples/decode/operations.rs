//! The per-operation operand readers for the golden-case document.
//!
//! Each reader names the fields its operation may carry and returns them, so the
//! caller can reject every remaining key as unknown without keeping a second
//! copy of the vocabulary. They live apart from the document walk because that
//! walk is one procedure while these are ten small parsers, and a single file of
//! both would bury the procedure in the parsers.

use combobulate_reference::{AggregateOp, BinaryOp, Dtype, Operation, Scalar};
use serde_json::{Map, Value};

use super::{DecodeError, required_str};
use crate::scalar::{decode, decode_i64_lane, decode_lane};

/// Decodes SC-12's elementwise addition.
pub(super) fn decode_elementwise_add(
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
pub(super) fn decode_reduction(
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
pub(super) fn decode_cast(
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
pub(super) fn decode_dispersion(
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
    let skip_nulls = skip_nulls(record, id)?;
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
pub(super) fn decode_mean_count(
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
pub(super) fn decode_batch_axis(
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
pub(super) fn decode_atomic_commit(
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
pub(super) fn decode_aggregate_or_binary(
    record: &Map<String, Value>,
    id: &str,
    name: &str,
) -> Result<(Operation, Vec<String>), DecodeError> {
    if let Some(op) = AggregateOp::from_name(name) {
        let input = scalar_lane(record, id)?;
        let dtype = dtype(record, id)?;
        // A codec failure names the case, not `<scalar>`: this reader has the
        // identifier, and an operator needs it to find the offending case.
        let identity = record
            .get("identity")
            .map(|value| decode(value).map_err(|error| DecodeError::new(id, error.to_string())))
            .transpose()?;
        let operation = Operation::Aggregate {
            op,
            input,
            dtype,
            identity,
            skip_nulls: skip_nulls(record, id)?,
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
/// Reads the optional `skip_nulls` flag, rejecting a value that is not a Boolean.
///
/// The flag is absent in most cases, which defaults it to `false`. A present but
/// non-Boolean value is malformed rather than false: silently reading `1` as
/// "do not skip" would hide a document defect behind a plausible answer.
fn skip_nulls(record: &Map<String, Value>, id: &str) -> Result<bool, DecodeError> {
    match record.get("skip_nulls") {
        None => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(other) => Err(DecodeError::new(
            id,
            format!("skip_nulls must be a Boolean, got {other}"),
        )),
    }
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
