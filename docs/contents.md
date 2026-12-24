# Documentation contents

[Documentation contents](contents.md).

This index covers Combobulate's proposed design and current development
scaffold. Design entries describe intended behaviour; they do not establish an
implemented API or completed verification.

## Product direction and design

- [Terms of reference](terms-of-reference.md): problem, users, goals, scope,
  constraints, and open decisions.
- [Context and ubiquitous language](context.md): vocabulary and boundaries.
- [Technical design](technical-design.md): array semantics, architecture,
  human-readable diagnostics, proof-first/public contracts, compile-time
  costing, and Polars capabilities.
- [Initial language reference](language-reference.md): verbs, conjunctions,
  modifiers, macros, and proposed execution/proof interfaces.
- [GIST roadmap](roadmap.md): Goals, Ideas, Steps, and Tasks, with dependencies
  and observable acceptance criteria.
- [Testable bets](testable-bets.md): experiments and explicit falsifiers.
- [Revision 0.2](revision-0.2.md): changes from the original design.
- [Library changes in this delivery](revision-0.3.md): the facade features,
  `BuildProfile`, the trust-audit command, and the Kani verdict binding.
- [Source register](references.md): technical sources and evidence limits.
- [Design validation](validation.md): documentation checks and outstanding
  implementation/verifier obligations.
- [Acceptance calibration](acceptance-calibration.md): measurements and
  extrapolation behind the pre-registered acceptance-control thresholds.
- [Evidence and decision records](evidence-and-decision-records.md): schemas,
  admission levels, reason codes, and producer obligations for governance
  records.
- [Decision register](decision-register.md): decisions that control
  acceptance, their authority, options, approval references, and ADRs.
- [ADR-0001: bootstrap the repository from the Rust build baseline](adrs/adr-0001-bootstrap-the-repository-from-the-rust-build-baseline.md):
  scaffold provenance, repository integration, and complexity repair boundaries.
- [ADR-0002: governance authority and exceptions](adrs/adr-0002-governance-authority-and-exceptions.md).
- [ADR-0003: initial release scope](adrs/adr-0003-initial-release-scope.md).
- [ADR-0004: licence and publication](adrs/adr-0004-licence-and-publication.md).
- [ADR-0005: pre-1.0 API and proof-interface policy][adr-0005].
- [ADR-0006: numeric, validity, and reduction contracts][adr-0006].
- [ADR-0007: `comb!` macro grammar and staging][adr-0007].
- [ADR-0008: acceptance-control pre-registration][adr-0008].
- [ADR-0009: proof-first policy and evidence gate][adr-0009].
- [ADR-0010: workspace crate boundaries and build profiles][adr-0010].
- [ADR-0012: minimal value and expression representation][adr-0012].
- [ADR-0013: independent reference oracle and route identity][adr-0013].
- [ADR-0014: one checked cardinality kernel under four readers][adr-0014].
- [ADR-0015: a verified producer crate for the identity consumer][adr-0015].

## Execution plans

- [Roadmap 1.1: resolve the decisions that control acceptance][roadmap-1-1]:
  ExecPlan for roadmap step 1.1, implemented in stacked pull requests.
- [Roadmap 1.2.1: establish the workspace and pinned profiles][roadmap-1-2-1]:
  ExecPlan for the facade, macro, and semantic-kernel workspace, approved and
  being implemented in one pull request for the whole plan.
- [Roadmap 1.2.1 continuation][roadmap-1-2-1-continuation]: progress record
  for EP-M3 to EP-M6, the milestones the closed delivery vehicle left unclaimed.
- [Roadmap 1.2.2: minimal ordinary application path][roadmap-1-2-2]: ExecPlan
  for the materialized values, deferred expression handles, and the verified
  elementwise `add` kernel.
- [Roadmap 1.2.4: checked cardinality kernel][roadmap-1-2-4]: approved
  ExecPlan for one checked cardinality kernel shared by runtime, constant
  evaluation, Kani, and Verus.
- [Roadmap 1.2.5: collection model and verified dependency][roadmap-1-2-5]:
  approved and implemented ExecPlan for the certified rank-one I64 view and its
  external identity consumer.

[roadmap-1-1]: execplans/1-1-resolve-acceptance-control-decisions.md
[roadmap-1-2-1]: execplans/1-2-1-establish-workspace-and-profiles.md
[roadmap-1-2-1-continuation]: execplans/1-2-1-ep-m3-and-ep-m4.md
[roadmap-1-2-2]: execplans/1-2-2-minimal-ordinary-application-path.md
[roadmap-1-2-4]: execplans/1-2-4-runtime-to-proof-cardinality-kernel.md
[roadmap-1-2-5]: execplans/1-2-5-export-collection-model-and-verified-dependency.md
[adr-0005]: adrs/adr-0005-pre-1-0-api-and-proof-interface-policy.md
[adr-0006]: adrs/adr-0006-numeric-validity-and-reduction-contracts.md
[adr-0007]: adrs/adr-0007-comb-macro-grammar-and-staging.md
[adr-0008]: adrs/adr-0008-acceptance-control-pre-registration.md
[adr-0009]: adrs/adr-0009-proof-first-policy-and-evidence-gate.md
[adr-0010]: adrs/adr-0010-workspace-crate-boundaries-and-build-profiles.md
[adr-0012]: adrs/adr-0012-minimal-value-and-expression-representation.md
[adr-0013]: adrs/adr-0013-independent-reference-oracle-and-route-identity.md
[adr-0014]: adrs/adr-0014-one-checked-cardinality-kernel-under-four-readers.md
[adr-0015]: adrs/adr-0015-a-verified-producer-crate-for-the-identity-consumer.md

## Project guides

- [User guide](users-guide.md): current availability and design examples.
- [Developer guide](developers-guide.md): contributor workflow and tooling.
- [Repository layout](repository-layout.md): paths and ownership boundaries.
- [Documentation style guide](documentation-style-guide.md): spelling,
  Markdown, ADR, RFC, and roadmap conventions.

## Rust reference material

- [Reliable testing through dependency injection](reliable-testing-in-rust-via-dependency-injection.md).
- [Rust doctest DRY guide](rust-doctest-dry-guide.md).
- [Rust testing with rstest fixtures](rust-testing-with-rstest-fixtures.md).
- [rstest-bdd user guide](rstest-bdd-users-guide.md).

## Engineering practice

- [Complexity antipatterns and refactoring strategies](complexity-antipatterns-and-refactoring-strategies.md).
- [Scripting standards](scripting-standards.md).

## Machine-readable design

The [specification directory](../spec/) contains vocabulary, examples, roadmap,
traceability, proof obligations/evidence schemas, cost cases, kernel contracts,
and backend capability plans. [Validation results](validation-results.json)
record the documentation model's latest execution, not Rust proof results.
[Revision comparison](revision-comparison.json) records the imported revision's
scope changes.
