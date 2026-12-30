#!/usr/bin/env python3
"""Read-only controls for Vexcoder v1. Run from a clone containing the lock."""
import hashlib
from importlib.metadata import version
import json
import subprocess
from jsonschema import Draft202012Validator, FormatChecker

BASE = "7a32cae788525a2ab06333c0ff2b8523792e3e42"
TREE = "41dbf1f4abf5f2ca12fbbf9195f0a52f4bb07326"


def check(ok, why):
    if not ok:
        raise SystemExit("FAIL " + why)


def git(*args):
    return subprocess.check_output(["git", *args])


def validator(kind, expected):
    raw = git("show", BASE + ":schemas/runtime_" + kind + "_v1.json")
    check(hashlib.sha256(raw).hexdigest() == expected, kind + " schema drift")
    schema = json.loads(raw)
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema, format_checker=FormatChecker())


def strict(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate")
    return obj


def main():
    for name, pin in [("jsonschema", "4.26.0"), ("rfc3339-validator", "0.1.4"), ("six", "1.17.0")]:
        check(version(name) == pin, "use " + name + "==" + pin)
    check(git("rev-parse", BASE + "^{tree}").decode().strip() == TREE, "tree drift")
    req = validator("request", "8ecac0b3624d208d73fe6298cf98fe30188cbd4e37417bea21d3fb572777a2b0")
    evt = validator("envelope", "72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee")
    submit = dict(type="submit_input", task_id="t", request_id="start-1", input="Read a.rs")
    stop = dict(type="interrupt", task_id="t", request_id="stop-1")
    shared = dict(task_id="t", request_id="a123", capability="write-file")
    yes = dict(shared, type="approve_capability", scope="once")
    no = dict(shared, type="deny_capability")
    start = dict(version=1, task_id="t", pulse=1, seq=1, frame_id="evt:t:1:1",
                 emitted_at="2026-12-26T12:00:00.000Z", source="user_request",
                 signal=dict(type="pulse_start", input=submit["input"]))
    for item in [submit, stop, yes, no]:
        req.validate(item)
    evt.validate(start)
    print("PASS lock, four request shapes and one pulse start")
    negatives = [dict(submit, input=""), dict(stop, task_id=""),
                 dict(shared, type="approve_capability"), dict(no, scope=None),
                 dict(yes, repository_scope="x"), dict(yes, request_id="")]
    for n, obj in enumerate(negatives):
        check(not req.is_valid(obj), "accepted malformed request " + str(n))
    bad_date = dict(start, emitted_at="bad-date")
    check(any(e.validator == "format" and e.json_path == "$.emitted_at"
              for e in evt.iter_errors(bad_date)), "date checker inactive")
    for obj in [dict(start, version=2), dict(start, seq=0)]:
        check(not evt.is_valid(obj), "accepted wrong version or zero sequence")
    print("PASS six malformed requests and three malformed envelopes rejected")
    for raw in [r'{"id":1,"\u0069d":2}', r'{"params":{"scope":"once","scope":"session"}}']:
        try:
            json.loads(raw, object_pairs_hook=strict)
        except ValueError as err:
            check(str(err) == "duplicate", "wrong parse failure")
        else:
            raise SystemExit("FAIL duplicate key")
    print("PASS two duplicate-key controls rejected before schema validation")
    # Context is synthetic. No tool, task owner, live grant or Rust parser runs here.
    # The live table is assumed to contain only (t, a123, write-file, once).
    # The stream is assumed empty and must start at sequence 1.
    probes = [("other task", req, dict(yes, task_id="u")),
              ("event used as grant", req, dict(yes, request_id="evt:t:1:1")),
              ("scope upgrade", req, dict(yes, scope="session")),
              ("first sequence 3", evt, dict(start, seq=3, frame_id="evt:t:1:3"))]
    for label, schema, item in probes:
        schema.validate(item)
        print("SHAPE VALID / OWNER MUST REJECT", label)


if __name__ == "__main__":
    main()
