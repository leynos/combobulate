"""Check the identity proof's pure parsing and verdict helpers.

The proof driver itself runs installed verifiers; these tests pin the pure
rules that decide a control's outcome: paired diagnostics, imported-artefact
selection, the ordinary consumer's output check and the mutation matching.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from captured_command import CapturedResult
from verus_identity_controls import (
    INHERITED_VARIABLES,
    Run,
    _positive_ok,
    summaries_end_with,
)
from verus_identity_mutations import DiagnosticExpectation, _diagnostics_match
from verus_identity_ordinary import (
    _ordinary_graph_ok,
    _ordinary_run_ok,
    _tree_packages,
    _tree_lines,
)
from verus_identity_scratch import (
    compiler_artifacts,
    consumer_externs,
    line_containing,
    lines_containing,
    located_diagnostics,
    producer_running_vir,
    replace_once,
    running_commands,
)


class PairedDiagnosticTests(unittest.TestCase):
    """Require a control to match the exact obligation it names."""

    def test_a_kind_and_path_from_separate_diagnostics_do_not_match(self) -> None:
        """The kind and location must belong to one diagnostic pair."""
        source = Path('/tmp/example/i64_vector.rs')
        output = (
            'error: assertion failed\n'
            f'  --> {source}:81:12\n'
            'error: postcondition not satisfied\n'
            f'  --> {source}:164:12\n'
        )
        expected = [DiagnosticExpectation(source, 81, 'postcondition not satisfied')]
        self.assertFalse(
            _diagnostics_match(output, Path('/tmp'), expected),
            'a postcondition diagnostic at another line must not satisfy the assertion obligation',
        )

    def test_relative_paths_resolve_against_the_given_base(self) -> None:
        """A consumer diagnostic names ``src/main.rs`` relative to its crate."""
        base = Path('/tmp/work/consumer')
        output = (
            'error: assertion failed\n'
            '  --> src/main.rs:102:16\n'
        )
        found = located_diagnostics(output, base)
        self.assertEqual(
            found,
            [('error: assertion failed', (base / 'src/main.rs').resolve(), 102)],
            'a relative diagnostic path must resolve against the crate base',
        )

    def test_one_expected_diagnostic_matches_exactly(self) -> None:
        """The positive control for the mismatch test above."""
        source = Path('/tmp/example/i64_vector.rs')
        output = (
            'error: assertion failed\n'
            f'  --> {source}:81:12\n'
        )
        self.assertTrue(
            _diagnostics_match(
                output, Path('/tmp'), [DiagnosticExpectation(source, 81, 'assertion failed')]
            ),
            'the exact paired diagnostic must match',
        )


class ImportedArtefactTests(unittest.TestCase):
    """Require the evidence helpers to read the actual build output."""

    def test_the_producer_running_line_derives_the_vir_path(self) -> None:
        """A failed producer build emits no JSON artifact, but its Running line names the output."""
        output = (
            '     Running `verus rustc --crate-name combobulate_identity '
            '--out-dir /tmp/out -C extra-filename=-abc123`\n'
        )
        self.assertEqual(
            producer_running_vir(output),
            Path('/tmp/out/libcombobulate_identity-abc123.vir'),
            'the Running line must derive the sibling vir path',
        )

    def test_consumer_externs_reads_the_producer_binding(self) -> None:
        """The imported producer library must be read from ``--extern``."""
        output = (
            '     Running `rustc --crate-name identity_consumer '
            '--extern combobulate_identity=/tmp/libcombobulate_identity-h.rmeta`\n'
        )
        self.assertEqual(
            consumer_externs(output),
            [('combobulate_identity', Path('/tmp/libcombobulate_identity-h.rmeta'))],
            'the consumer extern binding must be recorded as written',
        )

    def test_compiler_artifacts_skips_non_json_lines(self) -> None:
        """A build log interleaves prose and JSON."""
        output = (
            '   Compiling combobulate-identity v0.1.0\n'
            '{"reason":"compiler-artifact","target":{"name":"combobulate_identity"},'
            '"fresh":false,"features":["verus"],"filenames":["/tmp/x.rmeta"]}\n'
        )
        artifacts = compiler_artifacts(output, 'combobulate_identity')
        self.assertEqual(len(artifacts), 1, 'the JSON artifact must be parsed')
        self.assertFalse(artifacts[0]['fresh'], 'the artifact freshness must be preserved')


class OrdinaryProfileTests(unittest.TestCase):
    """Require the ordinary profile check to reject a verifier or bad output."""

    def test_the_ordinary_output_check_requires_exact_second_cell(self) -> None:
        """A panic or a warning is not an ordinary success."""
        self.assertTrue(
            _ordinary_run_ok(CapturedResult(0, '-3\n')),
            'the exact second cell exits zero and prints -3',
        )
        self.assertFalse(
            _ordinary_run_ok(CapturedResult(0, '7\n')),
            'a wrong printed value must fail the ordinary check',
        )
        self.assertFalse(
            _ordinary_run_ok(CapturedResult(0, 'warning: unused import\n-3\n')),
            'a build warning must fail the ordinary check',
        )

    def test_tree_packages_excludes_forbidden_verifiers(self) -> None:
        """The ordinary graph must not reach vstd or another verifier."""
        tree = (
            'identity-consumer v0.1.0 (/w/tools/verifier-fixtures/identity-consumer)\n'
            'combobulate-identity v0.1.0 (/w/crates/combobulate-identity)\n'
        )
        self.assertEqual(
            _tree_packages(tree),
            ['combobulate-identity', 'identity-consumer'],
            'the ordinary tree must name only the consumer and the producer',
        )

    def test_tree_parsing_ignores_cargo_lock_notices(self) -> None:
        """A cargo lock notice on stderr must not look like a package row."""
        tree = (
            'identity-consumer v0.1.0 (/w/tools/verifier-fixtures/identity-consumer)\n'
            'combobulate-identity v0.1.0 (/w/crates/combobulate-identity)\n'
            '    Blocking waiting for file lock on package cache\n'
        )
        self.assertEqual(
            _tree_packages(tree),
            ['combobulate-identity', 'identity-consumer'],
            'a Cargo lock notice must not become a package',
        )
        self.assertEqual(
            _tree_lines(tree),
            [
                'identity-consumer v0.1.0 (/w/tools/verifier-fixtures/identity-consumer)',
                'combobulate-identity v0.1.0 (/w/crates/combobulate-identity)',
            ],
            'the recorded graph must carry only package rows',
        )

    def test_a_build_limits_notice_does_not_fail_the_ordinary_output(self) -> None:
        """The compile-supervisor wait line is host telemetry, not binary output."""
        self.assertTrue(
            _ordinary_run_ok(
                CapturedResult(
                    0,
                    '-3\n[build-limits] identity_consumer: waiting for a compile slot\n',
                )
            ),
            'a supervisor wait notice must not fail an otherwise correct run',
        )

    def test_a_checkout_path_containing_a_forbidden_word_is_accepted(self) -> None:
        """The graph check reads package names, not the path in each row."""
        tree = (
            'identity-consumer v0.1.0 (/work/verus/polars/vstd/kani/identity-consumer)\n'
            'combobulate-identity v0.1.0 (/work/verus/polars/vstd/kani/crates/combobulate-identity)\n'
        )
        packages = _tree_packages(tree)
        self.assertEqual(
            packages,
            ['combobulate-identity', 'identity-consumer'],
            'the checkout path must not change the parsed package set',
        )
        self.assertTrue(
            _ordinary_graph_ok(0, packages),
            'a permitted two-package graph must pass even when its checkout path names forbidden words',
        )
        self.assertFalse(
            _ordinary_graph_ok(0, ['combobulate-identity', 'identity-consumer', 'vstd']),
            'a forbidden package in the graph must still fail',
        )


class SummaryTailTests(unittest.TestCase):
    """Require the trailing summaries to be checked, ignoring only earlier clean ones."""

    def test_a_leading_vstd_summary_is_tolerated(self) -> None:
        """A cold shared target prints vstd before the producer and consumer."""
        output = (
            'verification results:: 1864 verified, 0 errors\n'
            'verification results:: 12 verified, 0 errors\n'
            'verification results:: 6 verified, 0 errors\n'
        )
        self.assertTrue(
            summaries_end_with(output, [(12, 0), (6, 0)]),
            'the tail must match after an earlier clean dependency summary',
        )

    def test_an_earlier_error_is_not_tolerated(self) -> None:
        """An error in an earlier summary means the run did not verify cleanly."""
        output = (
            'verification results:: 1 verified, 1 errors\n'
            'verification results:: 12 verified, 0 errors\n'
        )
        self.assertFalse(
            summaries_end_with(output, [(12, 0)]),
            'an earlier summary with an error must fail the tail check',
        )

    def test_an_empty_tail_or_missing_summary_is_refused(self) -> None:
        """No summary cannot be a clean verification result."""
        self.assertFalse(summaries_end_with('', []), 'an empty tail must be refused')
        self.assertFalse(
            summaries_end_with('verification results:: 12 verified, 0 errors', [(12, 0), (6, 0)]),
            'a shorter summary list than the expected tail must fail',
        )

    def test_positive_requires_the_producer_and_consumer_tail(self) -> None:
        """Two clean summaries are insufficient when the consumer is absent."""
        cold = (
            'verification results:: 1864 verified, 0 errors\n'
            'verification results:: 12 verified, 0 errors\n'
            'verification results:: 6 verified, 0 errors\n'
        )
        self.assertTrue(
            _positive_ok(Run(0, 1882, 0, cold)),
            'the producer and consumer clean tail must pass even after a cold vstd summary',
        )
        dependency_and_producer = (
            'verification results:: 1864 verified, 0 errors\n'
            'verification results:: 12 verified, 0 errors\n'
        )
        self.assertFalse(
            _positive_ok(Run(0, 1876, 0, dependency_and_producer)),
            'a dependency and producer must not stand in for the missing consumer',
        )
        self.assertFalse(
            _positive_ok(Run(1, 18, 0, cold)),
            'a non-zero positive exit must fail even with the right summaries',
        )


class InheritedVariableTests(unittest.TestCase):
    """Verus must not inherit build overrides that change its target."""

    def test_cargo_build_target_is_unset_for_verus_runs(self) -> None:
        """An exported CARGO_BUILD_TARGET must not reach cargo-verus."""
        self.assertIn(
            'CARGO_BUILD_TARGET',
            INHERITED_VARIABLES,
            'the verifier must clear CARGO_BUILD_TARGET like its toolchain variables',
        )


class SourceEditTests(unittest.TestCase):
    """Require a control substitution to change exactly one site."""

    def test_replace_once_refuses_missing_or_multiple_matches(self) -> None:
        """A no-op substitution must not count as a mutation."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'source.rs'
            path.write_text('a\na\n', encoding='utf-8')
            self.assertFalse(replace_once(path, 'a', 'b'), 'two matches must be refused')
            self.assertFalse(replace_once(path, 'z', 'b'), 'no match must be refused')
            path.write_text('a\n', encoding='utf-8')
            self.assertTrue(replace_once(path, 'a', 'b'), 'one match must apply')
            self.assertEqual(path.read_text(encoding='utf-8'), 'b\n', 'the one site must change')

    def test_line_helpers_report_unique_and_all_lines(self) -> None:
        """Location helpers must not guess among multiple matches."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'source.rs'
            path.write_text('x\nmatch\ny\nmatch\n', encoding='utf-8')
            self.assertIsNone(line_containing(path, 'match'), 'a repeated needle is not unique')
            self.assertEqual(lines_containing(path, 'match'), (2, 4), 'all matching lines are kept')
            self.assertIsNone(line_containing(path, 'absent'), 'an absent needle has no line')


class RunningCommandTests(unittest.TestCase):
    """Require Cargo Running lines to be recognised exactly."""

    def test_running_commands_are_extracted_in_order(self) -> None:
        """A build may print several Running lines."""
        output = (
            '     Running `/tmp/verus rustc --crate-name a`\n'
            '     Running `/tmp/verus rustc --crate-name b`\n'
        )
        self.assertEqual(
            running_commands(output),
            ['/tmp/verus rustc --crate-name a', '/tmp/verus rustc --crate-name b'],
            'both Running commands must be captured in order',
        )


if __name__ == '__main__':
    unittest.main()
