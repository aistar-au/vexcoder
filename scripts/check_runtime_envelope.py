"""Validate the Local API SSE corpus with jsonschema's Draft 2020-12 validator."""

import json
import os
from pathlib import Path
import subprocess
import tempfile

from jsonschema import Draft202012Validator


def main():
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "sample.json"
        subprocess.run(
            ["cargo", "test", "--locked", "--lib", "served_envelope_matches_serialized_signals"],
            env={**os.environ, "VEX_SCHEMA_SAMPLE": str(path)},
            check=True,
        )
        sample = json.loads(path.read_bytes())

    schema, frames = sample["schema"], sample["frames"]
    Draft202012Validator.check_schema(schema)
    validator = Draft202012Validator(schema)
    Draft202012Validator.check_schema(sample["request_schema"])
    requests = Draft202012Validator(sample["request_schema"])
    for request in sample["requests"]:
        requests.validate(request)
        if requests.is_valid(dict(request, request_id="")):
            raise ValueError("Accepted an empty request ID")
    for frame in frames + sample["live"]:
        validator.validate(frame)

    first = frames[0]
    legacy = dict(first, turn=first["pulse"])
    del legacy["pulse"]
    deltas = [f["signal"] for f in frames if f["signal"]["type"] == "tool_call_arguments_delta"]
    if ["arguments" in delta for delta in deltas] != [True, False]:
        raise ValueError("Expected argument snapshots both present and omitted")
    invalid = [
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
    print(f"Validated {len(sample['live'])} live events, 4 requests, {len(frames)} SSE frames and rejected {len(invalid)} invalid envelopes.")


if __name__ == "__main__":
    main()
