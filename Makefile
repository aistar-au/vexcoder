# ==============================================================================
# vexcoder — Makefile v0
#
# Wraps the exact gates that run across ci.yml and arch-contracts.yml,
# plus the release packaging entrypoint used by release.yml.
#
# Usage:
#   make gate          full gate (matches ci.yml + arch-contracts.yml combined)
#   make gate-fast     full gate (identical to gate)
#   make deps-deny     security advisory + license + graph check via cargo-deny
#   make deps-audit    detect unused deps (cargo-machete) + stale versions (cargo-outdated)
#   make deps-plan     dry-run a manifest upgrade via cargo upgrade
#   make deps-upgrade  apply a manifest upgrade + semver-check library APIs
#   make release       package one target to dist/ for local smoke testing
#   make fix           apply fmt + taplo + line-ending renorm
#   make help          list all targets
#
# Tool prerequisites:
#   cargo-deny          cargo install cargo-deny --locked --version 0.22.3 --force
#   cargo-upgrade       cargo install cargo-edit --locked --no-default-features --features upgrade
#   cargo-outdated      cargo install cargo-outdated --locked
#   cargo-machete       cargo install cargo-machete --locked
#   cargo-semver-checks cargo install cargo-semver-checks --locked
#   taplo   cargo install taplo-cli --version 0.8.1  (CI pins this version in workflow)
#   rg      cargo install ripgrep  OR  apt install ripgrep  (check_forbidden_names.sh only)
#   rust    rustup (stable toolchain)
# ==============================================================================

ifeq ($(OS),Windows_NT)
SHELL := C:/Program Files/Git/bin/bash.exe
else
SHELL := bash
endif
.SHELLFLAGS := -euo pipefail -c

.PHONY: help \
	_require-taplo _require-rg _require-nextest _require-cargo-upgrade _require-cargo-outdated _require-cargo-deny _require-cargo-machete _require-cargo-semver-checks \
	build check deps-deny deps-audit deps-plan deps-upgrade \
  fmt fmt-check \
  lint \
  commit-debug-gate \
	check-boundary check-routing check-imports check-names check-module-names check-arch check-git-drift check-test-growth check-disk-policy \
  test test-nextest test-targets test-single \
  bump \
  release \
  gate gate-fast \
  fix \
  clean


# ------------------------------------------------------------------------------
# Help — explicit list, no regex
# ------------------------------------------------------------------------------
help:
	@printf '%s\n' \
	  "Targets:" \
	  "  help               show this help" \
	  "  build              cargo build --all-targets" \
	  "  check              cargo check --all-targets" \
	  "  deps-deny          security advisory + license + graph check (cargo-deny)" \
          "  deps-audit         detect unused deps (cargo-machete) + stale versions (cargo-outdated)" \
	  "  deps-plan          dry-run a manifest upgrade: make deps-plan ARGS='-p quick-xml@0.40'" \
	  "  deps-upgrade       apply a manifest upgrade + semver-check: make deps-upgrade ARGS='-p quick-xml@0.40'" \
	  "  fmt                cargo fmt + taplo fmt (write)" \
	  "  fmt-check          cargo fmt --check + taplo fmt --check + taplo lint" \
	  "  lint               cargo clippy --all-targets -- -D warnings" \
	  "  commit-debug-gate  self-contained pre-push check for src/tests edits (runs gate-fast)" \
	  "  check-boundary     assert no ratatui/crossterm in src/runtime/ or src/batch_mode.rs (ADR-006, ADR-024 PE-01)" \
	  "  check-routing      assert no alternate routing patterns (ADR-007, ADR-014)" \
	  "  check-imports      assert no forbidden cross-layer imports (ADR-007)" \
	  "  check-names        assert no proprietary vendor brand names (ADR-023)" \
	  "  check-module-names assert Rust 2018 path-based modules for production modules" \
	  "  check-arch         all architecture boundary checks" \
	  "  check-disk-policy  VEX_DISK_POLICY=strict cargo test --test disk_policy_tests" \
	  "  test               cargo test --all with VEX_MODEL_TOKEN=\"\" (ci.yml variant)" \
	  "  test-nextest       cargo nextest run  (uses nextest default concurrency)" \
	  "  test-targets       cargo test --all-targets" \
	  "  test-single        run one test by name: make test-single T=test_fn_name" \
	  "  gate               full gate: fmt + lint + arch + nextest + tests" \
	  "  gate-fast          full gate (identical to gate)" \
	  "  bump               bump version: make bump V=0.1.0-alpha.4" \
	  "  release            package one target: make release TARGET=x86_64-unknown-linux-gnu" \
	  "  fix                rustfmt + taplo + renorm (all auto-fixable in one pass)" \
	  "  clean              cargo clean"


