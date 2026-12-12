# Architectural decision record (ADR) 0014: One checked cardinality kernel under four readers

## Status

Accepted on 2026-12-11, with the task 1.2.4 ExecPlan.

## Date

2026-12-11.

## Context

Technical design §4.2 states the cardinality rule: a shape is a list of
non-negative extents, a scalar has shape `[]` and one cell, an empty vector has
shape `[0]` and zero cells, and any zero extent makes the count zero. The
product must be computed with checked arithmetic, and a zero extent must be
noticed before an intermediate product can overflow.

Before this decision the repository held three unconnected statements of the
rule: an unshipped `checked_cardinality` in the calibration probe
(`tools/calibration/cardinality-probe`), a zero-first product in the test-only
reference oracle (`crates/combobulate-reference`), and no cardinality function
at all in the shipped kernel. Nothing tied the probe's measured Verus budget,
the reference's I64 bound, and the kernel's arithmetic together.

Task 1.2.4 is the first attempt to falsify bet B01: one small executable kernel
can serve ordinary Rust, constant evaluation, Kani, and Verus. The calibration
probe showed that Kani did not discharge symbolic 64-bit multiplication within
its frozen budget, so the split of work between the two verifiers is itself a
decision. Bet B03 asks for both target-width profiles; only a 64-bit build,
Kani run, and hosted job exist.

The reference oracle and the language reference bound a count by I64
(`CountTooLarge`), while the kernel's arithmetic is bounded by `usize`. A
single body with a limit parameter can serve both, but only if the parameter is
part of the design rather than a facade afterthought.

## Decision

### 1. One body, with an inclusive limit

The shipped kernel is
`combobulate_kernel::cardinality::checked_cardinality_within(extents, limit)`,
with `checked_cardinality(extents)` as a one-line call passing `usize::MAX`.
The limit bounds the returned count; it does not model another target. The
strongest alternative ,  a `usize`-only body with an I64 comparison in the
facade ,  would put a second, unproved comparison on the public path.

The same body is executed, constant-evaluated, checked by Kani, and proved by
Verus. No `cfg(kani)`, `cfg(verus_keep_ghost)`, `cfg(test)`, or Cargo feature
selects a different body. Ghost annotations erase from every ordinary build.

### 2. The failure carries no position

The kernel error is the single-variant enum `CardinalityFailure::ExceedsLimit`.
The outcome is already deterministic, and a "least offending prefix" is
undefined for the empty shape under a zero limit. A position can be added later
as a further clause without weakening this contract.

### 3. The body has three steps

First, scan for a zero extent and return `Ok(0)`. Second, multiply left to
right with `checked_mul`, refusing when it reports overflow. Third, after the
loop, refuse when the product exceeds `limit`.

The zero scan returns before any multiplication. That lets Kani check zero
precedence over fully symbolic extents at no multiplication cost, and it makes
a seeded multiply-before-zero defect a visibly different body. Comparing with
the limit once, after the loop, keeps the loop invariant to
`acc == product(prefix)` and makes the empty shape under a zero limit fall out
correctly (`1 > 0`, refused) without a special case. An in-loop `acc <= limit`
invariant is false on entry when the limit is zero.

### 4. The public surface is one bounded query

`combobulate::cardinality(extents: &[usize]) -> Result<usize, Failure>` applies
the language's I64 count bound and maps a refusal to
`Failure::CountTooLarge { rank }`. It is a `const fn`, so a consumer can fold a
shape's count into a constant, and the same kernel body answers at run time.

It is a query on a shape, not a `PreparedPlan` operation: it gains no
`KernelId` or `Route`, and it lives in its own facade module because the plan
module is at the file-size limit. The developers' guide's "single call site"
rule becomes "one call site per kernel".

### 5. Target coverage is a checked value, not a certificate

`TargetFacts::proof_coverage` is a checked `const fn` reporting whether the
target's pointer width has pinned proof coverage. The pinned width is 64-bit
`usize`, tied by a test to `spec/toolchain-profiles.json`'s
`x86_64-unknown-linux-gnu` target. No certificate type is introduced: technical
design §18.4 defines a certificate as binding a graph, rule version, and
schedule, which belongs to task 2.4.2.

