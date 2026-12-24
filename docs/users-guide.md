# User guide

Combobulate's array algebra is a minimal preview. The `combobulate` facade
crate carries an ordinary application path over I64 vectors — materialized
[`Array`](#build-and-run-an-array-expression) values, deferred expression
handles, and the `identity` and `add` operations — beside
[`BuildProfile`](#build-profile), which reports the features and target facts
compiled into the running binary. The unpublished `combobulate-kernel` crate
exposes `TargetFacts`, `cardinality`, and `elementwise_add`. Nothing in the
workspace carries a stability promise, and the `comb!` notation is not
implemented. Use the examples in this guide as working Rust; the illustrative
code in the [technical design](technical-design.md) and
[language reference](language-reference.md) describes intended behaviour and is
not compiled.

Read the [language reference](language-reference.md) for the intended `comb!`
pipeline notation, verbs, modifiers, and conjunctions. The
[technical design](technical-design.md) specifies shape errors, execution
boundaries, cost admission, and verification contracts. The
[roadmap](roadmap.md) records the experiments required before those proposals
become supported functionality.

For building and checking the current source, follow the
[developer guide](developers-guide.md).

## Project status, licence, and stability

Combobulate is ISC-licensed. It is not published to crates.io: publication
waits until the Core acceptance dossier (roadmap task 4.3.3) passes and the
sponsor approves release
([ADR-0004](adrs/adr-0004-licence-and-publication.md)). Until then, use it
from the Git repository only.

Before version 1.0, any release may change the API without compatibility shims,
following Cargo's rule that a change to the leftmost non-zero version component
is breaking. The public proof interface (logical models, pre- and
postconditions, lemmas, and trust declarations) is versioned with the crate: a
strengthened precondition or weakened postcondition is a breaking change even
when no Rust signature changes
([ADR-0005](adrs/adr-0005-pre-1-0-api-and-proof-interface-policy.md)). The
[evidence gate](adrs/adr-0009-proof-first-policy-and-evidence-gate.md) decides
what evidence backs each published proof claim. A schema-valid record reaches
`proof` only when it is deductive evidence or bounded evidence with
`type-complete` bounds, has a `verified` outcome, and its verdict is parsed
from a committed log with a digest. It must include at least one success
witness and every witness must be reached; it must include at least one
negative control, every required control must be rejected as intended, and no
control may be accepted or rejected for another reason. Every trusted item must
name a declared assumption or cited exception. The binding must match the
registered executable and specification digests, source revision, target,
features, semantic policy, backend profile, and implementation relation; the
run must use `full-profile`, and no exception may apply. Partial-bounds
evidence remains `bounded`, never `proof`. The initial release covers the Core
scope class of the [language reference](language-reference.md)
([ADR-0003](adrs/adr-0003-initial-release-scope.md)).

## Build profile

`BuildProfile` reports which features and target facts are compiled into the
binary, so an embedder can tell what backends it actually contains without
reading Cargo's build plan.

```rust
use combobulate::BuildProfile;

let profile = BuildProfile::current();
println!("{profile}");
```

The rendered line names the compiled backends and the target's pointer width,
for example `features: native, macros, polars; target usize: 64 bits`. Every
accessor is `const`, so the profile can be folded into constant context.

`BuildProfile` states compiled features and target facts only. It is **not** a
capability report: nothing may infer that an operation is supported from it.
Task 1.2.6 owns the Polars capability statuses.

### Cargo features

| Feature  | Default | Meaning                                                                         |
| -------- | ------- | ------------------------------------------------------------------------------- |
| `macros` | on      | Builds `combobulate-macros`. Reserved until task 2.3.1; exports nothing yet.    |
| `polars` | on      | Builds the crate-private Polars backend, which proves the pinned release links. |

Build with `default-features = false` to get a native-only build with no Polars
dependency and no macro crate. That route is what a consumer that must avoid
Polars entirely should select.

## Build and run an array expression

An array expression has three phases: apply operations to expression handles,
prepare a plan, and collect or execute it. The facade's names carry no type
arguments.

```rust
fn main() -> Result<(), combobulate::ExpressionError> {
    use combobulate::{Array, NativeExecutor, add, identity};

    let values = Array::from_i64(vec![1, 2, 3]);
    let shared = values.expr().then(&identity());
    assert_eq!(
        shared.collect()?.as_i64_slice(),
        Some(&[1_i64, 2, 3][..]),
        "identity returns its operand unchanged"
    );

    let right = Array::from_i64(vec![10, 20, 30]);
    let sum = add().apply(&values.expr(), &right.expr());
    assert_eq!(
        sum.collect()?.as_i64_slice(),
        Some(&[11_i64, 22, 33][..]),
        "add sums matching positions"
    );

    let plan = sum.prepare(&NativeExecutor::sequential())?;
    assert_eq!(
        plan.execute()?.as_i64_slice(),
        Some(&[11_i64, 22, 33][..]),
        "an explicit plan and collect agree"
    );
    Ok(())
}
```

`collect` is preparation followed by execution with the default engine. Call
`prepare` and `execute` separately when you want the plan, for example to
inspect what preparation validated or to run it more than once.

### Error stages and codes

A failure is reported with the stage that found it and a registered code:

| Stage         | Code              | Meaning                                                    |
| ------------- | ----------------- | ---------------------------------------------------------- |
| `Preparation` | `ShapeAgreement`  | Two operands of an addition have different lengths.        |
| `Execution`   | `IntegerOverflow` | A sum leaves the I64 range; the report names the position. |

```rust
use combobulate::{Array, NativeExecutor, add};

let wide = Array::from_i64(vec![1, 2, 3]);
let narrow = Array::from_i64(vec![1, 2]);
let error = add()
    .apply(&wide.expr(), &narrow.expr())
    .prepare(&NativeExecutor::sequential())
    .expect_err("operands of different lengths cannot be prepared");
let [failure] = error.failures() else {
    panic!("one disagreement is one failure");
};
assert_eq!(failure.code(), "ShapeAgreement");
assert_eq!(error.stage(), combobulate::Stage::Preparation);
```

`prepare` reports every independent shape disagreement once, at the addition
whose own operands disagree, and `execute` stops at the first overflowing
addition. Formatting an `ExpressionError` gives the stage sentence and one line
per failure.

`CountTooLarge` is the one registered code that carries no stage. It is
returned directly by [`cardinality`](#shape-cardinality), which asks a question
about a shape rather than running an expression, so it never appears in an
`ExpressionError`.

### Shape cardinality

`cardinality` reports the number of logical cells in a shape, which is a list
of non-negative extents. A scalar has shape `[]` and one cell; an empty vector
has shape `[0]` and no cells; any zero extent makes the count zero, even when
an earlier product would have overflowed. The count is bounded by I64, so a
shape whose product exceeds it is refused with `CountTooLarge` naming the
shape's rank. The function is `const`, so a consumer can fold a shape's count
into a constant and the same kernel body answers at run time.

```rust
use combobulate::{Failure, cardinality};

const CELLS: Result<usize, Failure> = cardinality(&[4096, 4096]);

assert_eq!(CELLS, Ok(16_777_216), "the const evaluation agrees at run time");
assert_eq!(cardinality(&[]), Ok(1), "a scalar has one cell");
assert_eq!(cardinality(&[0]), Ok(0), "an empty vector has no cells");
assert_eq!(
    cardinality(&[usize::MAX, usize::MAX, 0]),
    Ok(0),
    "a zero extent wins over an overflowing prefix"
);
let failure = cardinality(&[usize::MAX, 2]).expect_err("the count exceeds I64");
assert_eq!(failure.code(), "CountTooLarge");
```

The array algebra in this preview is still rank-one: `Array` values are I64
vectors, and `cardinality` is a query on the shape you pass rather than a
method on an array. Task 2.1.1 supplies the array-level `size` operation the
[language reference](language-reference.md) catalogues as V034.

### The certified rank-one I64 view

`combobulate-identity` exports the first collection model a downstream crate
can prove through. `I64Vector` is an immutable, borrowed view over typed I64
cells; `checked_i64_vector` admits it when its length fits an inclusive limit,
and `identity_i64` is catalogue operation V032 over that view. The crate is
`#![no_std]`, owns no buffer and copies no cell: a view borrows the caller's
slice for its whole life.

```rust
use combobulate_identity::{I64Vector, VectorLimit, checked_i64_vector, identity_i64};

let cells = [7_i64, -3, 7, 0];
let view = checked_i64_vector(&cells, 4).expect("four cells fit a limit of four");
let kept = identity_i64(view);
assert_eq!(kept.len(), 4, "the view reports one cell per element");
assert_eq!(kept.get(1), Some(-3), "the cells keep their order");
assert_eq!(
    checked_i64_vector(&cells, 3).err(),
    Some(VectorLimit::ExceedsLimit),
    "one below the cell count refuses instead of truncating"
);
```

Admission is exactly `len <= limit`: an empty view is admitted at a zero limit,
a singleton is admitted at one, and a longer view is refused with
[`VectorLimit::ExceedsLimit`] before any handle is published. `VectorLimit`
implements `Display` and `core::error::Error`, so callers can format it.
Propagating it with `?` requires the caller's error type to implement
`From<VectorLimit>`; a `Box<dyn Error>` return type needs no local conversion,
because the standard library provides that conversion. The limit is the
rank-one form of the [shape cardinality](#shape-cardinality) rule — a
one-extent shape is its own product — and a test checks the two rules agree on
every generated length.

A refused request publishes nothing: the caller receives the failure, not a
truncated view. Nothing in this view claims to be a general array: it does not
flatten a matrix, treat a scalar as a singleton, or convert between dtypes.

### Proving through the exported contract

The crate's executable bodies and their Verus specifications are one source.
The specifications are gated behind `cfg(verus_keep_ghost)`, so an ordinary
build compiles plain Rust and needs no verifier. Compiling the contracts needs
both the `verus` feature, which enables the optional `vstd` dependency, and the
`verus_keep_ghost` cfg supplied by the pinned Verus build; enabling the feature
alone compiles none of the contract material. A consumer verified by the pinned
Verus build can prove, in its own crate and using only the exported names:

- `checked_i64_vector(values, limit)` succeeds exactly when the cell count fits
  the limit, and its view then holds the caller's cells;
- a refusal is `VectorLimit::ExceedsLimit`, so a caller can match on it;
- `identity_i64(view)` preserves every cell, at every index, in order.

`read_i64(view, index)` is the certified read; the inherent `I64Vector::get` is
the ordinary-Rust equivalent. A consumer's proof calls the free functions,
because Verus does not verify an inherent method declared outside its own
block, so only a free function's contract travels into another crate.

Ordinary Rust callers need no verifier installed. Verifying the producer and a
separate consumer is a maintainer task: `make verus-identity-producer` proves
the producer alone, and `make verus-identity` runs fourteen steps and refuses
the PR unless each yields its intended outcome: the positive proof; an artefact
manifest binding the producer library, verification metadata, consumer imports,
source and lock digests, revision, target and tool versions; the ordinary
verifier-free consumer check; a negative control that changes one expected
value; the restored positive; changed-producer, identity-preservation and
wrong-cells controls; a route-reversal control; swapped-metadata and
missing-library controls refused before the perturbed pair is verified through
the same guarded route the positive step uses; a missing-metadata refusal; a
failed rebuild with old outputs present; and a final positive. The Verus and
Kani identity runs retain their raw per-step or per-harness logs and status
records so hosted failures remain inspectable. See the
[developers' guide](developers-guide.md#the-identity-proof-subject) for what
each step establishes and where its logs are kept.

### Copying and sharing

`Array::from_i64` moves your vector into the array's shared buffer, so building
an array does not copy its elements. Cloning an `Array` clones the handle.
`identity` returns its operand's handle rather than a new node, so collecting
it returns an array that shares the input buffer.

An addition allocates one output buffer and leaves both operands unchanged. A
failed addition publishes nothing: the destination is not handed back holding
the positions that succeeded before the overflow.

### Seeing which route ran

A prepared plan reports the engine that will run it and the distinct kernel
bodies its steps dispatch to, without executing the plan.
`PreparedPlan::route()` reads the same schedule `execute()` runs, so a
differential test cannot mistake a fallback for the route it meant to check.

```rust
fn main() -> Result<(), combobulate::ExpressionError> {
    use combobulate::{Array, NativeExecutor, add};

    let left = Array::from_i64(vec![1, 2, 3]);
    let right = Array::from_i64(vec![10, 20, 30]);
    let route = add()
        .apply(&left.expr(), &right.expr())
        .prepare(&NativeExecutor::sequential())?
        .route();
    assert_eq!(
        route.executor().name(),
        "native.sequential",
        "the only engine this release has"
    );
    let [kernel] = route.kernels() else {
        panic!("one addition dispatches to one kernel body");
    };
    assert_eq!(
        kernel.symbol(),
        "combobulate_kernel::elementwise_add::add_i64_into",
        "the addition step names the verified kernel body"
    );
    Ok(())
}
```

`Route`, `ExecutorId`, and `KernelId` implement `Display`; rendering the route
names the executor followed by its kernels, and a plan with no kernel renders
the executor alone.

`NativeExecutor::id()` returns the engine's `ExecutorId`. It is also the only
way to name the engine for an expression refused during preparation, which
never produces a plan. `KernelId::symbol()` returns the kernel function's crate
path on purpose: it is the identity the Verus provenance record binds, so a
route report and a proof record name the same executable body, and it may
change before 1.0. See [Route identity](revision-0.3.md#route-identity) in the
library changes for the migration note.

### Current limits

- I64 vectors only. There are no other dtypes, no nulls, and no scalars.
- Rank-one only, with no broadcasting and no scalar extension.
- `identity` and elementwise `add` only; the `comb!` notation arrives in 2.3.1.
- `NativeExecutor::sequential()` is the only executor: a minimal preview
  engine, not a backend choice.
- `PreparedPlan::route()` reports only the engine and the distinct kernel
  bodies a plan dispatches to; per-step explanation arrives with E006.
- Intermediate buffers live until the execution ends; freeing them earlier is
  task 2.3.5.

### Verification status

The shipped `add` kernel is checked locally with Verus; that result is not
admitted evidence. `make verus-kernel` runs the positive proof and rejects five
seeded wrapper mutants plus one body mutant, but the record it writes is a
development artefact under `tools/verifier-fixtures/verus-kernel/`. Admission
belongs to `PF05.proof@2.3.5`, which re-runs those proofs rather than adopting
the logs, so no proof claim in this guide is admitted evidence
([ADR-0009](adrs/adr-0009-proof-first-policy-and-evidence-gate.md)).

## Audit a source tree for trusted items

Run `scripts/trust_audit.py` to report every trusted item in Rust sources, in
the shape the evidence schema's `trust_audit.items` entries use.

```bash
scripts/trust_audit.py crates/combobulate-kernel
```

```json
[
  {
    "source": "crates/combobulate-kernel/src/lib.rs",
    "items": []
  }
]
```

Each argument is a file or a directory, and the command writes one JSON object
per audited source. A directory is expanded to the entry points Rust would
compile from it (`lib.rs`, `main.rs`, `mod.rs`, and every file under `tests/`,
`benches/`, and `examples/`), and the walk then follows `mod` declarations, so
a submodule is reported when, and only when, the crate compiles it.

An item carries its `item`, its `location` as `path:line:column`, and
`covered_by`, which is `null` unless the item names an assumption or an
exception declared in the repository's policy files. Use
`scripts/check_evidence.py` to admit evidence that cites an audit; see
[check proof-evidence records](#check-proof-evidence-records).

The command reads sources inside the repository only, because the driver paths
in its output are repository-relative and a path outside it has no such name.
It exits `0` when every source was audited, `1` when a source could not be (an
unreadable file, a path outside the repository, or a directory holding no Rust
entry point), and `2` for a usage error. A refusal matters: an empty audit is a
claim that a source holds no trusted items, so a source that could not be read
must fail the run rather than report nothing.

## Check proof-evidence records

Run
`uv run scripts/check_evidence.py --as-of YYYY-MM-DD [--require
proof|bounded|tested] spec/evidence/record.json`
to check one or more records. The date is required and makes exception
evaluation reproducible. The minimum level defaults to `tested`; `proof`,
`bounded`, and `tested` are the supported requirements. The command exits `0`
when every record meets the requirement, `1` when a record is admitted below
it, and `2` for unreadable input, a schema failure, or a usage error. A
verifier's verdict remains self-reported until a registered adapter validates
the cited log digest and supplies a matching result; registration by itself
cannot satisfy `proof` or `bounded`. Kani is registered and has an adapter, so
a Kani record that cites a committed log, its harness manifest, and that
manifest's sources is decided from those artefacts. The manifest must also bind
the `Cargo.toml` of each crate owning a bound source, because whether a crate's
string literals are code is read from it; a manifest that leaves it out refuses
its own audit. Verus is registered too: its adapter binds the record's result
manifest, checks the record's and the manifest's digests, and re-derives the
verdict from the manifest's positive log and negative controls. A Verus record
whose log, manifest, or bound sources the adapter cannot read falls back to
`self-reported` and is rejected.

The command reads the repository policy files by default. To check records
against alternate or temporary inputs, pass all relevant paths explicitly:

```bash
uv run scripts/check_evidence.py --as-of 2026-10-11 \
  --bindings /tmp/evidence-bindings.json \
  --exceptions /tmp/exceptions.json \
  --decisions /tmp/decisions.json \
  --roadmap /tmp/roadmap.json \
  spec/evidence/record.json
```

The four options default to `spec/evidence-bindings.json`,
`spec/exceptions.json`, `spec/decisions.json`, and `spec/roadmap.json`.

Records use schema version 2. Version 1 records are rejected; see the
[evidence-record migration notes](revision-0.2.md#evidence-record-schema-migration)
and the [producer reference](evidence-and-decision-records.md) before updating
a producer.
