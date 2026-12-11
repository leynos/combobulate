"""The parsed facts one Verus log carries.

The values here are plain data and compute nothing. ``extract.parse`` builds
them, ``decide.decide`` reads them, and the shell moves them between the two
without adding facts of its own.
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class FunctionResult:
    """One function's result in a ``--time-expanded`` run.

    ``success`` is Verus's own per-function verdict; ``rlimit`` is the SMT
    resource the function consumed, which the acceptance measurement reports.
    """

    name: str
    success: bool
    rlimit: int
    time_micros: int


@dataclass(frozen=True, slots=True)
class Summary:
    """The whole-run verification summary.

    ``partial`` records whether ``--verify-*`` selected a subset. A partial run
    is the corpus's skipped class: the unselected functions were not verified,
    so a witness that names one is unsatisfied.
    """

    verified: int
    errors: int
    partial: bool


@dataclass(frozen=True, slots=True)
class VerusLog:
    """One parsed log: its summary, per-function results and failure markers.

    ``tool_failure`` and ``unsupported`` carry the marker text that decided
    the class, so a verdict can name what it saw rather than only its result.
    """

    summary: Summary | None
    functions: tuple[FunctionResult, ...]
    errors: tuple[str, ...]
    tool_failure: str | None
    unsupported: str | None
    resource_exhausted: bool

    def function(self, name: str) -> FunctionResult | None:
        """Return the per-function result named ``name``, if the log has one.

        Examples
        --------
        A log without JSON has no per-function data, so every lookup is
        ``None`` and a witness cannot be satisfied by a bare summary.
        """
        return next(
            (result for result in self.functions if result.name == name),
            None,
        )