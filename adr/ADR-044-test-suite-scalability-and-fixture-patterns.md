# ADR-044: Test Suite Scalability and Fixture Patterns

**Status:** Active (test-layout and fixture requirements not fully verified)  
**Chain:** ADR-041, ADR-043

## Context

Test files exceeded 300 lines with duplicated setup helpers, inconsistent async patterns, and missing parameterization, producing maintenance friction as coverage grew.

## Decision

- Require `cargo nextest run` at default concurrency in PR validation. Schedule sensitive tests individually. Report high-concurrency diagnostics separately.
- No test file exceeds ~300 lines; split by functional boundary before reaching the ceiling.
- Single integration-test aggregator at `tests/all.rs`; shared helpers at `tests/common/test_support.rs`.
- Consolidate `setup_ctx*` variants into a single `MockContextBuilder` type.
- RAII `TempEnv` guard for environment-variable mutations; replaces scattered `unsafe` env calls.
- Collapse repeated scenarios into `#[case]` parameterized tests via [`rstest`](https://docs.rs/rstest).
  `rstest` is preferred over `test-case` because it supports async tests natively (composing with
  `#[tokio::test]`), handles complex fixture types, and is already present in `Cargo.toml`.
- All async tests use `#[tokio::test]`.
- New tests assert against `project_transcript_rows` output, not internal buffer fields.
- Add [`cargo-tarpaulin`](https://docs.rs/cargo-tarpaulin) coverage reporting before the series closes.

## References

- [`rstest`](https://docs.rs/rstest) — parameterized test macros with async + fixture support
- [`tokio`](https://docs.rs/tokio) — `#[tokio::test]` async test runtime
- [`tempfile`](https://docs.rs/tempfile) — temporary file fixtures

## Implementation assessment (2026-12-11)

The proposed `tests/all.rs` and `tests/common/test_support.rs` paths are not in the current tree. [`tests/integration_test.rs`](../tests/integration_test.rs), [`tests/live_server_test.rs`](../tests/live_server_test.rs), and [`tests/dependency_direction_tests.rs`](../tests/dependency_direction_tests.rs) exceed the approximately 300-line target. [`src/test_support.rs`](../src/test_support.rs) already provides shared helpers, including `TempEnv`. Keep the existing regression tests until a replacement test layout has equivalent assertions and a documented execution result.
