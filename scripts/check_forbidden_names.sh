#!/usr/bin/env bash
set -euo pipefail

PYTHON_BIN=()
if command -v py >/dev/null 2>&1; then
  PYTHON_BIN=(py -3)
elif command -v python3 >/dev/null 2>&1; then
  PYTHON_BIN=(python3)
elif command -v python >/dev/null 2>&1; then
  PYTHON_BIN=(python)
fi

RG_BIN="${VEX_RG_BIN:-rg}"
SCAN_BACKEND="rg"
if [[ "$RG_BIN" == *"/"* || "$RG_BIN" == *"\\"* ]]; then
  if [[ ! -x "$RG_BIN" ]]; then
    echo "FAIL: ripgrep executable not found at $RG_BIN" >&2
    exit 1
  fi
elif ! command -v "$RG_BIN" >/dev/null 2>&1; then
  # A named ripgrep that is missing goes to the fallback and not to another ripgrep.
  if [[ -z "${VEX_RG_BIN:-}" ]] && command -v rg.exe >/dev/null 2>&1; then
    RG_BIN="rg.exe"
  elif [[ ${#PYTHON_BIN[@]} -gt 0 ]]; then
    SCAN_BACKEND="python"
  else
    echo "FAIL: ripgrep executable not found (expected rg, rg.exe, or VEX_RG_BIN), and no python fallback is available" >&2
    exit 1
  fi
fi

# The fallback exits successfully only for a completed scan with no matches.
# Map its match code to the search command convention. Exceptions fail the check.
scan_python() {
  local codes
  {
    cat <<'PY' || exit 2
from pathlib import Path
import re
import stat
import sys

sys.stdout.reconfigure(encoding="utf-8")

def files(root):
    # Let traversal errors reach the caller. A recursive glob can suppress them.
    if stat.S_ISREG(root.stat().st_mode):
        yield root
        return
    for path in root.iterdir():
        mode = path.stat().st_mode
        if stat.S_ISREG(mode):
            yield path
        elif stat.S_ISDIR(mode) and not path.is_symlink():
            yield from files(path)

PY
    cat
  } | "${PYTHON_BIN[@]}" - "$@"
  codes=("${PIPESTATUS[@]}")
  if [[ ${codes[0]} -ne 0 ]]; then return 2; fi
  case "${codes[1]}" in
    0) return 1 ;;
    10) return 0 ;;
    *) return 2 ;;
  esac
}

run_scan() {
  local status
  if "$@"; then
    failed=1
  else
    status=$?
    if [[ $status -ne 1 ]]; then
      echo "FAIL: $1 could not complete" >&2
      exit 2
    fi
  fi
}

scan_targets() {
  local pattern="$1"
  shift
  if [[ "$SCAN_BACKEND" == "rg" ]]; then
    "$RG_BIN" -n --hidden -i \
      --glob '!.git' \
      --glob '!.github/agents/vexcoder-ui-parity-orchestrator.agent.md' \
      --glob '!.github/agents/vexcoder-ui-paragraph-renderer.agent.md' \
      --glob '!.github/agents/vexcoder-transcript-renderer-overhaul.agent.md' \
      --glob '!.github/agents/vexcoder-hybrid-retrieval.agent.md' \
      --glob '!.github/workflows/**' \
      --glob '!scripts/check_forbidden_names.sh' \
      --glob '!TASKS/completed/REPO-RAW-URL-MAP.md' \
      "$pattern" "$@" | sed 's#\\#/#g'
    local codes=("${PIPESTATUS[@]}")
    if [[ ${codes[1]} -ne 0 ]]; then return 2; fi
    return "${codes[0]}"
  fi

  scan_python "$pattern" "$@" <<'PY'
pattern = re.compile(sys.argv[1], re.IGNORECASE)
roots = [Path(arg) for arg in sys.argv[2:]]
matched = False

for root in roots:
    for path in files(root):
        rel = path.as_posix()
        if rel == "scripts/check_forbidden_names.sh":
            continue
        if rel == "TASKS/completed/REPO-RAW-URL-MAP.md":
            continue
        if rel == ".github/agents/vexcoder-ui-parity-orchestrator.agent.md":
            continue
        if rel == ".github/agents/vexcoder-ui-paragraph-renderer.agent.md":
            continue
        if rel == ".github/agents/vexcoder-transcript-renderer-overhaul.agent.md":
            continue
        if rel == ".github/agents/vexcoder-hybrid-retrieval.agent.md":
            continue
        if rel.startswith(".git/") or rel.startswith(".github/workflows/"):
            continue
        try:
            # As ripgrep: a file found in a folder that holds a NUL is binary and is skipped.
            data = path.read_bytes()
            if path != root and b"\0" in data:
                continue
            lines = data.decode("utf-8", errors="replace").splitlines()
        except OSError as exc:
            print(f"FAIL: unable to read {rel}: {exc}", file=sys.stderr)
            sys.exit(2)
        for line_number, line in enumerate(lines, start=1):
            if pattern.search(line):
                print(f"{rel}:{line_number}:{line}")
                matched = True

sys.exit(10 if matched else 0)
PY
}

