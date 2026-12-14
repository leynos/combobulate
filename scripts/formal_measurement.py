#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14,<3.15"
# dependencies = [
#     "cyclopts==5.2.0",
#     "jsonschema>=4,<5",
# ]
# ///
"""Transcribe hosted formal-verification measurements into acceptance records.

AC-08 and AC-02 are measured on the GitHub-hosted runner named in the controls,
never on the shared development host (decision D11). The measurement jobs write
raw wrapper records and verifier logs; this CLI turns them into
``spec/measurement-record.schema.json`` records and decides each outcome against
the frozen thresholds.

For example, the hosted job runs::

    uv run --script scripts/formal_measurement.py \
        --raw formal-raw --date 2026-12-11 --write
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Annotated

from cyclopts import App, Parameter
from jsonschema import validate

sys.path.insert(0, str(Path(__file__).resolve().parent))

from measurement_kani import ac02_record
from measurement_model import MEASUREMENTS, SCHEMA, MeasurementInputError, _inventory
from measurement_verus import ac08_record

app = App(help="Transcribe AC-08 and AC-02 raw measurements into records.")


@app.default
def main(
    *,
    raw: Annotated[Path, Parameter(help="Directory holding the raw artefacts")],
    date: Annotated[str, Parameter(help="Acceptance measurement date (YYYY-MM-DD)")],
    output: Annotated[Path, Parameter(help="Directory for the records")] = MEASUREMENTS,
    write: Annotated[bool, Parameter(help="Write the records")] = False,
) -> None:
    """Build and validate both acceptance records.

    Raises
    ------
    jsonschema.ValidationError
        When a record does not satisfy the measurement schema.
    """
    metadata = json.loads((raw / "metadata.json").read_text(encoding="utf-8"))
    records = []
    try:
        if (raw / "ac08.json").is_file():
            records.append(ac08_record(raw, metadata, date))
        if list(raw.glob("ac02-*.json")):
            records.append(ac02_record(raw, metadata, date, _inventory(metadata)))
    except MeasurementInputError as error:
        raise SystemExit(str(error)) from error
    if not records:
        raise SystemExit(f"{raw} holds neither an AC-08 nor an AC-02 measurement")
    schema = json.loads(SCHEMA.read_text(encoding="utf-8"))
    for record in records:
        validate(record, schema)
        if write:
            output.mkdir(parents=True, exist_ok=True)
            (output / f"{record['id']}.json").write_text(
                json.dumps(record, indent=2) + "\n", encoding="utf-8"
            )
        print(json.dumps(record, indent=2))


if __name__ == "__main__":
    app()