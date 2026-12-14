#!/usr/bin/env python3
"""Validate the explicit documentation pack and its committed evidence report.

Run ``python scripts/check_docs.py`` using scripts/requirements.txt. Default checks
are read-only; ``--write`` explicitly regenerates docs/validation-results.json
only after every source check passes. No network access occurs. Repository
Markdown and Rust gates remain authoritative for their independent inputs.
"""
from __future__ import annotations

import argparse
import ast
import json
import sys
from datetime import date
from functools import partial
from pathlib import Path

import export_roadmap
import generate_bets
import generate_decisions
import generate_reference
from jsonschema import ValidationError

from docs_validation.candidate_deferral import check_candidate_deferral
from docs_validation.context import ValidationContext, require, same_typed_value
from docs_validation.contract_examples import check_contract_examples
from docs_validation.contracts import (
    check_kernel_envelope, check_proof_evidence_envelope, check_revision_contracts,
)
from docs_validation.costs import check_cost_examples
from docs_validation.decisions import check_decision_register
from docs_validation.evidence_records import check_evidence_gate
from docs_validation.exceptions import check_exceptions
from docs_validation.freeze import check_frozen
from docs_validation.ledger import DocumentRenderer, LedgerDependencies, check_catalogue_and_roadmap
from docs_validation.markdown import check_markdown
from docs_validation.package_policy import check_package_policy
from docs_validation.preregistration import check_acceptance_controls
from docs_validation.revision_reader import (
    git_bytes_at_revision, git_head_revision, git_json_at_revision, working_tree_bytes,
)
from docs_validation.roadmap_status import check_roadmap_status
from docs_validation.semantic_contracts import check_macro_grammar, check_semantic_contracts
from docs_validation.semantics import check_examples
from docs_validation.log_parser_registration import check_log_parser_registration
from docs_validation.polars_confinement import check_polars_confinement
from docs_validation.proof_dependencies import check_proof_dependencies
from docs_validation.toolchain_profiles import check_toolchain_profiles
from docs_validation.trust_audit_check import check_trust_audit

ROOT = Path(__file__).resolve().parents[1]
LEDGER_DEPENDENCIES = LedgerDependencies(
    reference_generator=DocumentRenderer(
        generate_reference.render, generate_reference.START, generate_reference.END
    ),
    bet_generator=DocumentRenderer(generate_bets.render, generate_bets.START, generate_bets.END),
    decision_generator=DocumentRenderer(
        generate_decisions.render, generate_decisions.START, generate_decisions.END
    ),
    parse_roadmap=export_roadmap.parse_roadmap,
    export_roadmap=export_roadmap.export_text,
    roadmap_structure_error=export_roadmap.RoadmapStructureError,
)
NOT_RUN = [
    'Kani or Verus verification and downstream proof fixtures',
    'Rust constant evaluation or actual static cost certification',
    'Polars engine/capability/spill probes',
    'Rust compilation or doctests', 'Combobulate execution or backend conformance',
    'Actual trasic integration', 'Repository CI/markdownlint gates',
    'Nixie validation (no Mermaid diagrams supplied)',
    'Performance or memory benchmarks', 'Online link recheck from runtime',
]


def check_tool_sources(context: ValidationContext) -> None:
    """Parse delivered Python tooling and helper scripts; e.g. a syntax error in either fails."""
    paths = sorted((context.root / 'scripts').rglob('*.py'))
    for path in paths:
        ast.parse(path.read_text(), filename=str(path))
    context.record('python-tools', 'All delivered Python tool and helper-script files parse; generator, exporter, and checker execution also exercised their main paths.', len(paths))


def report_data(context: ValidationContext, status: str) -> dict:
    """Build in-memory evidence; a passing report explicitly names unperformed checks."""
    report = {'status': status, 'scope': 'documentation-pack-only',
              'checks': context.results}
    if status == 'pass':
        report['not_run'] = NOT_RUN
    return report


def collect_checks(context: ValidationContext) -> None:
    """Run source-only checks; the evidence report cannot affect their results.

    For example, collecting checks records the decision-register result::

        >>> context = ValidationContext(ROOT, source_revision=git_head_revision(ROOT))
        >>> collect_checks(context)
        >>> any(row['check'] == 'decision-register' for row in context.results)
        True
    """
    for path in context.json_paths():
        json.loads(path.read_text(encoding='utf-8'))
    for check in (
        check_markdown, partial(check_catalogue_and_roadmap, dependencies=LEDGER_DEPENDENCIES),
        check_decision_register, check_kernel_envelope,
        check_examples, check_revision_contracts,
        check_proof_evidence_envelope, check_cost_examples, check_tool_sources,
        check_contract_examples, check_semantic_contracts, check_macro_grammar,
        check_acceptance_controls, check_exceptions, check_evidence_gate,
        check_candidate_deferral, check_roadmap_status,
        check_package_policy, check_toolchain_profiles,
        check_trust_audit, check_log_parser_registration,
        check_polars_confinement, check_proof_dependencies,
    ):
        check(context)


def verify_report(context: ValidationContext, expected: dict) -> None:
    """Require the committed report to match execution; stale or fabricated evidence fails."""
    actual = context.load('docs/validation-results.json')
    require(same_typed_value(actual, expected),
            'Validation report drift: run python scripts/check_docs.py --write and review the changes')


def main(argv: list[str] | None = None) -> int:
    """Check sources and committed evidence; --write explicitly regenerates valid evidence."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true', help='Regenerate the evidence report after checks pass')
    parser.add_argument('--as-of', type=date.fromisoformat, help='Evaluation date (YYYY-MM-DD); no wall clock is read')
    parser.add_argument('--base-rev', help='Git revision whose frozen registers the working tree must not edit')
    args = parser.parse_args(argv)
    context = ValidationContext(ROOT, as_of=args.as_of)
    try:
        context = ValidationContext(ROOT, as_of=args.as_of, source_revision=git_head_revision(ROOT))
        collect_checks(context)
        freeze_summary = check_frozen(
            context, args.base_rev, partial(git_json_at_revision, context.root),
            partial(git_bytes_at_revision, context.root),
            partial(working_tree_bytes, context.root),
        )
        report = report_data(context, 'pass')
        if args.write:
            (context.root / 'docs/validation-results.json').write_text(
                json.dumps(report, indent=2) + '\n', encoding='utf-8'
            )
        else:
            verify_report(context, report)
    except (AssertionError, ValueError, ValidationError, OSError) as error:
        context.results.append({'check': 'failure', 'status': 'fail', 'detail': str(error)})
        print(json.dumps(report_data(context, 'fail'), indent=2))
        raise SystemExit(str(error)) from error
    print(json.dumps(report, indent=2))
    print(freeze_summary, file=sys.stderr)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