# ------------------------------------------------------------------------------
# Tool guards — fail hard with a clear install message.
#
# _require-taplo  prereq for: fmt-check, fmt, fix
# _require-rg     prereq for: check-names ONLY
#
# Why not check-routing or check-imports:
#   check_no_alternate_routing.sh  uses grep -rn  (POSIX, always available)
#   check_forbidden_imports.sh     uses grep -rn  (POSIX, always available)
#   check_forbidden_names.sh       uses rg        (ripgrep — guard required)
# ------------------------------------------------------------------------------
_require-taplo:
	@command -v taplo >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: taplo"; \
	  echo "  Install: cargo install taplo-cli --version 0.8.1"; \
	  echo "  (CI pins this version in workflow)"; \
	  echo ""; \
	  exit 1; \
	}

_require-rg:
	@command -v rg >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: rg (ripgrep)"; \
	  echo "  Required by: check_forbidden_names.sh"; \
	  echo "  Install (cargo):  cargo install ripgrep"; \
	  echo "  Install (apt):    sudo apt-get install ripgrep"; \
	  echo "  Install (brew):   brew install ripgrep"; \
	  echo ""; \
	  exit 1; \
	}

_require-nextest:
	@command -v cargo-nextest >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: cargo nextest run"; \
	  echo "  Install cargo-nextest: cargo install cargo-nextest --locked"; \
	  echo ""; \
	  exit 1; \
	}

_require-cargo-upgrade:
	@command -v cargo-upgrade >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: cargo upgrade"; \
	  echo "  Install cargo-edit upgrade support:"; \
	  echo "    cargo install cargo-edit --locked --no-default-features --features upgrade"; \
	  echo ""; \
	  exit 1; \
	}

_require-cargo-outdated:
	@command -v cargo-outdated >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: cargo outdated"; \
	  echo "  Install: cargo install cargo-outdated --locked"; \
	  echo ""; \
	  exit 1; \
	}

_require-cargo-deny:
	@command -v cargo-deny >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: cargo deny"; \
	  echo "  Install: cargo install cargo-deny --locked --version 0.22.3 --force"; \
	  echo ""; \
	  exit 1; \
	}

_require-cargo-machete:
	@command -v cargo-machete >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: cargo-machete"; \
	  echo "  Install: cargo install cargo-machete --locked"; \
	  echo ""; \
	  exit 1; \
	}

_require-cargo-semver-checks:
	@command -v cargo-semver-checks >/dev/null 2>&1 || { \
	  echo ""; \
	  echo "MISSING TOOL: cargo-semver-checks"; \
	  echo "  Install: cargo install cargo-semver-checks --locked"; \
	  echo ""; \
	  exit 1; \
	}


# ------------------------------------------------------------------------------
# Build
# ------------------------------------------------------------------------------
build:
	cargo build --all-targets

check:
	cargo check --all-targets

deps-deny: _require-cargo-deny
	@bash scripts/upgrade-deps.sh deny $(ARGS)

deps-audit: _require-cargo-machete _require-cargo-outdated
	@bash scripts/upgrade-deps.sh audit

deps-plan: _require-cargo-upgrade
	@bash scripts/upgrade-deps.sh plan $(ARGS)

deps-upgrade: _require-cargo-upgrade _require-cargo-semver-checks
	@bash scripts/upgrade-deps.sh apply $(ARGS)


# ------------------------------------------------------------------------------
# Format
# Source: ci.yml steps "Format (rustfmt)", "TOML format (taplo)", "TOML lint"
# ------------------------------------------------------------------------------
fmt: _require-taplo
	cargo fmt
	taplo fmt

fmt-check: _require-taplo
	cargo fmt --check
	bash scripts/taplo_safe.sh fmt-check
	bash scripts/taplo_safe.sh lint


# ------------------------------------------------------------------------------
# Lint
# Source: ci.yml step "Clippy (deny warnings)"
# ------------------------------------------------------------------------------
lint:
	cargo clippy --all-targets -- -D warnings


# ------------------------------------------------------------------------------
# Commit-debug gate
#
# For src/ and tests/ changes, multi-provider review (commit-debug.py) is owned
# by the agent runner in the internal devops repo at ../vexdraft relative to this
# repo root. The agent runner invokes it as part of the loop cycle before push.
# This target runs gate-fast only — the local Rust gate. It is intentionally
# self-contained so vexcoder's Makefile carries no cross-repo path assumptions.
#
# Adjacent local layout (required): ~/git-repo/vexcoder and ~/git-repo/vexdraft must
# exist side by side. The agent runner calls commit-debug.py from vexdraft directly.
# ------------------------------------------------------------------------------
commit-debug-gate: gate-fast
	@echo "commit-debug-gate: passed (self-contained local verification)"


