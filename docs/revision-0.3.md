# Combobulate library changes in this delivery

Date: 11 November 2026. Status: delivered, unreleased. This note records what
changed in the library and the shipped scripts since the repository's last
tagged state, so a consumer upgrading from it knows what to read first. The
repository has never been published to crates.io and carries no tags, so
"upgrade" here means moving to a later commit from an earlier one.

The crate remains `0.1.0` with `publish = false`
([ADR-0004](adrs/adr-0004-licence-and-publication.md)). Nothing in this note
is a stability promise; [ADR-0005][adr-0005] still governs that.

## Who should read this

- A consumer who builds the facade and wants to know which items and features
  exist now.
- A producer who writes or checks proof-evidence records.
- A contributor who runs the gate profiles by hand.

If you only consume the design documents, nothing here changes them. The design
revision is recorded separately in [Revision 0.2](revision-0.2.md).

## Facade features and the native-only build

The facade now declares two features and enables both by default:
`macros = ["dep:combobulate-macros"]` and `polars = ["dep:polars"]`. A consumer
that must not compile Polars, or must not compile a procedural-macro crate,
selects the native-only route:

```toml
combobulate = { path = "…", default-features = false }
```

That build has no Polars dependency and no macro crate. The repository's own
end-to-end check is `tools/fixtures/native-consumer/`, which depends on the
facade exactly this way and asserts that its dependency graph contains no
Polars, glam, Kani, or Verus package.

`polars` is pinned to `0.55.2` with `default-features = false` and
`features = ["lazy"]`, matching the calibrated measurement. The choice, and the
reasoning behind a crate-private module rather than a fourth crate, are in
[ADR-0010](adrs/adr-0010-workspace-crate-boundaries-and-build-profiles.md).

## The `BuildProfile` item

`combobulate::BuildProfile` reports which features and target facts the running
binary was compiled with:

```rust
use combobulate::BuildProfile;

let profile = BuildProfile::current();
println!("{profile}");
```

The rendered line names the compiled backends and the target's pointer width,
for example `features: native, macros, polars; target usize: 64 bits`. Every
accessor is `const`, so a profile can be folded into constant context.

`BuildProfile` is a report of compiled features and target facts. It is **not**
a capability report: nothing may infer that an operation is supported from it.

### Gate profiles a contributor can select

`make` selects a build profile with `GATE_PROFILE`. The values are
`native-only`, `polars-enabled`, `both` (the default), and the two
single-feature isolation profiles `macros-only` and `polars-only`. A profile is
its own Cargo invocation, so feature unification cannot let one profile mask
another. `macros-only` and `polars-only` are deliberately not part of `both`:
they exist to catch a swap of the two feature flags. Their full suites would
spend the AC-07 budget, so the pull-request lane runs `make test-profiles`,
which builds only the `build_profiles` target under each of them, as the last
step of `polars-test`.

## Route identity

`PreparedPlan::route()` reports the engine a prepared plan will run on and the
distinct kernel bodies its steps dispatch to, without executing the plan:

```rust
use combobulate::{Array, NativeExecutor, add};

fn main() -> Result<(), combobulate::ExpressionError> {
    let left = Array::from_i64(vec![1, 2, 3]);
    let right = Array::from_i64(vec![10, 20, 30]);
    let route = add()
        .apply(&left.expr(), &right.expr())
        .prepare(&NativeExecutor::sequential())?
        .route();
    assert_eq!(route.executor().name(), "native.sequential");
    let [kernel] = route.kernels() else {
        panic!("one addition dispatches to one kernel body");
    };
    assert_eq!(
        kernel.symbol(),
        "combobulate_kernel::elementwise_add::add_i64_into"
    );
    Ok(())
}
```

The new items are `PreparedPlan::route()`, `NativeExecutor::id()`, and the types
`Route`, `ExecutorId` and `KernelId`. `NativeExecutor::id()` exists because an
expression refused at preparation never produces a plan, so only the engine can
name itself for that case. All three types implement `Display`; rendering a
route names the executor followed by its kernels, and a plan with no kernel
renders the executor alone.

