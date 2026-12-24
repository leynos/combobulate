#!/usr/bin/env python3
"""Run and record the ordinary, verifier-free identity consumer profile.

The proof profile compiles the same consumer with ``--features verus``. This
module drives the ordinary profile instead: it checks that the dependency graph
contains only the consumer and the producer, runs the binary, and records the
result in ``identity-ordinary.json`` next to the other proof logs.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from captured_command import CapturedResult, run_captured
from verus_identity_scratch import CONSUMER, ROOT

# Packages that would show a verifier, macro runtime or unrelated engine had
# leaked into the ordinary profile. The producer's `default-features = false`
# and the consumer's optional `vstd` keep them out.
FORBIDDEN_PACKAGES = ("vstd", "verus", "polars", "kani")
ALLOWED_PACKAGES = ("combobulate-identity", "identity-consumer")


def ordinary_environment(environment: dict[str, str]) -> dict[str, str]:
    """Return the environment for ordinary Cargo commands sharing one target."""
    result = dict(environment)
    result["CARGO_TARGET_DIR"] = str(ROOT / "target/identity-ordinary")
    return result


def graph_consumer(environment: dict[str, str]) -> CapturedResult:
    """Return the ordinary consumer's resolved feature graph."""
    argv = [
        "cargo",
        "tree",
        "--locked",
        "--offline",
        "--manifest-path",
        str(CONSUMER / "Cargo.toml"),
        "--prefix",
        "none",
        "-e",
        "features",
    ]
    return run_captured(argv, cwd=ROOT, env=ordinary_environment(environment))


def run_consumer(environment: dict[str, str], manifest: Path) -> CapturedResult:
    """Run one consumer manifest quietly and return its captured output."""
    argv = [
        "cargo",
        "run",
        "--quiet",
        "--locked",
        "--offline",
        "--manifest-path",
        str(manifest),
    ]
    return run_captured(argv, cwd=ROOT, env=ordinary_environment(environment))


def _package_line(line: str) -> bool:
    """Report whether a ``cargo tree`` line names a package and its version."""
    parts = line.strip().lstrip("│├└─ ").split()
    return (
        len(parts) >= 2
        and parts[1].startswith("v")
        and parts[1][1:2].isdigit()
    )


def _tree_packages(output: str) -> list[str]:
    """Return the package names on the package lines of a ``cargo tree`` output."""
    return sorted(
        {
            line.strip().lstrip("│├└─ ").split()[0]
            for line in output.splitlines()
            if _package_line(line)
        }
    )


def _tree_lines(output: str) -> list[str]:
    """Return only the package lines of a ``cargo tree`` output.

    Cargo writes transient lock notices such as ``Blocking waiting for file
    lock on package cache`` to standard error, which the capture merges into
    its output. Those lines are host queue telemetry, not graph rows, so the
    recorded graph omits them.
    """
    return [line for line in output.splitlines() if _package_line(line)]


def ordinary_output(result: CapturedResult) -> list[str]:
    """Return a run's output minus the compile-supervisor's wait notices.

    The supervisor prints ``[build-limits]`` progress lines on standard error
    while a build queues for a compiler slot. They are host queue telemetry,
    not the binary's output, so removing them keeps the recorded evidence
    deterministic across hosts.
    """
    return [
        line
        for line in result.output.splitlines()
        if not line.startswith("[build-limits]")
    ]


def _ordinary_graph_ok(exit_code: int, packages: list[str]) -> bool:
    """Report whether the ordinary graph names only the permitted packages.

    The check reads parsed package names, never the whole ``cargo tree`` row:
    a checkout path may contain ``verus``, ``polars`` or another forbidden word
    without putting that package in the graph.
    """
    return (
        exit_code == 0
        and packages == sorted(ALLOWED_PACKAGES)
        and not any(name in FORBIDDEN_PACKAGES for name in packages)
    )


def _ordinary_run_ok(result: CapturedResult) -> bool:
    """Report whether the consumer exited zero and printed exactly ``-3``."""
    lines = ordinary_output(result)
    return (
        result.exit_code == 0
        and bool(lines)
        and lines[0].strip() == "-3"
        and "warning:" not in "\n".join(lines)
        and "panicked" not in "\n".join(lines)
    )


def ordinary_check(
    environment: dict[str, str], cargo: str, log: Path
) -> tuple[bool, str]:
    """Run and record the ordinary consumer's graph and executable check.

    The evidence manifest is written only after both the graph and the binary
    pass, so a failing run leaves no validated-looking record behind.
    """
    del cargo  # ordinary Cargo runs use the same PATH-selected executable
    evidence = log.parent / "identity-ordinary.json"
    evidence.unlink(missing_ok=True)
    graph = graph_consumer(environment)
    run = run_consumer(environment, CONSUMER / "Cargo.toml")
    graph_lines = _tree_lines(graph.output)
    log.write_text(
        f"=== graph (exit {graph.exit_code}) ===\n"
        + "\n".join(graph_lines)
        + "\n"
        f"=== run (exit {run.exit_code}) ===\n"
        + "\n".join(ordinary_output(run))
        + "\n",
        encoding="utf-8",
    )
    packages = _tree_packages(graph.output)
    graph_clean = _ordinary_graph_ok(graph.exit_code, packages)
    run_ok = _ordinary_run_ok(run)
    ok = graph_clean and run_ok
    if ok:
        record = {
            "graph": {
                "packages": packages,
                "lines": graph_lines,
            },
            "run": {
                "exit_code": run.exit_code,
                "output": "\n".join(ordinary_output(run)) + "\n",
            },
        }
        evidence.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    rendered_run = "\n".join(ordinary_output(run))
    return ok, (
        f"graph packages {packages}, graph clean {graph_clean}, "
        f"ordinary exit {run.exit_code}, output {rendered_run!r}"
    )
