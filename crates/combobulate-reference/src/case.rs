//! One golden case: its identity, its contract, and what it asks for.
//!
//! A case carries its operands *inside* its operation rather than in a bag of
//! optional fields. That makes the invariants the contracts state into
//! representation invariants — a reduction always has a lane and a binary
//! operation, a cast always has a target dtype — so the decoder can reject a
//! malformed document once, at the boundary, and no evaluator arm has to
//! re-check its inputs.
//!
//! The types here are the shared *schema* the technical design permits between
//! the reference and its harness (TDD §14). They compute nothing.

use crate::scalar::{BinaryOp, Dtype, Scalar};

/// The whole-cell aggregates SC-02, SC-06 and SC-07 define.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AggregateOp {
    /// The checked sum of the lane.
    Sum,
    /// The checked product of the lane.
    Product,
    /// Whether any element is true, under Kleene logic.
    Any,
    /// Whether every element is true, under Kleene logic.
    All,
    /// The lane's minimum.
    Minimum,
    /// The lane's maximum.
    Maximum,
    /// The lane's arithmetic mean, computed in F64 (SC-07).
    Mean,
}

impl AggregateOp {
    /// The name the specification documents use for this aggregate.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Product => "product",
            Self::Any => "any",
            Self::All => "all",
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::Mean => "mean",
        }
    }

    /// The aggregate a document naming `name` asks for, if any.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|operation| operation.name() == name)
    }

    /// Every aggregate, so a lookup has one table to read.
    const ALL: [Self; 7] = [
        Self::Sum,
        Self::Product,
        Self::Any,
        Self::All,
        Self::Minimum,
        Self::Maximum,
        Self::Mean,
    ];
}

/// The operation a golden case performs, together with its operands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// A binary scalar operation on two scalars.
    Binary {
        /// Which operation to apply.
        op: BinaryOp,
        /// The left operand.
        lhs: Scalar,
        /// The right operand.
        rhs: Scalar,
    },
    /// Checked elementwise I64 addition of two lanes (SC-12).
    ElementwiseAdd {
        /// The left lane.
        lhs: Vec<i64>,
        /// The right lane.
        rhs: Vec<i64>,
    },
    /// A right-associated reduction of a lane (SC-01).
    Reduce {
        /// The operation to reduce with.
        op: BinaryOp,
        /// The lane to reduce.
        input: Vec<Scalar>,
    },
    /// A left-associated fold of a lane (SC-01).
    FoldLeft {
        /// The operation to fold with.
        op: BinaryOp,
        /// The lane to fold.
        input: Vec<Scalar>,
    },
    /// A whole-cell aggregate with its null policy and optional identity.
    Aggregate {
        /// Which aggregate to apply.
        op: AggregateOp,
        /// The lane to aggregate.
        input: Vec<Scalar>,
        /// The dtype the lane is declared to hold.
        dtype: Dtype,
        /// The explicit identity recorded for an empty lane, if any.
        identity: Option<Scalar>,
        /// Whether invalid cells are removed before reducing.
        skip_nulls: bool,
    },
    /// An explicit dtype conversion (SC-04).
    Cast {
        /// The value to convert.
        value: Scalar,
        /// The dtype to convert it to.
        target: Dtype,
    },
    /// A two-pass variance or standard deviation (SC-11).
    Dispersion {
        /// `true` for the standard deviation, `false` for the variance.
        is_deviation: bool,
        /// The lane to reduce.
        input: Vec<Scalar>,
        /// The delta degrees of freedom.
        ddof: i64,
        /// Whether invalid cells are removed before reducing.
        skip_nulls: bool,
    },
    /// The SC-07 bound on an exactly representable mean count.
    MeanCount {
        /// The count the case admits or rejects.
        count: i64,
    },
    /// The cardinality of a typed cell, and an axis checked against its frame.
    BatchAxis {
        /// The shape of the frame the cell sits in.
        shape: Vec<usize>,
        /// The axis the case asks about; it may be negative.
        axis: i64,
    },
    /// An all-or-nothing output commit (SC-09).
    AtomicCommit {
        /// The destination before the commit.
        destination: Vec<i64>,
        /// The output the commit would write.
        output: Vec<i64>,
        /// Where the write fails, or `None` when it succeeds.
        fail_at: Option<usize>,
    },
}

/// One golden case: its identity, its contract, and what it asks for.
///
/// The identifier is stored as the document wrote it (`EX89`) so a diagnostic
/// can name the case without reconstructing it from an index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// The case identifier, such as `EX89`.
    id: String,
    /// The semantic contract the case belongs to, such as `SC-12`.
    contract: String,
    /// The operation and its operands.
    operation: Operation,
}

impl Case {
    /// Builds a case from its identifier, contract, and operation.
    #[must_use]
    pub const fn new(id: String, contract: String, operation: Operation) -> Self {
        Self {
            id,
            contract,
            operation,
        }
    }

    /// The case identifier.
    #[must_use]
    pub fn id(&self) -> &str { &self.id }

    /// The semantic contract the case belongs to.
    #[must_use]
    pub fn contract(&self) -> &str { &self.contract }

    /// The operation and its operands.
    #[must_use]
    pub const fn operation(&self) -> &Operation { &self.operation }
}
