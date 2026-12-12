"""The Verus log parser behind the evidence gate's I/O shell.

The package is pure: it parses a captured log, decides it against a committed
result manifest, and returns dataclasses. The shell module owns every
filesystem and Git access, so the decision rules can be enumerated over
constructed inputs without a solver.

The corpus lives in ``scripts/tests/fixtures/verus_logs`` and reaches every
class ``log_parser_registration`` requires: verified, counterexample,
resource-exhausted, skipped, tool-error, an undetermined (unsupported) class,
and an unsatisfied witness.
"""

from __future__ import annotations

from .decide import (
    ACCEPTED,
    COUNTEREXAMPLE,
    FOCUSED,
    FULL_PROFILE,
    NOT_APPLICABLE,
    NOT_RUN,
    REJECTED_AS_INTENDED,
    REJECTED_OTHERWISE,
    RESOURCE_EXHAUSTED,
    SATISFIED,
    SKIPPED,
    TOOL_ERROR,
    UNSATISFIED,
    UNSUPPORTED,
    VERIFIED,
    Decision,
    decide,
)
from .extract import VerusLogError, parse
from .manifest import (
    Artefact,
    Control,
    Manifest,
    Witness,
    manifest_from_document,
)
from .model import FunctionResult, Summary, VerusLog
from .syntax import PARTIAL, SUPPORTED_VERSION

__all__ = [
    "ACCEPTED",
    "Artefact",
    "COUNTEREXAMPLE",
    "Control",
    "Decision",
    "FOCUSED",
    "FULL_PROFILE",
    "FunctionResult",
    "Manifest",
    "NOT_APPLICABLE",
    "NOT_RUN",
    "PARTIAL",
    "REJECTED_AS_INTENDED",
    "REJECTED_OTHERWISE",
    "RESOURCE_EXHAUSTED",
    "SATISFIED",
    "SKIPPED",
    "SUPPORTED_VERSION",
    "Summary",
    "TOOL_ERROR",
    "UNSATISFIED",
    "UNSUPPORTED",
    "VERIFIED",
    "VerusLog",
    "VerusLogError",
    "Witness",
    "decide",
    "manifest_from_document",
    "parse",
]