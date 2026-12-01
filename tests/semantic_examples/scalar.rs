//! The tagged-scalar codec for `spec/examples.json`.
//!
//! JSON cannot carry a signed zero, a NaN payload, or an integer wider than its
//! own number grammar faithfully, so the document tags those values:
//! `{"i64": "<decimal>"}`, `{"f64": "<decimal>"}` and
//! `{"f64_bits": "<hex>"}`. Plain integers are I64, booleans are Bool, and
//! `null` is the invalid cell.
//!
//! Decoding and encoding are kept together so the round trip that proves the
//! decode lossless is written beside the tags it has to reproduce.

use combobulate_reference::Scalar;
use serde_json::{Map, Number, Value, json};

/// Why a tagged scalar could not be decoded.
#[derive(Debug)]
pub(crate) enum CodecError {
    /// The value is a shape the tag vocabulary does not describe.
    Shape {
        /// What the decoder found, for the diagnostic.
        found: String,
    },
    /// An `i64` tag does not hold a decimal integer.
    WideInteger {
        /// The offending text.
        text: String,
    },
    /// An `f64` tag does not hold a decimal float.
    Decimal {
        /// The offending text.
        text: String,
    },
    /// An `f64_bits` tag does not hold sixteen hexadecimal digits.
    BitPattern {
        /// The offending text.
        text: String,
    },
}

impl core::fmt::Display for CodecError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Shape { found } => write!(formatter, "not a tagged scalar: {found}"),
            Self::WideInteger { text } => {
                write!(
                    formatter,
                    "an i64 tag must hold a decimal integer, got {text:?}"
                )
            }
            Self::Decimal { text } => {
                write!(
                    formatter,
                    "an f64 tag must hold a decimal float, got {text:?}"
                )
            }
            Self::BitPattern { text } => write!(
                formatter,
                "an f64_bits tag must hold sixteen hexadecimal digits, got {text:?}"
            ),
        }
    }
}

/// Decodes one JSON value into a scalar.
///
/// A plain integer is an I64, a boolean is a Bool, `null` is the invalid cell,
/// and a single-tag object is decoded through its tag. Anything else is an
/// error naming what was found, so a malformed document reports the shape it
/// used rather than an unexplained absence.
pub(crate) fn decode(value: &Value) -> Result<Scalar, CodecError> {
    match value {
        Value::Null => Ok(Scalar::Null),
        Value::Bool(flag) => Ok(Scalar::Bool(*flag)),
        Value::Number(number) => decode_number(number),
        Value::Object(tags) => decode_tagged(tags),
        Value::String(text) => Err(CodecError::Shape {
            found: format!("the string {text:?}"),
        }),
        Value::Array(items) => Err(CodecError::Shape {
            found: format!("an array of {} items", items.len()),
        }),
    }
}

/// Decodes a plain JSON number, which the vocabulary makes an I64.
fn decode_number(number: &Number) -> Result<Scalar, CodecError> {
    number
        .as_i64()
        .map(Scalar::I64)
        .ok_or_else(|| CodecError::Shape {
            found: format!("the number {number}, which is not an I64"),
        })
}

/// Decodes a single-tag object into the scalar that tag denotes.
///
/// Exactly one tag is accepted: an object with two keys is not any value the
/// vocabulary names, so it is rejected rather than read as the first tag found.
fn decode_tagged(tags: &Map<String, Value>) -> Result<Scalar, CodecError> {
    let [(tag, text)] = tags.iter().collect::<Vec<_>>()[..] else {
        return Err(CodecError::Shape {
            found: format!("an object with {} keys, expected one tag", tags.len()),
        });
    };
    let Some(content) = text.as_str() else {
        return Err(CodecError::Shape {
            found: format!("a {tag} tag holding a non-string value"),
        });
    };
    match tag.as_str() {
        "i64" => content
            .parse::<i64>()
            .map(Scalar::I64)
            .map_err(|_| CodecError::WideInteger {
                text: content.to_owned(),
            }),
        "f64" => content
            .parse::<f64>()
            .map(f64::to_bits)
            .map(Scalar::F64)
            .map_err(|_| CodecError::Decimal {
                text: content.to_owned(),
            }),
        "f64_bits" => parse_bits(content).map(Scalar::F64),
        other => Err(CodecError::Shape {
            found: format!("the unknown scalar tag {other:?}"),
        }),
    }
}

/// Parses an `f64_bits` tag's sixteen hexadecimal digits.
///
/// The width is fixed because a shorter text would silently denote a different
/// bit pattern once padded, and a longer one would be truncated.
fn parse_bits(text: &str) -> Result<u64, CodecError> {
    let digits = text.strip_prefix("0x").unwrap_or(text);
    if digits.len() != 16 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return Err(CodecError::BitPattern {
            text: text.to_owned(),
        });
    }
    u64::from_str_radix(digits, 16).map_err(|_| CodecError::BitPattern {
        text: text.to_owned(),
    })
}

/// Encodes one scalar canonically, so a decode can be compared with its source.
///
/// The encoding is deliberately not the source's: Rust and the documentation
/// model format floats differently, so a byte comparison with the document would
/// fail for reasons that are not losses. Canonical form instead makes every
/// scalar's identity explicit — an I64 always as a plain integer when it fits
/// JSON's grammar and as an `i64` tag when it does not, an F64 always as its bit
/// pattern — so re-decoding it recovers exactly the value that was encoded.
pub(crate) fn encode(scalar: Scalar) -> Value {
    match scalar {
        Scalar::Null => Value::Null,
        Scalar::Bool(flag) => Value::Bool(flag),
        // Always tagged: a plain JSON number is only exact while it fits the
        // reader's own integer range, and the canonical form must be one shape
        // for every I64 so that two encodings are comparable.
        Scalar::I64(number) => json!({ "i64": number.to_string() }),
        Scalar::F64(bits) => json!({ "f64_bits": format!("0x{bits:016x}") }),
    }
}

/// Decodes a JSON array into a scalar lane.
pub(crate) fn decode_lane(values: &[Value]) -> Result<Vec<Scalar>, CodecError> {
    values.iter().map(decode).collect()
}

/// Decodes a JSON array of integers into an I64 lane.
///
/// SC-12 admits only I64 lanes, so a scalar tag in a lane position is rejected
/// here rather than arriving at the reference as an unexpected dtype.
pub(crate) fn decode_i64_lane(values: &[Value]) -> Result<Vec<i64>, CodecError> {
    values
        .iter()
        .map(|value| match decode(value)? {
            Scalar::I64(number) => Ok(number),
            other => Err(CodecError::Shape {
                found: format!("a lane element {other:?}, which is not an I64"),
            }),
        })
        .collect()
}

/// Encodes a scalar lane canonically.
pub(crate) fn encode_lane(values: &[Scalar]) -> Value {
    Value::Array(values.iter().copied().map(encode).collect())
}

/// Encodes an I64 lane canonically.
pub(crate) fn encode_i64_lane(values: &[i64]) -> Value {
    Value::Array(
        values
            .iter()
            .copied()
            .map(Scalar::I64)
            .map(encode)
            .collect(),
    )
}
