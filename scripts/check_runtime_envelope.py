"""Validate the Local API SSE corpus with jsonschema's Draft 2020-12 validator."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from jsonschema import Draft202012Validator, FormatChecker

# SHA-256 of the published assets at 0b43a89f. Check the bytes even in a
# shallow checkout, independently of generated and served schema agreement.
LOCKED = {
    "envelope": "72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee",
    "request": "8ecac0b3624d208d73fe6298cf98fe30188cbd4e37417bea21d3fb572777a2b0",
}


def reader(name):
    raw = Path(f"schemas/runtime_{name}_v1.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != LOCKED[name]:
        raise ValueError(f"Published v1 {name} bytes changed")
    schema = json.loads(raw)
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema, format_checker=FormatChecker())


def unique_object(pairs):
    obj = dict(pairs)
    if len(pairs) != len(obj):
        raise ValueError("Duplicate JSON key")
    return obj


def compare_decisions(sample, validator):
    # The independent fixture has two eight-frame pulses and a single task.
    # Use its known coordinates, without implementing a second stream parser.
    ordered = sample["ordered"]
    for i, row in enumerate(ordered):
        pulse, offset = divmod(i, 8)
        if (row["task_id"], row["pulse"], row["seq"]) != ("t", pulse + 1, offset + 1):
            raise ValueError(f"Unexpected position at frame {i}")
        if offset in (0, 7) and row["signal"]["type"] != ("pulse_start" if offset == 0 else "pulse_end"):
            raise ValueError(f"Unexpected pulse boundary at frame {i}")

    controls = {"date", "bad_date", "duplicate", "nested_duplicate", "gap",
                "future_parent", "mixed_task", "second_pulse", "provider"}
    if set(sample["decisions"]) != controls:
        raise ValueError("Incomplete reader comparison")
    for name, case in sample["decisions"].items():
        n = case["prefix"]
        try:
            row = json.loads(case["raw"], object_pairs_hook=unique_object)
        except ValueError as error:
            if name not in {"duplicate", "nested_duplicate"} or isinstance(error, json.JSONDecodeError):
                raise
            accepted = False
        else:
            if name == "provider":
                accepted = row == {"choices": [], "detail": ordered[0]} and not validator.is_valid(row)
            else:
                if name in {"duplicate", "nested_duplicate"}:
                    raise ValueError(f"Duplicate key lost in {name}")
                expected = ordered[n]
                parents = {v["frame_id"] for v in ordered[:n] if v["pulse"] == expected["pulse"]}
                accepted = (validator.is_valid(row)
                            and all(row[k] == expected[k] for k in ("task_id", "pulse", "seq", "frame_id"))
                            and ("parent_frame_id" not in row or row["parent_frame_id"] in parents))
        if case["accepted"] is not accepted:
            raise ValueError(f"Reader disagreement for {name}")
    print(f"Rust and Python agreed on {len(controls)} raw input and ordering decisions.")


def main():
    if os.environ.get("UPDATE_RUNTIME_SCHEMA") == "1":
        raise ValueError("Cannot update schemas in the verification gate")
    validator, requests = reader("envelope"), reader("request")
    bad_date = dict(version=1, frame_id="evt:t:1:1", task_id="t", pulse=1, seq=1,
                    emitted_at="bad-date", source="runtime", signal={"type": "pulse_start"})
    if not any(e.validator == "format" and e.json_path == "$.emitted_at"
               for e in validator.iter_errors(bad_date)):
        raise ValueError("Required date-time checker is inactive")
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "sample.json"
        subprocess.run(
            ["cargo", "test", "--locked", "--lib", "served_envelope_matches_serialized_signals"],
            env={**os.environ, "VEX_SCHEMA_SAMPLE": str(path)},
            check=True,
        )
        sample = json.loads(path.read_bytes())

    schema, frames = sample["schema"], sample["frames"]
    if schema != validator.schema or sample["request_schema"] != requests.schema:
        raise ValueError("Served schemas differ from published v1")
    if len(frames) != 20 or len(sample["requests"]) != 4 or len(sample["ordered"]) != 16:
        raise ValueError("Incomplete v1 corpus")
    for request in sample["requests"]:
        requests.validate(request)
        if requests.is_valid(dict(request, request_id="")):
            raise ValueError("Accepted an empty request ID")
    for frame in frames + sample["live"] + sample["ordered"]:
        validator.validate(frame)

    compare_decisions(sample, validator)
    first = frames[0]
    legacy = dict(first, turn=first["pulse"])
    del legacy["pulse"]
    deltas = [f["signal"] for f in frames if f["signal"]["type"] == "tool_call_arguments_delta"]
    if ["arguments" in delta for delta in deltas] != [True, False]:
        raise ValueError("Expected argument snapshots both present and omitted")
    invalid = [
        *sample["invalid"],
        legacy,
        dict(first, signal=dict(deltas[0], delta=False)),
        dict(first, signal=dict(deltas[1], invalid_json="false")),
        dict(first, version=2),
        dict(first, pulse="1"),
        dict(first, extra=True),
        *(dict(first, signal={"type": name}) for name in ("turn_start", "turn_end", "unknown")),
        *({k: v for k, v in first.items() if k != key} for key in schema["required"]),
    ]
    for frame in invalid:
        errors = list(validator.iter_errors(frame))
        if not errors:
            raise ValueError(f"Unexpectedly accepted envelope: {frame}")
        print(errors[0].json_path, errors[0].message)
    print(f"Validated {len(sample['live'])} loopback events, 4 requests, {len(frames)} SSE frames and rejected {len(invalid)} invalid envelopes.")


if __name__ == "__main__":
    main()
