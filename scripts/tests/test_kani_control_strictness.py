"""Require a Kani control to fail only the check its manifest declares.

A control that fails its seeded assertion while another check, a called
routine's check, an unwinding assertion or a solver timeout also failed has not
shown that the declared fault is what the run caught. These cases pin the
strict sole-failure rule in the decision function and the identity check that
uses its disposition.
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import check_kani_identity
from docs_validation.kani_log import (
    BOUNDS,
    CONTROL,
    FOCUSED,
    REJECTED_AS_INTENDED,
    REJECTED_OTHERWISE,
    VERIFIED,
    Decision,
    Harness,
    PropertyResult,
)
from docs_validation.kani_log.decide import _Observed, _rejected_as_intended
from docs_validation.kani_log.syntax import UNSUPPORTED_KIND


def assertion_failure(
    name: str, suffix: str = "assertion.1", description: str = "the seeded fault fires"
) -> PropertyResult:
    """Return one failed assertion check owned by ``name``."""
    return PropertyResult(f"{name}.{suffix}", "FAILURE", description)


class SoleFailureTests(unittest.TestCase):
    """Require the intended disposition only when the declared check alone failed."""

    def test_a_second_owned_failure_is_not_rejected_as_intended(self) -> None:
        """An extra failing assertion means the control did not isolate its fault."""
        control = Harness("h::k", CONTROL, (), "assertion.1")
        seen = _Observed(
            name="h::k",
            succeeded=False,
            properties=(
                assertion_failure("h::k"),
                assertion_failure("h::k", "assertion.2", "an unrelated assertion fails"),
            ),
        )
        self.assertFalse(
            _rejected_as_intended(control, seen),
            "two failed checks cannot be the single seeded rejection",
        )

    def test_a_foreign_failure_is_not_rejected_as_intended(self) -> None:
        """A failing assertion in a called routine denies the isolated-control claim."""
        control = Harness("h::k", CONTROL, (), "assertion.1")
        seen = _Observed(
            name="h::k",
            succeeded=False,
            properties=(assertion_failure("h::k"),),
            unattributed=(
                PropertyResult("core::fmt::Arguments::assertion.1", "FAILURE", "library failure"),
            ),
        )
        self.assertFalse(
            _rejected_as_intended(control, seen),
            "a foreign failure alongside the seeded assertion must reject the control otherwise",
        )

    def test_a_reported_unwinding_failure_rejects_an_assertion_control(self) -> None:
        """A reported unwinding failure means the bound also cut the run short."""
        control = Harness("h::k", CONTROL, (), "assertion.1")
        seen = _Observed(
            name="h::k",
            succeeded=False,
            properties=(assertion_failure("h::k"),),
            unwinding_reported=True,
        )
        self.assertFalse(
            _rejected_as_intended(control, seen),
            "an unwinding failure reported alongside the seeded assertion must reject the control",
        )

    def test_an_unwinding_control_may_fail_its_own_unwinding_check(self) -> None:
        """The strict rule must still admit a control whose declared check is unwinding."""
        control = Harness("h::k", CONTROL, (), "unwind.0")
        seen = _Observed(
            name="h::k",
            succeeded=False,
            properties=(
                PropertyResult("h::k.unwind.0", "FAILURE", "unwinding assertion loop 0"),
            ),
            unwinding_reported=True,
        )
        self.assertTrue(
            _rejected_as_intended(control, seen),
            "a control declaring the unwinding check is rejected as intended by that sole failure",
        )

    def test_a_timed_out_control_is_not_rejected_as_intended(self) -> None:
        """A timeout says the run did not finish, not that the seeded fault fired."""
        control = Harness("h::k", CONTROL, (), "assertion.1")
        seen = _Observed(
            name="h::k",
            succeeded=False,
            properties=(assertion_failure("h::k"),),
            timed_out=True,
        )
        self.assertFalse(
            _rejected_as_intended(control, seen),
            "a timed-out control cannot count as an intended rejection",
        )

    def test_an_unsupported_failure_is_not_rejected_as_intended(self) -> None:
        """Kani saying it could not model the code is not the seeded fault firing."""
        control = Harness("h::k", CONTROL, (), UNSUPPORTED_KIND)
        seen = _Observed(
            name="h::k",
            succeeded=False,
            properties=(
                PropertyResult(
                    f"h::k.{UNSUPPORTED_KIND}.1",
                    "FAILURE",
                    "unsupported construct",
                ),
            ),
        )
        self.assertFalse(
            _rejected_as_intended(control, seen),
            "an unsupported construct must not be accepted as the intended failure",
        )


class IdentityControlDispositionTests(unittest.TestCase):
    """Require the identity checker to demand the sole intended rejection."""

    def decision(self, controls: tuple[tuple[bool, str], ...]) -> Decision:
        """Return a verified decision carrying ``controls``."""
        return Decision(VERIFIED, BOUNDS, (), controls, FOCUSED)

    def test_a_rejected_otherwise_control_fails_the_identity_check(self) -> None:
        """The checker must not pass a control that failed for another reason."""
        problems = check_kani_identity._control_problems(
            101, self.decision(((True, REJECTED_OTHERWISE),))
        )
        self.assertTrue(
            problems,
            "a control rejected otherwise must produce a checker failure",
        )

    def test_a_control_with_extra_dispositions_fails_the_identity_check(self) -> None:
        """The manifest has one control; a second disposition must not be ignored."""
        problems = check_kani_identity._control_problems(
            101,
            self.decision(((True, REJECTED_AS_INTENDED), (True, REJECTED_AS_INTENDED))),
        )
        self.assertTrue(
            problems,
            "more than one control disposition must fail the identity checker",
        )

    def test_the_sole_intended_rejection_passes_only_when_kani_fails(self) -> None:
        """The positive control, plus the refusal of a zero exit status."""
        decision = self.decision(((True, REJECTED_AS_INTENDED),))
        self.assertEqual(
            check_kani_identity._control_problems(101, decision),
            [],
            "the sole intended rejection with a failing Kani exit must pass",
        )
        self.assertTrue(
            check_kani_identity._control_problems(0, decision),
            "a control exiting zero must fail even when a decision reports rejection",
        )

    def test_retained_status_and_log_are_written_for_each_harness(self) -> None:
        """The checker must leave the raw log and structured status on disk."""
        decision = self.decision(((True, REJECTED_AS_INTENDED),))
        entry = {"name": "h::k", "role": "control"}
        with tempfile.TemporaryDirectory() as directory:
            log_dir = Path(directory)
            check_kani_identity._retain(
                log_dir,
                entry,
                check_kani_identity._Retained(
                    101, "raw harness log\n", decision, ["a problem"]
                ),
            )
            self.assertEqual(
                (log_dir / "k.log").read_text(encoding="utf-8"),
                "raw harness log\n",
                "the raw harness log must be retained verbatim",
            )
            status = json.loads((log_dir / "k.status.json").read_text(encoding="utf-8"))
        self.assertEqual(status["exit_code"], 101, "the raw exit status must be retained")
        self.assertEqual(status["outcome"], VERIFIED, "the decision outcome must be retained")
        self.assertEqual(
            status["negative_controls"],
            [{"ok": True, "disposition": REJECTED_AS_INTENDED}],
            "the control disposition must be retained",
        )
        self.assertEqual(status["problems"], ["a problem"], "the checker problems must be retained")


if __name__ == "__main__":
    unittest.main()
