"""The Verus output grammar the parser recognizes.

Verus can print two things at once: human diagnostics and, under
``--output-json``, a machine-readable object. The text carries the failure
kinds; the JSON carries the counts and the per-function results. A log is
therefore read as both, and each marker below names one fact the decision
rules need.

Everything here is a constant or a compiled pattern. Nothing reads a file.
"""

from __future__ import annotations

import re

# The pinned release this corpus was captured from.
SUPPORTED_VERSION = "0.2026.09.06.8dea4a2"

# ``verification results:: 24 verified, 0 errors (partial ...)``.
SUMMARY = re.compile(
    r"(?m)^verification results:: (?P<verified>\d+) verified, "
    r"(?P<errors>\d+) errors(?P<suffix>[^\n]*)$"
)

# The suffix Verus appends when ``--verify-*`` selected a subset.
PARTIAL = "partial verification with `--verify-*`"

# The first line of the JSON object ``--output-json`` prints.
JSON_START = re.compile(r"(?m)^\{")

# A Verus goal that failed for a reason a counterexample explains. The parser
# keeps the whole ``error:`` line; these prefixes are what the decision rule
# matches, because a location line says nothing about the failure's kind.
COUNTEREXAMPLE = (
    "error: postcondition not satisfied",
    "error: precondition not satisfied",
    "error: assertion failed",
    "error: invariant not satisfied",
    "error: assertion failed at",
)
# The control tier admits only this kind: the plan's seeded mutants must fail
# a stated postcondition, not an assertion, precondition or invariant.
POSTCONDITION = "error: postcondition not satisfied"

# A solver budget exhausted, which is not a counterexample. The pinned release
# prints this per obligation and then aborts.
RESOURCE_EXHAUSTED = "Resource limit (rlimit) exceeded"

# A construct the verifier refuses to encode. This is the corpus's
# undetermined class: the tool neither verified nor found a counterexample.
UNSUPPORTED = "The verifier does not yet support"

# The shared helper's and the verifier's own pre-verification refusals. A log
# carrying one of these never reached an obligation, so it is a tool error
# whatever else it says.
TOOL_FAILURE = (
    "Verus proof file not found:",
    "Unrecognized option:",
    "option requires --verify-only-module or --verify-root",
    "failed to install",
    "thread caused non-unwinding panic",
    "panic in a destructor during cleanup",
)

# The abort summary, which counts the errors above it rather than being one.
ABORT_SUMMARY = "error: aborting due to"

# The source location a diagnostic points at: ``  --> path:line:column``.
# A control's rejection must name a location, so the diagnostic can be tied
# to a function rather than counted as an anonymous failure.
LOCATION = re.compile(r"(?m)^\s+--> \S+:\d+:\d+\s*$")

# The path and line inside one location line, so a diagnostic can be bound to
# the function whose source span contains it: ``--> path/to.rs:46:9``.
SOURCE_POSITION = re.compile(r"(?P<path>\S+):(?P<line>\d+):\d+")

# The caret row of a diagnostic excerpt: ``   |         ^^^^ failed this
# postcondition``. The carets underline exactly the clause the compiler marked
# as failed, so the marked source span can be read from the line above them.
MARKED = re.compile(r"(?m)^(?P<margin>\s*)\|(?P<carets>\s*\^+)")
