"""Read-only Git-lane checks derived from ADR-028/034 and contract #464.

This gate checks structural drift. Real Git regression tests remain responsible
for lifecycle behavior; a passing source scan does not complete an issue.
"""
from pathlib import Path
import re
import subprocess
import sys

GIT_LANE = (
    "src/runtime/worktree_lease", "src/app/subtask_orchestrator/",
    "src/app/task_facade/agents.rs", "src/app/task_facade/query.rs",
    "src/app/task_facade/schedule.rs", "src/tools/operator/git_ops.rs",
    "src/runtime/git_rollup.rs", "src/workspace.rs", "src/pr_summary.rs",
    "src/git.rs", "src/git/", "src/git_hooks.rs", "src/runtime/edit_loop.rs",
    "src/app/util.rs", "src/skills.rs",
)
LEASE_ROOT = "src/runtime/worktree_lease"


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args])


def check(root, base):
    git(root, "rev-parse", "--verify", f"{base}^{{commit}}")
    changes = git(root, "diff", "--name-only", "--no-renames", "-z", base, "--")
    changes += git(root, "ls-files", "--others", "--exclude-standard", "-z")
    paths = {p.decode("utf-8", errors="strict") for p in changes.split(b"\0") if p}
    if not any(p.startswith(GIT_LANE) for p in paths):
        return []
    errors = []
    for path in sorted(paths):
        if path.startswith("adr/"):
            errors.append(f"{path}: Git implementation must enforce accepted ADRs; submit ADR changes separately")
    for name in ("src/tools/operator/git_ops.rs", "src/runtime/git_rollup.rs",
                 "src/pr_summary.rs", "src/git_hooks.rs", "src/runtime/edit_loop.rs",
                 "src/app/util.rs", "src/skills.rs"):
        path = root / name
        if not path.is_file():
            continue
        source = path.read_text(encoding="utf-8").split("#[cfg(test)]\nmod tests", 1)[0]
        for pattern, reason in (
            (r'\bCommand::new\s*\(\s*"git"', "route through src/git.rs"),
            (r"\b(?:git2|gix(?:_\w+)?)::", "use native Git discovery"),
            (r'"--no-gpg-sign"', "preserve configured signing"),
        ):
            if re.search(pattern, source):
                errors.append(f"{name}: {reason}")
    production = [root / f"{LEASE_ROOT}.rs"]
    production += sorted((root / LEASE_ROOT).rglob("*.rs"))
    for path in production:
        if not path.is_file() or path.name == "tests.rs" or "tests" in path.relative_to(root).parts:
            continue
        rel = path.relative_to(root).as_posix()
        text = path.read_text(encoding="utf-8", errors="strict")
        rules = (
            (r"\bremove_dir_all\s*\(", "recursive worktree deletion violates ADR-034"),
            (r"[\"']--force[\"']", "forced lease cleanup requires a separate explicitly admitted action"),
            (r"[\"']--detach[\"']", "mutable task leases require task branches"),
            (r"\b(?:from_utf8_lossy|to_string_lossy)\s*\(", "lossy lease identity conversion is prohibited"),
            (r"\b(?:git2|gix)::", "native Git owns worktree lifecycle"),
        )
        for pattern, reason in rules:
            for match in re.finditer(pattern, text):
                line = text.count("\n", 0, match.start()) + 1
                errors.append(f"{rel}:{line}: {reason}")
        if re.search(r"\bCommand::new\s*\(", text):
            errors.append(f"{rel}: use the admitted Git execution seam, not a second subprocess path")
    return errors


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: check_git_contract_drift.py BASE_COMMIT")
    root = Path(git(Path.cwd(), "rev-parse", "--show-toplevel").decode().removesuffix("\n"))
    try:
        errors = check(root, sys.argv[1])
    except (OSError, UnicodeError, subprocess.CalledProcessError) as error:
        print(f"Git contract drift gate could not verify its inputs: {error}", file=sys.stderr)
        return 1
    for error in errors:
        print(error, file=sys.stderr)
    if not errors:
        print("Git contract drift: ADR separation, native lifecycle and lossless identity checks passed.")
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())