scan_workflows() {
  if [[ "$SCAN_BACKEND" == "rg" ]]; then
    "$RG_BIN" -n --hidden -i --glob '!.git' "$BRAND_PATTERN" .github/workflows/ | sed 's#\\#/#g'
    local codes=("${PIPESTATUS[@]}")
    if [[ ${codes[1]} -ne 0 ]]; then return 2; fi
    return "${codes[0]}"
  fi

  scan_python "$BRAND_PATTERN" <<'PY'
pattern = re.compile(sys.argv[1], re.IGNORECASE)
root = Path(".github/workflows")
matched = False

for path in files(root):
    rel = path.as_posix()
    try:
        # As ripgrep: a file found in a folder that holds a NUL is binary and is skipped.
        data = path.read_bytes()
        if b"\0" in data:
            continue
        lines = data.decode("utf-8", errors="replace").splitlines()
    except OSError as exc:
        print(f"FAIL: unable to read {rel}: {exc}", file=sys.stderr)
        sys.exit(2)
    for line_number, line in enumerate(lines, start=1):
        if pattern.search(line):
            print(f"{rel}:{line_number}:{line}")
            matched = True

sys.exit(10 if matched else 0)
PY
}

scan_path_names() {
  local pattern="$1"
  shift
  if [[ ${#PYTHON_BIN[@]} -gt 0 ]]; then
    scan_python "$pattern" "$@" <<'PY'
pattern = re.compile(sys.argv[1], re.IGNORECASE)
roots = [Path(arg) for arg in sys.argv[2:]]
matched = False

for root in roots:
    for path in files(root):
        rel = path.as_posix()
        if pattern.search(rel):
            print(rel)
            matched = True

sys.exit(10 if matched else 0)
PY
    return
  fi

  local path_root
  local matched=1
  for path_root in "$@"; do
    if [[ ! -d "$path_root" ]]; then
      continue
    fi
    if find "$path_root" -type f -print | "$RG_BIN" -n -i "$pattern" | sed 's#\\#/#g'; then
      matched=0
    else
      local codes=("${PIPESTATUS[@]}")
      if [[ ${codes[0]} -ne 0 || ${codes[1]} -ne 1 || ${codes[2]} -ne 0 ]]; then return 2; fi
    fi
  done
  return "$matched"
}

# Keep this check scoped to proprietary/vendor-branded terms and
# external repository-backed identifiers that are disallowed in
# agent/workflow surfaces.
# The caret/editor collision term is intentionally not matched as a
# standalone token because it collides with legitimate variable names
# across the codebase.
#
# Two-pass design:
#   Pass 1 (PATTERN): full pattern across all targets, *excluding* .github/workflows/**
#           Workflow files legitimately reference pinned third-party actions
#           (actions/checkout, dtolnay/rust-toolchain, etc.) via `uses:` directives.
#           Those are not disallowed in CI; they are disallowed in agent/skill surfaces.
#           The generated raw URL map is also excluded because it must mechanically
#           mirror tracked repository paths, including platform-mandated filenames.
#   Pass 2 (BRAND_PATTERN): brand-name-only subset, *including* .github/workflows/**
#           Ensures no proprietary assistant-brand names appear in workflow YAML even
#           though action-reference patterns are excluded there.
#           Exact-path allowlists cover the repository's required coding-agent
#           setup workflow and its paired repository-level agent profiles
#           because those files must use platform-mandated integration
#           identifiers.
#   Pass 3 (PATH_PATTERN): brand-name subset over prompt/model file paths so
#           branded fixture/template filenames are rejected even when file
#           contents are generic.
brand_words=(
  $'\x63\x6c\x61\x75\x64\x65'
  $'\x61\x6e\x74\x68\x72\x6f\x70\x69\x63'
  $'\x67\x6f\x6f\x67\x6c\x65'
  $'\x63\x6f\x64\x65\x78'
  $'\x6f\x70\x65\x6e\x61\x69'
  $'\x67\x70\x74'
  $'\x63\x6f\x70\x69\x6c\x6f\x74'
  $'\x67\x65\x6d\x69\x6e\x69'
  $'\x71\x77\x65\x6e'
  $'\x64\x65\x65\x70\x73\x65\x65\x6b'
  $'\x63\x6f\x64\x65\x6c\x6c\x61\x6d\x61'
  $'\x73\x74\x61\x72\x63\x6f\x64\x65\x72'
  $'\x63\x6f\x64\x65\x77\x68\x69\x73\x70\x65\x72\x65\x72'
  $'\x6f\x6c\x6c\x61\x6d\x61'
  $'\x6c\x6c\x61\x6d\x61'
  $'\x76\x6c\x6c\x6d'
  $'\x6d\x65\x74\x61'
  $'\x6e\x69\x78'
)
brand_regex="$(printf '%s|' "${brand_words[@]}")"
brand_regex="${brand_regex%|}"
policy_words=(
  $'\x77\x69\x74\x68\x68\x65\x6c\x64'
  $'\x77\x68\x69\x74\x68\x65\x6c\x64'
  $'\x72\x65\x64\x61\x63\x74\x65\x64'
)
policy_regex="$(printf '%s|' "${policy_words[@]}")"
policy_regex="${policy_regex%|}"
caret_host=$'\x63\x75\x72\x73\x6f\x72\\.com'
caret_phrase=$'\\b\x63\x75\x72\x73\x6f\x72 ai\\b'
claude_code_phrase=$'\\b\x63\x6c\x61\x75\x64\x65 \x63\x6f\x64\x65\\b'
editor_brand=$'\\bVS Code\\b'

PATTERN="\\b(${brand_regex})\\b|\\b(${policy_regex})\\b|${caret_host}|${caret_phrase}|${claude_code_phrase}|peter-evans/create-pull-request|leonardomso/rust-skills|actions/checkout|actions/cache|actions/upload-pages-artifact|actions/deploy-pages|dtolnay/rust-toolchain|uncenter/setup-taplo|\\bvexcoder/vexcoder\\b|${editor_brand}|\\bdead\\b"

BRAND_PATTERN="\\b(${brand_regex})\\b|${caret_host}|${caret_phrase}|${claude_code_phrase}|${editor_brand}"

TARGETS=(
  .gitignore
  AGENTS.md
  CONTRIBUTING.md
  TASKS
  adr
  docs/src
  src
  tests
  scripts
  .github
  Makefile
)
if [[ -d models ]]; then
  TARGETS+=(models)
fi

failed=0

# Pass 1: full pattern — .github/workflows/** excluded (.github non-workflow files still scanned)
run_scan scan_targets "$PATTERN" "${TARGETS[@]}"

# Pass 1b: catch the banned Rust suppression attribute explicitly so
# test-only helpers stay on cfg gates rather than allow-attribute escapes.
RUST_SUPPRESSION_PATTERN="\\b[d]ead_code\\b"
RUST_SUPPRESSION_TARGETS=(
  AGENTS.md
  CONTRIBUTING.md
  TASKS
  adr
  docs/src
  src
  tests
  scripts
  .github
  Makefile
)

run_scan scan_targets "$RUST_SUPPRESSION_PATTERN" "${RUST_SUPPRESSION_TARGETS[@]}"

# Pass 2: brand names only — also covers .github/workflows/ (no AI brand names in CI YAML)
if [[ -d .github/workflows ]]; then
  run_scan scan_workflows
fi

# Pass 3: filenames in src/prompts/ and models/ must also stay generic.
path_targets=(src/prompts)
if [[ -d models ]]; then path_targets+=(models); fi
run_scan scan_path_names "$BRAND_PATTERN" "${path_targets[@]}"

# ── Pass 4: non-neutral tone words ──────────────────────────────────
# These words are not brand names but carry non-neutral connotations that
# do not belong in user-facing documentation, ADRs, or task descriptions.
# Scoped to documentation targets only so legitimate Rust API names
# (e.g. child.kill(), kill_on_drop) in src/ and tests/ are not flagged.
tone_words=(
  $'\x64\x65\x61\x64'
  $'\x6b\x69\x6c\x6c'
  $'\x73\x69\x62\x6c\x69\x6e\x67'
  $'\x6f\x72\x70\x68\x61\x6e'
  $'\x72\x65\x63\x6f\x6e\x63\x69\x6c\x65'
  $'\x64\x65\x6c\x69\x76\x65\x72\x73'
  $'\x61\x74\x6f\x6d\x69\x63'
  $'\x6e\x75\x63\x6c\x65\x61\x72'
  $'\x64\x65\x63\x6f\x6d\x70\x6f\x73\x65'
  $'\x64\x65\x63\x6f\x6d\x70\x6f\x73\x65\x73'
  $'\x64\x65\x63\x6f\x6d\x70\x6f\x73\x65\x64'
  $'\x64\x65\x63\x6f\x6d\x70\x6f\x73\x69\x6e\x67'
  $'\x64\x65\x63\x6f\x6d\x70\x6f\x73\x69\x74\x69\x6f\x6e'
  $'\x74\x65\x72\x6d\x69\x6e\x61\x6c'
)
tone_regex="$(printf '%s|' "${tone_words[@]}")"
tone_regex="${tone_regex%|}"
TONE_PATTERN="\\b(${tone_regex})\\b"

DOC_TARGETS=(
  AGENTS.md
  CONTRIBUTING.md
  TASKS
  adr
  docs/src
)

# Tone-word scan needs extra exclusions for ADRs that quote Rust/Unix
# process-management APIs (child.kill(), kill_on_drop, kill -9).
scan_tone_targets() {
  local pattern="$1"
  shift
  if [[ "$SCAN_BACKEND" == "rg" ]]; then
    "$RG_BIN" -n --hidden -i \
      --glob '!.git' \
      --glob '!scripts/check_forbidden_names.sh' \
      --glob '!TASKS/completed/REPO-RAW-URL-MAP.md' \
      --glob '!adr/ADR-022-amendment-2026-03-13.md' \
      --glob '!adr/ADR-023-deterministic-edit-loop.md' \
      --glob '!adr/ADR-024-zero-licensing-cost-agent-parity-gaps.md' \
      --glob '!adr/completed/ADR-004-runtime-seam-headless-first.md' \
      --glob '!adr/completed/ADR-006-runtime-mode-contracts.md' \
      --glob '!adr/completed/ADR-017-append-single-session-runtime.md' \
      --glob '!adr/completed/ADR-019-adr-018-follow-up-correctness-cutover-cleanup.md' \
      --glob '!adr/completed/ADR-020-looping-architecture-enriched-response-correctness.md' \
      "$pattern" "$@" | sed 's#\\#/#g'
    local codes=("${PIPESTATUS[@]}")
    if [[ ${codes[1]} -ne 0 ]]; then return 2; fi
    return "${codes[0]}"
  fi

  scan_python "$pattern" "$@" <<'PY'
_TONE_EXCLUDES = {
    "scripts/check_forbidden_names.sh",
    "TASKS/completed/REPO-RAW-URL-MAP.md",
    "adr/ADR-022-amendment-2026-03-13.md",
    "adr/ADR-023-deterministic-edit-loop.md",
    "adr/ADR-024-zero-licensing-cost-agent-parity-gaps.md",
    "adr/completed/ADR-004-runtime-seam-headless-first.md",
    "adr/completed/ADR-006-runtime-mode-contracts.md",
    "adr/completed/ADR-017-append-single-session-runtime.md",
    "adr/completed/ADR-019-adr-018-follow-up-correctness-cutover-cleanup.md",
    "adr/completed/ADR-020-looping-architecture-enriched-response-correctness.md",
}
pattern = re.compile(sys.argv[1], re.IGNORECASE)
roots = [Path(arg) for arg in sys.argv[2:]]
matched = False

for root in roots:
    for path in files(root):
        rel = path.as_posix()
        if rel in _TONE_EXCLUDES or rel.startswith(".git/") or rel.startswith(".github/workflows/"):
            continue
        try:
            # As ripgrep: a file found in a folder that holds a NUL is binary and is skipped.
            data = path.read_bytes()
            if path != root and b"\0" in data:
                continue
            lines = data.decode("utf-8", errors="replace").splitlines()
        except OSError as exc:
            print(f"FAIL: unable to read {rel}: {exc}", file=sys.stderr)
            sys.exit(2)
        for line_number, line in enumerate(lines, start=1):
            if pattern.search(line):
                print(f"{rel}:{line_number}:{line}")
                matched = True

sys.exit(10 if matched else 0)
PY
}

run_scan scan_tone_targets "$TONE_PATTERN" "${DOC_TARGETS[@]}"

# ── Pass 5: banned attribute identifiers in Rust source ─────────────────────
# unused-code suppression: the lint-allow attribute for never-called code is
# disallowed in src/ and tests/. Seam functions must have test coverage;
# unreferenced code must be removed.
UNUSED_CODE_LINT_NAME="de"'ad_code'
RUST_ATTR_PATTERN="#\[\s*allow\s*\(\s*${UNUSED_CODE_LINT_NAME}\s*\)\s*\]"
RUST_TARGETS=(src tests)
run_scan scan_targets "$RUST_ATTR_PATTERN" "${RUST_TARGETS[@]}"

if [[ $failed -ne 0 ]]; then
  echo "FAIL: forbidden names found in scanned targets"
  exit 1
fi

echo "clean"
