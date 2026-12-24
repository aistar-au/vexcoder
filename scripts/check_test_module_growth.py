"""Enforce the ADR-044 size target without growing inherited oversized tests."""
from pathlib import Path
import subprocess
import sys

TEST_LINE_LIMIT = 300


def git(*args):
    return subprocess.check_output(["git", *args])


def is_test_module(path):
    parts = Path(path).parts
    return path.endswith(".rs") and (
        "tests" in parts[:-1]
        or parts[-1] in ("tests.rs", "test_support.rs")
        or parts[-1].endswith("_tests.rs")
    )


def main(base):
    commit = git("rev-parse", "--verify", f"{base}^{{commit}}").decode().strip()
    print(f"ADR-044: compared with {base}, commit {commit}.")
    old_paths = set(git("ls-tree", "-r", "--name-only", "-z", base).split(b"\0"))
    changed = git("diff", "--name-only", "--diff-filter=ACM", "--no-renames", "-z", base, "--")
    untracked = git("ls-files", "--others", "--exclude-standard", "-z")
    violations = []
    for raw_path in sorted(set((changed + untracked).split(b"\0")) - {b""}):
        path = raw_path.decode()
        if not is_test_module(path):
            continue
        lines = len(Path(path).read_bytes().splitlines())
        previous = len(git("show", f"{base}:{path}").splitlines()) if raw_path in old_paths else 0
        ceiling = max(TEST_LINE_LIMIT, previous)
        if lines > ceiling:
            violations.append(f"{path}: {lines} lines, limit {ceiling}. Split by fixture or behavior.")
    for violation in violations:
        print(violation, file=sys.stderr)
    if not violations:
        print("ADR-044: changed test modules meet the growth limit.")
    return int(bool(violations))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check_test_module_growth.py BASE_COMMIT")
    sys.exit(main(sys.argv[1]))