# ------------------------------------------------------------------------------
# Architecture boundary checks
#
# Source mapping:
#   check-boundary      inline grep — ci.yml "No UI crates in src/runtime or src/batch_mode.rs"
#   check-module-names  inline find — ci.yml "Enforce Rust 2018 module entry naming"
#   check-names         scripts/check_forbidden_names.sh — ci.yml (uses rg)
#   check-routing       scripts/check_no_alternate_routing.sh — arch-contracts.yml
#   check-imports       scripts/check_forbidden_imports.sh — arch-contracts.yml
# ------------------------------------------------------------------------------
check-boundary:
	@if grep -r -F "ratatui" src/runtime/ src/batch_mode.rs \
	    || grep -r -F "crossterm" src/runtime/ src/batch_mode.rs; then \
	  echo ""; \
	  echo "FAIL check-boundary: terminal crates found in src/runtime/ or src/batch_mode.rs"; \
	  echo "  src/runtime/  -- ADR-006 (runtime mode contracts)"; \
	  echo "  src/batch_mode.rs -- ADR-024 PE-01 (BatchMode must not depend on TUI crates)"; \
	  exit 1; \
	fi
	@echo "check-boundary: clean"

check-routing:
	@bash scripts/check_no_alternate_routing.sh

check-imports:
	@bash scripts/check_forbidden_imports.sh

check-names: _require-rg
	@./scripts/check_forbidden_names.sh

check-module-names:
	@first="$$(find src -mindepth 2 -maxdepth 2 -type f -name 'mod.rs' | head -n 1)"; \
	if [[ -n "$$first" ]]; then \
	  echo ""; \
	  echo "FAIL check-module-names: mod.rs found — Rust 2018 path-based modules required"; \
	  find src -mindepth 2 -maxdepth 2 -type f -name 'mod.rs' | sort; \
	  exit 1; \
	fi
	@echo "check-module-names: clean"

check-git-drift:
	python3 scripts/check_git_contract_drift.py "$${VEX_TEST_MODULE_BASE:-origin/main}"
	python3 scripts/test_git_contract_drift.py

# The base is the branch that the change goes to. It is origin/main, or for a stacked
# pull request VEX_TEST_MODULE_BASE. The hosted check sets it from the pull request.
check-test-growth:
	python3 scripts/check_test_module_growth.py "$${VEX_TEST_MODULE_BASE:-origin/main}"

check-arch: \
  check-boundary \
  check-routing \
  check-imports \
  check-names \
  check-module-names
	@echo "check-arch: all boundaries clean"


# ------------------------------------------------------------------------------
# Tests
#
# Two variants preserved — policy: keep both (decided 2026-03-06).
#
# test         cargo test --all    with VEX_MODEL_TOKEN=""
#              Source: ci.yml — env guard prevents accidental real API calls
#
# test-nextest cargo nextest run  (uses nextest default concurrency)
#              Source: local pre-push hook + ci.yml consolidated gate
#
# test-targets cargo test --all-targets  (no token env override)
#              Source: arch-contracts.yml — broader target set
#
# All three run in make gate. Removing any of them changes CI coverage semantics.
# ------------------------------------------------------------------------------
test:
	VEX_MODEL_TOKEN="" cargo test --all

test-nextest: _require-nextest
	cargo nextest run

test-targets:
	cargo test --all-targets

check-disk-policy:
	VEX_DISK_POLICY=strict cargo test --test disk_policy_tests

test-single:
	cargo test $(T) --all-targets


# ------------------------------------------------------------------------------
# Full gate
#
# gate / gate-fast  = ci.yml + arch-contracts.yml (identical)
# ------------------------------------------------------------------------------
gate: \
	fmt-check \
	lint \
	check \
	check-arch \
	check-git-drift \
	check-test-growth \
	check-disk-policy \
	test \
	test-nextest \
	test-targets
	@echo ""
	@echo "gate: all checks passed"

gate-fast: \
	fmt-check \
	lint \
	check \
	check-arch \
	check-git-drift \
	check-test-growth \
	check-disk-policy \
	test \
	test-nextest \
	test-targets
	@echo ""
	@echo "gate-fast: passed"


# ------------------------------------------------------------------------------
# Autofix
#
# Covers: rustfmt, taplo fmt, git line-ending renormalization.
# Does NOT cover: repository checkout, toolchain install, remote publish steps.
# Those require GitHub token permissions and stay in YAML.
# ------------------------------------------------------------------------------
fix: _require-taplo
	cargo fmt
	taplo fmt
	git add --renormalize .
	@echo ""
	@echo "fix: applied — run 'make gate' to verify"


# ------------------------------------------------------------------------------
# Version bump
# ------------------------------------------------------------------------------
bump:
ifndef V
	$(error Usage: make bump V=0.1.0-alpha.4)
endif
	@bash scripts/bump-version.sh "$(V)"


# ------------------------------------------------------------------------------
# Release packaging
# ------------------------------------------------------------------------------
release:
	@VERSION="$(VERSION)" \
	 TARGET="$(TARGET)" \
	 OUT_DIR="$(if $(OUT_DIR),$(OUT_DIR),dist)" \
	 BUILD_TOOL="$(BUILD_TOOL)" \
	 bash scripts/release.sh


# ------------------------------------------------------------------------------
# Clean
# ------------------------------------------------------------------------------
clean:
	cargo clean
