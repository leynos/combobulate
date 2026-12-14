"""Decide a Verus verdict from a parsed log and its manifest.

The rules are pure: they read a :class:`VerusLog` and a :class:`Manifest` and
return what the evidence gate should be told. Nothing here runs a solver,
touches the filesystem, or reads a clock.

Precedence matters. A tool refusal and an unsupported construct both abort
before an obligation is reached, so they outrank a summary that happens to be
present. A resource limit exhausted is a budget result, not a counterexample.
A partial run verified what it selected and skipped the rest, which is how this
corpus reaches the skipped class and an unsatisfied witness.
"""

from __future__ import annotations

from dataclasses import dataclass

from . import syntax
from .model import FunctionResult, Summary, VerusLog
from .manifest import Control, Manifest

# Outcomes, matching the evidence schema's vocabulary.
VERIFIED = "verified"
COUNTEREXAMPLE = "counterexample"
RESOURCE_EXHAUSTED = "resource-exhausted"
UNSUPPORTED = "unsupported"
SKIPPED = "skipped"
TOOL_ERROR = "tool-error"

# Bounds and run modes the gate understands.
NOT_APPLICABLE = "not-applicable"
FULL_PROFILE = "full-profile"
FOCUSED = "focused"

# Witness and control observations.
SATISFIED = "satisfied"
UNSATISFIED = "unsatisfied"
REJECTED_AS_INTENDED = "rejected-as-intended"
REJECTED_OTHERWISE = "rejected-otherwise"
ACCEPTED = "accepted"
NOT_RUN = "not-run"


@dataclass(frozen=True, slots=True)
class Decision:
    """What one log plus its manifest proves about the claim.

    ``witness_statuses`` is ordered as the manifest lists the witnesses, so a
    record's ``success_witnesses`` can be compared position by position.
    ``negative_controls`` pairs the required flag with the observation.
    """

    outcome: str
    bounds: str
    witness_statuses: tuple[str, ...]
    negative_controls: tuple[tuple[bool, str], ...]
    run_mode: str
    reason: str


def decide(
    log: VerusLog, manifest: Manifest, control_logs: dict[str, VerusLog]
) -> Decision:
    """Decide one Verus claim.

    Parameters
    ----------
    log
        The positive root's parsed log.
    manifest
        The result manifest naming the witnesses, controls and sources.
    control_logs
        Each control's parsed log, keyed by its function name. An absent entry
        is an unrun control, never an assumed rejection.

    Returns
    -------
    Decision
        The outcome, the witness and control observations, and the run mode.

    Examples
    --------
    A verified whole-crate run with every witness present is ``verified`` and
    ``full-profile``::

        >>> log = parse('verification results:: 2 verified, 0 errors\\n')
        >>> decide(log, manifest, {}).run_mode
        'full-profile'
    """
    outcome = _outcome(log)
    witnesses = tuple(
        _witness(log, witness.function) for witness in manifest.witnesses
    )
    controls = tuple(
        _control(manifest_control, control_logs)
        for manifest_control in manifest.controls
    )
    run_mode = _run_mode(log)
    return Decision(
        outcome=outcome,
        bounds=NOT_APPLICABLE,
        witness_statuses=witnesses,
        negative_controls=controls,
        run_mode=run_mode,
        reason=_reason(log, outcome),
    )


def _outcome(log: VerusLog) -> str:
    """Classify one positive log, in the precedence the module documents."""
    if log.tool_failure is not None:
        return TOOL_ERROR
    if log.unsupported is not None:
        return UNSUPPORTED
    if log.resource_exhausted:
        return RESOURCE_EXHAUSTED
    if log.summary is None:
        return TOOL_ERROR
    if log.summary.errors > 0:
        return _failed_outcome(log)
    if log.errors:
        # A summary can report zero errors while the diagnostics above it
        # name a failure, for example a postcondition violation the summary
        # did not count. The diagnostics are the more specific evidence, so a
        # log carrying one is never ``verified``. Positive fixtures carry no
        # ``error:`` block, so this cannot reject a genuine pass.
        return _failed_outcome(log)
    if log.summary.partial:
        return SKIPPED
    if log.summary.verified == 0:
        return SKIPPED
    return VERIFIED


def _failed_outcome(log: VerusLog) -> str:
    """Classify a log that reached a summary reporting errors."""
    if any(error.startswith(syntax.COUNTEREXAMPLE) for error in log.errors):
        return COUNTEREXAMPLE
    return TOOL_ERROR


def _witness(log: VerusLog, name: str) -> str:
    """A witness is satisfied only when its own function was verified.

    In a partial run the JSON lists every function of the selected module with
    ``success`` true but a zero resource for the ones the selection skipped, so
    success alone would claim an unverified witness. A zero-resource entry in a
    partial run was not verified; in a whole-crate run it was, trivially.
    """
    result = log.function(name)
    if result is None or not result.success:
        return UNSATISFIED
    if _partial_witness(log, result):
        return UNSATISFIED
    return SATISFIED


def _partial_witness(log: VerusLog, result: FunctionResult) -> bool:
    """Return whether a partial run skipped this zero-resource entry."""
    if log.summary is None:
        return False
    if not log.summary.partial:
        return False
    return result.rlimit == 0