The kernel must stay buildable for any target, so an unsupported width is a
returned `Err`, not a compile error, and the runtime function stays available
everywhere because it is checked arithmetic. The Verus theorem holds for both
pointer widths Verus admits, but no 32-bit build, Kani run, or hosted job
exists, so B03's 32-bit half stays open.

### 6. Verus carries the product theorem; Kani carries witnesses and structure

Verus proves the unbounded statement for every slice length and extent value,
within acceptance control AC-08's measured budget on the hosted runner. AC-01
exceeded its wall and memory budgets and is retained as history; AC-08 budgets
the same direct invocation from the hosted observations (ADR-0008's 2026-12-12
amendment). Kani model-checks the compiled body at the target width for small
shapes, within AC-02's budget, without ever multiplying two symbolic extents.
This split follows the calibration evidence rather than a preference: AC-02's
frozen scope is structural harnesses.

The Kani harnesses live in a proof subject,
`tools/verifier-fixtures/kani-kernel/`, which depends on the kernel by path and
calls only its public functions. The `kani` crate therefore stays out of the
kernel's dependency closure.

### 7. One proof root per kernel, with per-kernel clause alphabets

Each kernel has its own positive root, contract file, mutant root, and body-
tier mutation. The cardinality proof rejects ten loop-free seeded mutants for
their intended clauses and one wrapping body for a loop invariant. The verdict
rules read the clause alphabet from the kernel's table entry, because `k1` to
`k5` and `c1` to `c6` name different statements.

## Alternatives considered

- **Ship the calibration probe's `checked_cardinality`.** Rejected: it takes
  `Vec<u64>`, returns `Option`, and is not `const`. It stays as the historical
  record of the AC-01 and AC-02 calibration; AC-08 is calibrated from the
  hosted AC-01 invocations instead.
- **A `usize`-only kernel with the I64 bound in the facade.** Rejected: a
  second, unproved comparison would sit on the public path.
- **A certificate type for unsupported targets.** Rejected: it would pre-empt
  task 2.4.2's term for a graph-bound certificate with no consumer today.
- **`#[cfg(kani)]` harnesses inside the kernel file.** Rejected: it would put
  the `kani` crate in the kernel's closure and harness code in the file the
  Verus root includes.
- **Kani on symbolic multiplication.** Rejected on measured evidence: the
  calibration probe did not discharge it within the frozen budget, and AC-02
  scopes Kani to structural harnesses.
- **One shared proof root for both kernels.** Rejected: a rejection would no
  longer name one body, which the developers' guide requires.

## Consequences

- The facade gains one function and one `Failure` variant. The crate is
  pre-1.0 (ADR-0005), so no compatibility layer is added.
- `scripts/verus_kernel.py` becomes a pipeline over a kernel table; the table
  and the record writer are separate modules so no deciding rule falls outside
  the record's bound source set.
- The 32-bit half of B03 remains open, recorded rather than implied.
- The public count is bounded by I64 even on a machine whose `usize` could hold
  more, because the language's count is I64 and the reference oracle refuses
  the same shapes.
- The semantic contract that owns shape queries (SC-08) gains an error clause
  and the golden example `EX96` for an unrepresentable count, so the refusal
  has an independent example.
- The developers' guide records the re-use policy: later shape, reshape, view,
  and cost code calls the kernel rather than opening its own product.

## References

- [Technical design](../technical-design.md) §4.2, §14 (V2), §17.2, §17.7,
  §18.1.
- [Language reference](../language-reference.md) V034 `size`.
- [Semantic contracts](../../spec/semantic-contracts.json) SC-08.
- [Testable bets](../testable-bets.md) B01, B03.
- [Acceptance controls](../../spec/acceptance-controls.json) AC-01, AC-02,
  AC-08.
- [ADR-0008: acceptance control pre-registration](adr-0008-acceptance-control-pre-registration.md).
- [ADR-0009: proof-first policy and evidence gate](adr-0009-proof-first-policy-and-evidence-gate.md).
- [ADR-0010: workspace crate boundaries and build profiles](adr-0010-workspace-crate-boundaries-and-build-profiles.md).
- [ADR-0012: minimal value and expression representation](adr-0012-minimal-value-and-expression-representation.md).
- [ADR-0013: independent reference oracle and route identity](adr-0013-independent-reference-oracle-and-route-identity.md).
- [ExecPlan for task 1.2.4](../execplans/1-2-4-runtime-to-proof-cardinality-kernel.md).
