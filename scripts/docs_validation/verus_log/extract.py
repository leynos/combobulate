"""Turn one captured Verus log into the facts the decision rules read.

The log is two documents in one stream: human diagnostics, and — when the run
used ``--output-json`` — a JSON object printed after them. The text is the only
source for *why* a run failed; the JSON is the reliable source for counts and
for per-function results. Both are read here, and nothing is inferred from a
message a run did not print.

Raises
------
VerusLogError
    When the text carries neither a verification summary nor a recognized
    failure marker, so the log is not a Verus result at all.
"""

from __future__ import annotations

import json
from typing import Any

from . import syntax
from .model import FunctionResult, Summary, VerusLog


class VerusLogError(ValueError):
    """A log that is not a Verus result the parser can classify."""


def parse(text: str) -> VerusLog:
    """Parse one captured log.

    Parameters
    ----------
    text
        The captured standard output and standard error, in order.

    Returns
    -------
    VerusLog
        The summary (when the run reached one), the per-function results from
        the JSON, the ``error:`` texts, and the failure markers.

    Raises
    ------
    VerusLogError
        When no summary and no recognized marker is present.

    Examples
    --------
    A tool refusal without a summary is still a log::

        >>> log = parse('Verus proof file not found: missing.rs\\n')
        >>> log.tool_failure is not None
        True
    """
    document = _document(text)
    log = VerusLog(
        summary=_summary(text, document),
        functions=_functions(document),
        errors=_errors(text),
        tool_failure=_marker(text, syntax.TOOL_FAILURE),
        unsupported=_marker(text, (syntax.UNSUPPORTED,)),
        resource_exhausted=syntax.RESOURCE_EXHAUSTED in text,
    )
    if log.summary is None and not any(
        (log.tool_failure, log.unsupported, log.resource_exhausted)
    ):
        raise VerusLogError("the log carries no verification result")
    return log


def _errors(text: str) -> tuple[str, ...]:
    """Return the failure diagnostics, excluding the summary's abort line."""
    return tuple(
        line
        for line in text.splitlines()
        if line.startswith("error:") and not line.startswith(syntax.ABORT_SUMMARY)
    )


def _document(text: str) -> dict[str, Any]:
    """Return the JSON object ``--output-json`` printed, or an empty mapping."""
    match = syntax.JSON_START.search(text)
    if match is None:
        return {}
    try:
        document, _ = json.JSONDecoder().raw_decode(text[match.start():])
    except json.JSONDecodeError:
        return {}
    return document if isinstance(document, dict) else {}


def _summary(text: str, document: dict[str, Any]) -> Summary | None:
    """Return the run's summary from the JSON, else from the text line."""
    summary = _json_summary(document)
    if summary is not None:
        return summary
    match = syntax.SUMMARY.search(text)
    if match is None:
        return None
    return Summary(
        verified=int(match["verified"]),
        errors=int(match["errors"]),
        partial=syntax.PARTIAL in match["suffix"],
    )


def _json_summary(document: dict[str, Any]) -> Summary | None:
    """Return the summary in the JSON verification results, if it is complete."""
    results = document.get("verification-results")
    if not isinstance(results, dict):
        return None
    if "verified" not in results:
        return None
    if "errors" not in results:
        return None
    partial = not bool(results.get("is-verifying-entire-crate", False))
    return Summary(
        verified=int(results["verified"]),
        errors=int(results["errors"]),
        partial=partial,
    )


def _functions(document: dict[str, Any]) -> tuple[FunctionResult, ...]:
    """Return one result per function from the time-expanded JSON.

    A function may be reported under more than one module breakdown. Success is
    conjoined, so a single failing report is never hidden by a later passing
    one: a witness is satisfied only when every report of it succeeded.
    """
    collected: dict[str, FunctionResult] = {}
    for entry in _breakdowns(document):
        name = entry.get("function")
        if not isinstance(name, str):
            continue
        success = bool(entry.get("success", False))
        result = FunctionResult(
            name=name,
            success=success,
            rlimit=int(entry.get("rlimit", 0)),
            time_micros=int(entry.get("time-micros", 0)),
        )
        previous = collected.get(name)
        if previous is not None and not previous.success:
            continue
        collected[name] = result
    return tuple(collected.values())


def _breakdowns(document: dict[str, Any]) -> list[dict[str, Any]]:
    """Return every ``function-breakdown`` entry the timing block holds."""
    modules = _document_value(document, "times-ms", "smt", "smt-run-module-times")
    if not isinstance(modules, list):
        return []
    entries: list[dict[str, Any]] = []
    for module in modules:
        entries.extend(_module_entries(module))
    return entries


def _document_value(document: Any, *keys: str) -> Any:
    """Return the value at a nested mapping path, or None when it is absent."""
    value = document
    for key in keys:
        if not isinstance(value, dict):
            return None
        value = value.get(key)
    return value


def _module_entries(module: Any) -> list[dict[str, Any]]:
    """Return the function-breakdown entries one module timing holds."""
    breakdown = _document_value(module, "function-breakdown")
    if not isinstance(breakdown, list):
        return []
    return [entry for entry in breakdown if isinstance(entry, dict)]


def _marker(text: str, markers: tuple[str, ...]) -> str | None:
    """Return the first marker line ``text`` contains, if any."""
    for line in text.splitlines():
        for marker in markers:
            if marker in line:
                return line.strip()
    return None