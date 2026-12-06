# Architectural decision record (ADR) 0013: Independent reference oracle and route identity

## Status

Accepted on 2026-11-30, with the task 1.2.3 ExecPlan.

## Date

2026-11-30.

## Context

Combobulate records 75 golden cases in `spec/examples.json` and, before this
decision, only a Python documentation model evaluated them. Nothing showed that
the Rust library met the expectations the documentation recorded, and the
technical design (§14) requires two things this repository did not have:

1. an independent scalar reference evaluator for the core logical semantics,
   which "must not share optimized indexing or accumulation implementations
   with the routes it checks";
2. a test runner that "records selected execution routes so differential tests
   cannot accidentally compare the same fallback against itself".

A test that asks the library what a program means and then asks the library
whether the answer is right proves nothing. The comparison needs a second
opinion that cannot reach the first one's code, and the harness needs to know
which implementation each side actually is. Neither is a testing style
question: both are structural properties that decay silently under maintenance
unless something checks them.

ADR-0010 says the workspace holds "three crates". Task 1.2.2 already added a
fourth, `combobulate-test-macros`, and this decision adds a fifth. That
sentence therefore needs an amendment rather than an implied contradiction.

## Decision

### 1. The oracle is a separate crate with no dependency of any kind

`crates/combobulate-reference` implements the contracts from their text. It
declares no dependency, whether normal, build, or dev, for any target; it has
no build script, and is named by exactly one dependency edge: the root
package's dev-dependency. No shipped crate may reach it.

Four rules make this a compiler and metadata fact rather than a review
convention:

- OIB-1: no dependency of any kind, and no build script.
- OIB-2: every edge naming the crate comes from the root package with kind
  `dev`.
- OIB-3: its sources contain no `include!`, `include_str!`, `include_bytes!`,
  `#[path]` or `env!`, so no file outside the crate can enter it at compile
  time.
- OIB-4: a `Verdict`, which is the expected side of every comparison, can only
  be produced by `combobulate_reference::evaluate`. Its fields are private, it
  has no public constructor, and nothing converts into it.

A module under `tests/`, which is what FACADE-1 originally used, could import
the facade at any time; only a source scan would notice. A crate boundary makes
the prohibition a compile error.

### 2. Algorithmic diversity, not merely module separation

Where a production route uses a technique, the reference uses a different one.
For SC-12 the kernel scans with `i64::checked_add` and then writes with plain
`+`, while the reference widens each pair to `i128` and finds the least failing
position with `Iterator::position`. Types and schemas may be shared (the case
vocabulary is one example), but execution may not be, and no function body is
copied by hand from `src/` or `crates/combobulate-kernel/`.

### 3. Route identity is a small public observation

`PreparedPlan::route()` returns a `Route` naming the engine and the distinct
kernel bodies the plan's steps dispatch to, in first-use order.
`NativeExecutor::id()` returns the engine's `ExecutorId`, because a refused
expression never produces a plan and only the engine can name itself.

The route is derived from the same steps `execute()` runs, through an exhaustive
`kernel_of` match beside the engine's `run` match, so a new step variant
cannot be added without the route learning about it. `KernelId::symbol()`
exposes the kernel's crate path deliberately: it is the identity the Verus
provenance record binds, so a route report and a proof record name the same
executable body.

The API is a strict subset of what E006's `.explain()` will report. It is not
an explanation and does not anticipate one.

### 4. The oracle is a test-only crate in `default-members`

`crates/combobulate-reference` joins the workspace `default-members` even
though it is `publish = false`. `make test` and `make lint` run without
`--workspace`, so a crate outside `default-members` would have its unit tests
and lints silently skipped.

The reference is never cited as evidence for a proof-obligation component and
never stands in for a proof. Its correctness evidence is agreement with the 75
independently recorded expectations; the boundary evidence is the metadata and
source checks above.

### 5. The Python documentation model stays

`scripts/docs_validation/contract_examples.py` remains the design-time model
run by `make design-check`, and it keeps the seeded-mutation check that
`semantic_contracts.py` performs. The Rust replay owns implementation
conformance. `design.yml` runs without a Rust toolchain, the roadmap schedules
no deletion for task 1.2.3, and the developers' guide already distinguishes
"Superseded" from "Deleted after".

## Consequences

- A fault in an optimized body cannot reach the expected value by call or by
  inclusion: the code computing the expectation cannot call that body or
  include its source, and OIB-4 keeps a `Verdict` from being built out of a
  route's observation. The case's operands are still caller-supplied, so this
  is a guarantee about the computation, not about where the input came from;
  the replay evaluates the decoded case before it observes the route. Two
  independently written implementations can still make the same mistake, which
  H-1 and review cover.
- The reference is measured against the recorded expectations, so it is an
  oracle rather than a second opinion that agrees by construction.
- Adding an operation to the facade now has a place to record what the contract
  says it means, and the golden cases give that record a test.
- The workspace has five crates, two of which are test-only and neither of which
  is shipped. ADR-0010 is amended to say so.
- The reference crate's own unit tests cannot use `rstest`, because OIB-1 leaves
  it without any dev-dependency. They are plain `#[test]` functions looping
  over a case table.
- `formal.yml` triggers on any change under `crates/**`, so a reference change
  wakes the formal jobs even though they do not build it. Accepted; narrowing
  the trigger is left to a later workflow change.

## Alternatives considered

- **A module under `tests/`, like FACADE-1's refinement model.** Rejected: it
  can import the facade at any time, and only a source scan could notice. A
  crate boundary makes the prohibition a compile error.
- **A `#[doc(hidden)]` or `cfg(test)` route accessor.** Rejected: technical
  design §17.7 forbids a proof-only or test-only path that changes which kernel
  the production route dispatches to. The route the harness reads must be the
  route the plan runs.
- **Labelling routes in the harness.** Rejected: a self-written label cannot
  catch a substitute executor, which is exactly the V15 mutation it exists to
  catch.
- **Threading fault switches through the oracle.** Rejected: it gives the
  independent evaluator fault paths of its own. Seeded faults live only on the
  route side of the harness, and the contract seeded mutations stay where they
  are, in the Python model.
- **Keeping the reference outside `default-members`.** Rejected: its unit tests
  and lints would be silently skipped by every gate.

## References

- [Technical design](../technical-design.md) §14 and §17.
- [ADR-0006: numeric, validity, and reduction contracts](adr-0006-numeric-validity-and-reduction-contracts.md).
- [ADR-0010: workspace crate boundaries and build profiles](adr-0010-workspace-crate-boundaries-and-build-profiles.md),
  amended by this decision.
- [ADR-0012: minimal value and expression representation](adr-0012-minimal-value-and-expression-representation.md).
- [Developers' guide](../developers-guide.md), "Semantic-example replay".
- [ExecPlan for task 1.2.3](../execplans/1-2-3-independent-semantic-example-runner.md).
