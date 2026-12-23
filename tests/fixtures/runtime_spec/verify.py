"""Verify the pinned audit or require the proposed integration fixtures."""

import csv
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
BASE = "0b43a89fb604ffddbc7fa9fc10e69b5102245383"
PLAN = ROOT / "TASKS/REF-03-runtime-implementation.md"
UPSTREAM = ROOT / "TASKS/REF-03-upstream.md"


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def cases():
    names = re.findall(r"\*\*Test\*\* `(plan_\d\d_\w+)`", PLAN.read_text())
    numbers = [int(name.split("_")[1]) for name in names]
    require(numbers == list(range(1, 21)), "Expected one named test for every patch")
    return names


def check_audit():
    for line in (HERE / "SHA256SUMS").read_text().splitlines():
        digest, path = line.split("  ")
        require(hashlib.sha256((HERE / path).read_bytes()).hexdigest() == digest, path)
    with ZipFile(HERE / "source-index.zip") as archive:
        require(archive.testzip() is None, "Index integrity failure")
        require(len(archive.read("functions.tsv").splitlines()) == 1825, "Function count")
    with (HERE / "production.tsv").open() as source:
        rows = list(csv.DictReader(source, delimiter="\t", quoting=csv.QUOTE_NONE))
    paths = git("ls-tree", "-r", "--name-only", BASE).decode().splitlines()
    require([r["path"] for r in rows] == [p for p in paths if p.endswith(".rs")], "Rust inventory")
    require(sum(int(r["functions"]) for r in rows if r["functions"] != "-") == 1824, "Definitions")
    texts = PLAN.read_text() + UPSTREAM.read_text()
    links = re.findall(
        r"github.com/aistar-au/vexcoder/blob/([0-9a-f]{40})/([^#)]+)#L(\d+)(?:-L(\d+))?", texts
    )
    require(len(links) >= 180, "Missing source links")
    blobs = {}
    for rev, path, start, end in links:
        obj = f"{rev}:{path}"
        if obj not in blobs:
            blobs[obj] = git("show", obj).splitlines()
        require(0 < int(start) <= int(end or start) <= len(blobs[obj]), obj)
    for doc in [PLAN, UPSTREAM]:
        for link in re.findall(r"\]\(([^)]+)\)", doc.read_text()):
            if not link.startswith(("https://", "#")):
                require((doc.parent / link.split("#")[0]).is_file(), link)
    print(f"{len(rows)} Rust paths, {len(links)} pinned ranges, {len(cases())} proposed fixtures")


def historical():
    branch = git("branch", "--show-current").decode().strip()
    require(branch.startswith("work/vexcoder-"), "Use a sandbox feature checkout")
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="ref03-", dir=target) as temp:
        work = Path(temp) / "source"
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(temp) / "index"))
        subprocess.run(["git", "read-tree", BASE], cwd=ROOT, env=env, check=True)
        subprocess.run(["git", "checkout-index", "--all", f"--prefix={work}/"],
                       cwd=ROOT, env=env, check=True)
        subprocess.run(["git", "apply", f"--directory={work.relative_to(ROOT).as_posix()}",
                        str(HERE / "baseline.patch")], cwd=ROOT, check=True)
        run = subprocess.run(
            ["cargo", "test", "--locked", "--lib", "ref03_", "--", "--nocapture"],
            cwd=work, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            env=dict(os.environ, CARGO_TARGET_DIR=str(target), VEX_MODEL_TOKEN="",
                     VEX_KEYRING_DISABLED="1"),
        )
        print(run.stdout)
        require(run.returncode == 101, "Unexpected historical exit")
        markers = ["second decision also approved", "missing sender approved the request",
                   'left: "first"', 'right: "other"', "accepted a gap:", "0 passed; 4 failed;"]
        for marker in markers:
            require(marker in run.stdout, "Missing historical diagnostic: " + marker)
        print("Four historical failures reproduced. No implementation acceptance inferred.")


def formats():
    import runpy
    from importlib.metadata import version
    from jsonschema import Draft202012Validator, FormatChecker

    for name, expected in (("jsonschema", "4.25.1"), ("rfc3339-validator", "0.1.4"),
                           ("six", "1.17.0")):
        require(version(name) == expected, name + " version mismatch")
    os.chdir(ROOT)
    sample = runpy.run_path(str(HERE.parent / "runtime_audit" / "compare_schemas.py"))
    frame = sample["frame"]
    scoped = dict(frame, signal=dict(sample["signal"], repository_scope=sample["scope"]))
    for rev, compatible in ((BASE, False), (sample["admission"], True)):
        schema = json.loads(git("show", rev + ":schemas/runtime_envelope_v1.json"))
        strict = Draft202012Validator(schema, format_checker=FormatChecker())
        require(strict.is_valid(frame), rev + " rejected ordinary frame")
        require(strict.is_valid(scoped) == compatible, rev + " approval scope mismatch")
        require(Draft202012Validator(schema).is_valid(sample["bad_date"]), "Default changed")
        errors = list(strict.iter_errors(sample["bad_date"]))
        require(any(e.json_path == "$.emitted_at" and e.validator == "format" for e in errors),
                rev + " missing format error")
        print(rev, "strict check rejected bad date, accepts scope extension:", compatible)


def accept(limit):
    require(1 <= limit <= 20, "Patch number must be 1 through 20")
    expected = cases()[:limit]
    args = ["cargo", "nextest"]
    flags = ["--locked", "--workspace"]
    listing = subprocess.check_output(args + ["list", *flags, "--message-format", "json"], cwd=ROOT)
    found = {name: [] for name in expected}
    for suite in json.loads(listing)["rust-suites"].values():
        for path, info in suite["testcases"].items():
            leaf = path.split("::")[-1]
            if leaf in found:
                found[leaf].append(info)
    for name, entries in found.items():
        require(len(entries) == 1 and entries[0]["kind"] == "test"
                and not entries[0]["ignored"]
                and entries[0]["filter-match"]["status"] == "matches",
                "Missing, duplicate, filtered or ignored test: " + name)
    expr = "test(/(^|::)(" + "|".join(expected) + ")$/)"
    subprocess.run(args + ["run", *flags, "--no-tests", "fail", "--no-fail-fast", "-E", expr],
                   cwd=ROOT, check=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["audit"]:
        check_audit()
    elif sys.argv[1:] == ["baseline"]:
        historical()
    elif sys.argv[1:] == ["formats"]:
        formats()
    elif len(sys.argv) == 3 and sys.argv[1] == "accept" and sys.argv[2].isdigit():
        accept(int(sys.argv[2]))
    else:
        raise SystemExit("Usage: verify.py audit | baseline | formats | accept 1..20")