def _control(control: Control, control_logs: dict[str, VerusLog]) -> tuple[bool, str]:
    """A required control is rejected only by its own diagnostic.

    A control log that failed for a budget or tool reason is
    ``rejected-otherwise``: the run did not establish the defect's rejection,
    so the record cannot count it. A counterexample log must name this
    control's function as failed and carry the control's declared diagnostic
    for it; a counterexample from another function, or a different failure of
    this one, is not the rejection the manifest describes.
    """
    name = control.function
    log = control_logs.get(name)
    if log is None:
        return (True, NOT_RUN)
    outcome = _outcome(log)
    if (
        outcome == COUNTEREXAMPLE
        and _control_failed(log, name)
        and _control_diagnostic(log, control)
    ):
        return (True, REJECTED_AS_INTENDED)
    if outcome == VERIFIED:
        return (True, ACCEPTED)
    return (True, REJECTED_OTHERWISE)


def _control_failed(log: VerusLog, name: str) -> bool:
    """Return whether the named control was the one function measured, failed.

    A control log is produced with ``--verify-function=<name>``: the selected
    function carries a non-zero rlimit and every other function in the module
    is skipped at zero. Requiring exactly one measured function, matching the
    control and failed, binds the counterexample to this control.
    """
    measured = [result for result in log.functions if result.rlimit > 0]
    return (
        len(measured) == 1
        and _name_matches(measured[0].name, name)
        and not measured[0].success
    )


def _control_diagnostic(log: VerusLog, control: Control) -> bool:
    """Return whether one diagnostic is the declared failure at its own clause.

    The declared text is the clause source line, so a control that fails a
    different obligation of the same function is not the rejection the
    manifest describes. The clause must be the one the compiler *marked* as
    failed, not merely text quoted somewhere in the block: a diagnostic that
    fails C2 but mentions C1 in a trailing comment would otherwise satisfy a
    C1 control. Reading the caret row's span from the source line above it
    binds the clause to the actual failure.

    Both facts must be read from the same diagnostic block: a C2 postcondition
    failure and a separate diagnostic that happens to quote C1 are two
    observations, not the rejection of C1. The block must also open with the
    postcondition diagnostic the plan admits; an assertion, precondition or
    invariant that quotes the clause is a different failure kind. A block with
    no source location names no function, so it cannot be evidence about this
    control; when one does carry a location, :func:`_control_failed` has
    already established that this control was the run's only measured
    function, so a diagnostic the run emitted belongs to it.
    """
    return any(
        error.startswith(syntax.POSTCONDITION)
        and syntax.LOCATION.search(error) is not None
        and any(
            control.expected_failure in clause
            for clause in _marked_clauses(error)
        )
        for error in log.errors
    )


def _marked_clauses(block: str) -> list[str]:
    """Return the source spans a diagnostic's caret rows underline.

    Each caret row underlines the clause directly above it. The span is
    sliced out of that line by column, so C1 quoted in a trailing comment of
    a C2 failure is not counted: only the underlined clause is.
    """
    clauses: list[str] = []
    lines = block.splitlines()
    for index, line in enumerate(lines):
        match = syntax.MARKED.match(line)
        if match is None or index == 0:
            continue
        carets = match["carets"]
        start = len(carets) - len(carets.lstrip())
        end = start + len(carets.strip())
        clauses.append(_span(lines[index - 1], start, end))
    return clauses


def _span(source: str, start: int, end: int) -> str:
    """Return the source text a caret row underlines, aligned on the gutter.

    The caret margin and the source line share the ``|`` gutter, so the
    columns are counted after the gutter on both. A source line without the
    gutter is malformed: the caret columns cannot be aligned to it, and
    returning the whole line would let a clause quoted in a trailing comment
    match. It yields no clause, so the control fails closed.
    """
    gutter = source.find("|")
    if gutter < 0:
        return ""
    return source[gutter + 1:][start:end].strip()


def _named_result(log: VerusLog, name: str) -> FunctionResult | None:
    """Return the named function's result, allowing a module prefix."""
    exact = log.function(name)
    if exact is not None:
        return exact
    return next(
        (result for result in log.functions if _name_matches(result.name, name)),
        None,
    )


def _name_matches(candidate: str | None, name: str) -> bool:
    """Match an exact function name or one with a ``::`` module prefix."""
    return candidate is not None and (
        candidate == name or candidate.endswith(f"::{name}")
    )


def _run_mode(log: VerusLog) -> str:
    """A selection run is focused; a whole-crate run is full-profile."""
    if log.summary is not None and not log.summary.partial:
        return FULL_PROFILE
    return FOCUSED


def _reason(log: VerusLog, outcome: str) -> str:
    """Name the fact that decided the outcome, for the record's detail."""
    if log.tool_failure is not None:
        return log.tool_failure
    if log.unsupported is not None:
        return log.unsupported
    if log.resource_exhausted:
        return syntax.RESOURCE_EXHAUSTED
    return _summary_reason(log.summary)


def _summary_reason(summary: Summary | None) -> str:
    """Render the summary fact that decided a run with no failure marker."""
    if summary is None:
        return "no verification summary"
    if summary.partial:
        return "partial verification"
    return f"{summary.verified} verified, {summary.errors} errors"