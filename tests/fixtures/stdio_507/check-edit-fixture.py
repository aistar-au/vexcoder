#!/usr/bin/env python3
"""Offline byte oracle for one historical fixture. No execution of recorded calls."""
from hashlib import sha256
import subprocess
import gzip
import json
import re

PORT = "72d14017f24ad017678f7adc50ec9a72eca05685"
PATH = "tests/fixtures/runtime_contract/ingress/"
RULES = [
    ("scan", "open", "unfinished", (300, 304, 307)),
    ("pages", "ends", "line_ends", (279, 280)),
    ("patch", "had_end", "ended", (39, 48)),
    ("scan", "before", "seen_before", (283, 287)),
    ("pages", "last", "final_line", (304, 308)),
    ("scan", "half", "around", (244, 245, 248)),
]


def check(ok, why):
    if not ok:
        raise SystemExit("FAIL " + why)


def fixture(name, expected):
    buf = subprocess.check_output(["git", "show", PORT + ":" + PATH + name])
    check(sha256(buf).hexdigest() == expected, "fixture digest " + name)
    return json.loads(gzip.decompress(buf))


def main():
    data = fixture("repairs.json.gz", "a1ad3a261a392007891150ea85b98d21de12558e80fefaa40104c0e0ae18847f")
    other = fixture("long-901.json.gz", "0e22681b783f111fdba40b92ae06e20c589c1e0db512d779cf7fcdca5694cbf0")
    check(len(other) == len(data["long"]["responses"]) == 22, "historical response count")
    names = ("scan", "pages", "patch")
    before = {n: data[n + "_source"].encode("utf-8") for n in names}
    after = {n: value.encode("utf-8") for n, value in zip(names, data["long_after"], strict=True)}
    expected = before.copy()
    for n, old, new, positions in RULES:
        check(f"`{old}` to `{new}`" in data["long"]["task"], "task text")
        lines = expected[n].splitlines(keepends=True)
        for pos in positions:
            lines[pos - 1], hits = re.subn(rb"\b" + old.encode() + rb"\b", new.encode(), lines[pos - 1])
            check(hits == 1, "source anchor")
        expected[n] = b"".join(lines)
    # Independently identify the failed edit as one inserted line and no replacements.
    observed = before["patch"].splitlines(keepends=True)
    extra = observed[38].replace(b"had_end", b"ended")
    observed.insert(39, extra)
    check(b"".join(observed) == after["patch"], "unexpected archived patch delta")
    check(b"!had_end" in after["patch"], "missing stale use")
    check(after["scan"] == expected["scan"] and after["pages"] == expected["pages"], "other file drift")
    check(after["patch"] != expected["patch"], "expected failing control")
    print("PASS two archive digests, both response arrays have 22 entries")
    print("HISTORICAL FIXTURE 5/6 exact. Step 3 inserted a declaration and kept the old use.")
    print("The archive records a failed edit. No runtime, model or compiler was invoked.")
    for n in names:
        print(n, "expected", sha256(expected[n]).hexdigest(), "archived", sha256(after[n]).hexdigest())


if __name__ == "__main__":
    main()
