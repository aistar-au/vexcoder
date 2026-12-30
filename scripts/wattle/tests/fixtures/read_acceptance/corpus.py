"""Independent before and expected bytes. Only read immutable local Git objects."""
from functools import lru_cache
from hashlib import sha256
import os
import gzip
import json
from pathlib import Path
import re
import subprocess

SOURCE = "c7041a7b3fbf13b4b43589b52ca6fcbb88046717"
DRIVER = "98ab55600eaa021c882a62708b9a4264e28dabab"
PORT = "72d14017f24ad017678f7adc50ec9a72eca05685"
PROJECT = "598c993d7ee284a7f7657373e6cd47e6f923f2ff"
SEND = "src/state/conversation/send_message.rs"
PAGES = "src/state/conversation/tests/read_pages.rs"
FULL = {"locate", "hint", "patch", "guided", "supplied"}
PATHS = dict(scan="src/tools/scan.rs", pages="src/tools/pages.rs", patch="src/tools/operator/patch.rs")
RULES = (
    ("scan", "open", "unfinished", (300, 304, 307)),
    ("pages", "ends", "line_ends", (279, 280)),
    ("patch", "had_end", "ended", (39, 48)),
    ("scan", "before", "seen_before", (283, 287)),
    ("pages", "last", "final_line", (304, 308)),
    ("scan", "half", "around", (244, 245, 248)),
)
FAULTS = {
    "carriage": ("scan", b'    if ends && bytes[first..end].ends_with(b"\\r") {\n        end -= 1;\n    }\n', b""),
    "boundary": ("pages", b"            if !part.is_char_boundary(skipped) {\n                return false;\n            }\n", b""),
    "range": ("pages", b"first.saturating_add(most.max(1) - 1)", b"first.saturating_add(most.max(1))"),
    "last_line": ("pages", b"first + ends - usize::from(text.ends_with('\\n'))", b"first + ends"),
}


def require(ok, why):
    if not ok:
        raise ValueError(why)


def digest(data):
    return sha256(data).hexdigest()


@lru_cache(None)
def blob(revision, path):
    # Older Git versions also honour the empty transport allowlist.
    env = dict(os.environ, GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="")
    return subprocess.check_output(["git", "show", revision + ":" + path],
                                   cwd=Path(__file__).resolve().parent, env=env)


def once(text, old, new):
    require(text.count(old) == 1, "source changed")
    return text.replace(old, new)


@lru_cache(None)
def read_case(kind):
    """Match the fifteen tasks from real_edits.py. Never import the driver."""
    if kind in {"locate", "hint", "patch", "guided", "control"}:
        src = blob(SOURCE, SEND)
        new = once(src, b"let history_content = truncate_for_history(clarification,",
                   b"let clipped = truncate_for_history(clarification,")
        new = once(new, b"content: history_content,\n            is_error: true,",
                   b"content: clipped,\n            is_error: true,")
        return SEND, src, new
    if kind == "supplied":
        diff = blob(DRIVER, "tests/fixtures/runtime_contract/inference/issue500/supplied.patch")
        src = blob(SOURCE, PAGES)
        return PAGES, src, src + b"".join(line[1:] for line in diff.splitlines(True)[3:] if line.startswith(b"+"))
    if kind in ("rust", "hunks"):
        lines = ["//! Limits of the scheduler.", "", "pub struct Limit {", "    pub value: usize,", "}", ""]
        for n in range(1, 48):
            lines.extend([f"/// Stage {n}.", f"pub fn limit_{n}() -> Limit {{", "    Limit {",
                          f"        value: {7*n},", "    }", "}"])
        src = new = ("\n".join(lines) + "\n").encode()
        for a, b in ([(217, 500)] if kind == "rust" else [(21, 22), (168, 169), (322, 323)]):
            new = once(new, f"value: {a},".encode(), f"value: {b},".encode())
        return "limits.rs", src, new
    if kind == "repeated":
        src = "".join(f"[{k}]\nhost = {k}.local\nretries = 3\ntimeout = 20\n\n"
                      for k in ("alpha", "beta", "gamma")).encode()
        return "hosts.toml", src, once(src, b"beta.local\nretries = 3", b"beta.local\nretries = 5")
    if kind in ("tabs", "cancel"):
        src = b"all: build\n\nbuild:\n\tcc -O1 main.c -o app\n\ttouch build.stamp\n\nclean:\n\trm -f app\n"
        return "Makefile", src, src if kind == "cancel" else once(src, b"-O1", b"-O2")
    if kind == "crlf":
        src = b"[server]\r\nport = 8080\r\nname = alpha\r\n\r\n[client]\r\nretries = 4\r\n"
        return "server.ini", src, once(src, b"8080", b"9090")
    if kind == "no_final_newline":
        return "level.txt", b"name = alpha\nlevel = 3", b"name = alpha\nlevel = 4"
    if kind == "middle":
        words = "the review of the regional offices was complete and ready for all teams and sites".split()
        text = " ".join(words[(n*7+n//9) % len(words)] for n in range(4600))
        src = (text[:10000] + " reference code KX-4711-Q " + text[10000:19974]).encode()
        return "notes.txt", src, src
    require(kind == "compare", "unknown fixture")
    return "old.json", records(1), records(1)


def records(first):
    return ("[\n" + ",\n".join(json.dumps(dict(id=i, name=f"item {i}",
            count=i*3+int(first == 11 and i <= 30))) for i in range(first, first+500)) + "\n]\n").encode()


@lru_cache(None)
def archive():
    raw = blob(PORT, "tests/fixtures/runtime_contract/ingress/repairs.json.gz")
    require(digest(raw) == "a1ad3a261a392007891150ea85b98d21de12558e80fefaa40104c0e0ae18847f",
            "repair archive digest")
    return json.loads(gzip.decompress(raw))


def substitute(source, rule):
    _, old, new, positions = rule
    lines = source.splitlines(keepends=True)
    for line in positions:
        lines[line-1], hits = re.subn(rb"\b"+old.encode()+rb"\b", new.encode(), lines[line-1])
        require(hits == 1, "rename coordinate")
    return b"".join(lines)


def workload(case, project=PROJECT):
    raw = archive()
    before = {path: raw[name+"_source"].encode() for name, path in PATHS.items()}
    for path, data in before.items():
        require(blob(project, path) == data, "fixture source drift")
    expected = before.copy()
    if case == "long":
        for rule in RULES:
            path = PATHS[rule[0]]
            expected[path] = substitute(expected[path], rule)
    else:
        name, old, new = FAULTS[case]
        path = PATHS[name]
        before[path] = once(before[path], old, new)
    return raw[case]["task"], before, expected
