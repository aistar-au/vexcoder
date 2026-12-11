"""Validate representative runtime SSE frames against the served JSON Schema."""
import json
from pathlib import Path
import sys

from jsonschema import Draft202012Validator


def validate(capture):
    schema = capture["schema"]
    frames = capture["frames"]
    Draft202012Validator.check_schema(schema)
    validator = Draft202012Validator(schema, format_checker=Draft202012Validator.FORMAT_CHECKER)
    problems = []
    emitted = set()
    for frame in frames:
        kind = frame["signal"]["type"]
        emitted.add(kind)
        for error in validator.iter_errors(frame):
            where = ".".join(map(str, error.absolute_path)) or "envelope"
            # Avoid dumping complete payloads into CI diagnostics.
            message = str(error.validator)
            if error.validator == "required":
                message = ", ".join(sorted(set(error.validator_value) - set(error.instance)))
            elif error.validator == "additionalProperties":
                unknown = set(error.instance) - set(error.schema.get("properties", {}))
                message = ", ".join(sorted(unknown))
            problems.append(f"{kind}: {where}: {error.validator}: {message}")
    declared = {
        schema["$defs"][branch["$ref"].rsplit("/", 1)[1]]["properties"]["type"]["const"]
        for branch in schema["$defs"]["runtime_signal"]["oneOf"]
    }
    for kind in sorted(emitted - declared):
        problems.append(f"emitted discriminator missing from served schema: {kind}")
    for kind in sorted(declared - emitted):
        problems.append(f"schema discriminator missing from emitted fixtures: {kind}")
    for problem in problems:
        print(problem, file=sys.stderr)
    print(f"Validated {len(frames)} captured SSE frames against the served schema.")
    return int(bool(problems))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check_tool_evidence_contract.py CAPTURE.json")
    sys.exit(validate(json.loads(Path(sys.argv[1]).read_text())))
