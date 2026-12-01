//! Scalar values, dtypes, and the operations that combine them.
//!
//! The vocabulary follows ADR-0006: a null is *invalid* rather than a number,
//! and an F64 is an IEEE 754 binary64 value whose identity is its bit pattern.
//! Holding the bits rather than the float is what keeps `-0.0` distinct from
//! `0.0` and a NaN payload intact through decoding, comparison, and reporting.

/// One scalar value, in the validity vocabulary of ADR-0006.
///
/// [`Scalar::Null`] is the invalid cell: the contracts treat it as absent, never
/// as NaN, and state every null policy in terms of that distinction.
///
/// An F64 is held as its IEEE 754 binary64 bit pattern. Equality is equality of
/// bits, which is what makes two NaNs with the same payload equal and `-0.0`
/// distinct from `0.0`.
///
/// ```
/// use combobulate_reference::Scalar;
///
/// assert_ne!(
///     Scalar::F64(0.0_f64.to_bits()),
///     Scalar::F64((-0.0_f64).to_bits()),
///     "a signed zero is a different value from a positive zero"
/// );
/// assert_eq!(
///     Scalar::I64(7)
///         .dtype()
///         .map(combobulate_reference::Dtype::name),
///     Some("I64"),
///     "a non-null scalar reports the dtype it holds"
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scalar {
    /// The invalid cell: a value the contract treats as absent.
    Null,
    /// A boolean.
    Bool(bool),
    /// A signed 64-bit integer.
    I64(i64),
    /// An IEEE 754 binary64 value, held as its bit pattern.
    F64(u64),
}

impl Scalar {
    /// The dtype a non-null scalar has, or `None` for the invalid cell.
    ///
    /// The contracts compare operand dtypes before arithmetic, so this is the
    /// question they ask first; a null answers `None`.
    #[must_use]
    pub const fn dtype(self) -> Option<Dtype> {
        match self {
            Self::Null => None,
            Self::Bool(_) => Some(Dtype::Bool),
            Self::I64(_) => Some(Dtype::I64),
            Self::F64(_) => Some(Dtype::F64),
        }
    }

    /// Whether this scalar is the invalid cell.
    #[must_use]
    pub const fn is_null(self) -> bool { matches!(self, Self::Null) }
}

/// The dtype names a case records.
///
/// The spelling is the document's own (`I64`, `F64`, `Bool`), so a diagnostic
/// can report an unrecognized name against the case that used it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dtype {
    /// Signed 64-bit integers.
    I64,
    /// IEEE 754 binary64 values.
    F64,
    /// Booleans.
    Bool,
}

impl Dtype {
    /// The name the specification documents use for this dtype.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::I64 => "I64",
            Self::F64 => "F64",
            Self::Bool => "Bool",
        }
    }

    /// The dtype a document naming `name` asks for, if any.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|dtype| dtype.name() == name)
    }

    /// Every dtype, so a lookup has one table to read.
    const ALL: [Self; 3] = [Self::I64, Self::F64, Self::Bool];
}

/// A completed value a route reports, or the reference expects.
///
/// The two forms stay apart because the contracts distinguish a whole-lane
/// result (`elementwise_add`, `atomic_commit`) from a scalar one: a one-element
/// lane and a scalar are different answers, and the golden cases witness both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// One scalar value.
    Scalar(Scalar),
    /// A lane of I64 values.
    I64s(Vec<i64>),
}

/// One of the binary scalar operations a case applies.
///
/// The set is closed: exactly the operations the binary golden cases name. A
/// name outside it is a decoding failure naming the case, not a silently
/// unsupported operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    /// Addition, checked for I64.
    Add,
    /// Subtraction, checked for I64.
    Sub,
    /// Multiplication, checked for I64.
    Mul,
    /// True division, which converts its operands to F64 first (SC-05).
    Div,
    /// Truncating integer division (SC-03).
    Idiv,
    /// Integer remainder taking the dividend's sign (SC-03).
    Rem,
    /// IEEE 754 minimum (SC-07).
    Min,
    /// IEEE 754 maximum (SC-07).
    Max,
    /// Kleene conjunction (SC-06).
    And,
    /// Kleene disjunction (SC-06).
    Or,
    /// Three-valued exclusive or (SC-06).
    Xor,
}

impl BinaryOp {
    /// The name the specification documents use for this operation.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Mul => "mul",
            Self::Div => "div",
            Self::Idiv => "idiv",
            Self::Rem => "rem",
            Self::Min => "min",
            Self::Max => "max",
            Self::And => "and",
            Self::Or => "or",
            Self::Xor => "xor",
        }
    }

    /// The operation a document naming `name` asks for, if any.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|operation| operation.name() == name)
    }

    /// Every binary operation, so a lookup has one table to read.
    const ALL: [Self; 11] = [
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Div,
        Self::Idiv,
        Self::Rem,
        Self::Min,
        Self::Max,
        Self::And,
        Self::Or,
        Self::Xor,
    ];
}

#[cfg(test)]
mod tests {
    //! The dtype each scalar shape reports, and the name each dtype renders.

    use super::{Dtype, Scalar};

    #[test]
    fn every_scalar_shape_reports_its_dtype() {
        let cases = [
            (Scalar::Null, None),
            (Scalar::Bool(true), Some(Dtype::Bool)),
            (Scalar::I64(0), Some(Dtype::I64)),
            (Scalar::F64(0), Some(Dtype::F64)),
        ];
        for (scalar, expected) in cases {
            assert_eq!(
                scalar.dtype(),
                expected,
                "{scalar:?} must report the dtype it holds, and a null none"
            );
        }
    }

    #[test]
    fn every_dtype_name_round_trips_through_its_lookup() {
        for dtype in [Dtype::I64, Dtype::F64, Dtype::Bool] {
            assert_eq!(
                Dtype::from_name(dtype.name()),
                Some(dtype),
                "a dtype's own name must resolve back to it"
            );
        }
        assert_eq!(
            Dtype::from_name("U8"),
            None,
            "an unknown name resolves to nothing"
        );
    }
}