`KernelId::symbol()` returns the kernel function's crate path on purpose. It is
the identity the Verus provenance record binds ([ADR-0013][adr-0013]), so a
route report and a proof record name the same executable body, and it may
change before 1.0.

The observation reports only the engine and the distinct kernels. Per-step
explanation arrives with E006. Nothing in this change alters the behaviour of
an existing operation, error or diagnostic.

## The trust-audit command

`scripts/trust_audit.py` reports every trusted item in Rust sources, in the
shape the evidence schema's `trust_audit.items` entries use. See
[the user guide](users-guide.md#audit-a-source-tree-for-trusted-items).

## The evidence gate admits a parsed Kani verdict

A proof-evidence record for Kani can now reach `bounded` or `proof` without its
verdict being self-reported. The gate binds three artefacts the record cites —
the log, the harness manifest, and the manifest's sources — and re-derives the
verdict itself. A record citing a log whose bytes changed, an unbound module,
or a manifest the parser cannot read is refused and falls back to
`self-reported`, which blocks verifier evidence.

A manifest must bind the `Cargo.toml` of every crate that owns one of its
sources. The scanner reads that manifest to decide whether the crate's string
literals are code, and a source whose owning manifest is unbound is refused
rather than read: otherwise the working tree could answer the question, and an
edit there could hide a trust item inside a source the record did bind.

The binding is per record and per manifest: a result is matched only when its
tool, log path and digest, and manifest path and digest all agree with the
record's own. Two records citing one capture against different manifests are
two verdicts, and neither can answer for the other.

A Verus record binds its result manifest — the positive log plus its negative
controls — and is decided from those artefacts. A log, manifest, or source it
cannot bind falls back to `self-reported` in the same way.

## The checked cardinality kernel

`combobulate::cardinality` reports the number of cells in a shape as
`Result<usize, Failure>`. It is a `const fn`, so the same body answers in a
constant and at run time:

```rust
use combobulate::{Failure, cardinality};

fn main() -> Result<(), Failure> {
    let cells = cardinality(&[2, 3, 4])?;
    assert_eq!(cells, 24, "the count is the product of the extents");
    Ok(())
}
```

The count is the product of the extents, not a cap or a running total. A zero
extent takes precedence over every later multiplication, so
`[usize::MAX, 2, 0]` has zero cells rather than an overflow. A prefix that
exceeds the I64 count bound — `usize::MAX >> 1` on a 64-bit target — is refused
with `Failure::CountTooLarge { rank }`, which names the shape's rank.

`Failure` is `#[non_exhaustive]`, and `CountTooLarge` is a new variant with code
`CountTooLarge` and the message "a rank-{rank} shape has more cells than the
I64 count can represent". The kernel body,
`combobulate_kernel::cardinality::checked_cardinality_within`, is the same
checked body verified by Verus and model-checked by Kani.

## Migration checklist

- Replace any `combobulate = { … }` dependency that relied on a featureless
  facade with an explicit feature choice, or accept the new defaults.
- If you must avoid Polars, set `default-features = false` and check that the
  build still reports the features you expect.
- If you produce evidence records, cite the harness manifest as the record's
  `result_artefacts` entry and bind your crate's `Cargo.toml` in that manifest's
  `sources`, alongside the sources it owns. A Kani record without a manifest
  is not decided from its log, and a manifest that leaves the owning manifest
  unbound refuses its own audit.
- Match `Failure::CountTooLarge` by reading its `rank` field and rendering it
  through the existing error surface. Exhaustive matching of `Failure` was
  already prevented by `#[non_exhaustive]`, and no existing behaviour changes.
- Run `make check-fmt`, `make lint`, and `make test` before committing; all
  three now iterate the profiles rather than building one.

[adr-0005]: adrs/adr-0005-pre-1-0-api-and-proof-interface-policy.md

[adr-0013]: adrs/adr-0013-independent-reference-oracle-and-route-identity.md
