# AGENTS.md

## No tests

Application code only. This workspace has no automated tests of any kind, and none get added back: unit tests, `#[test]` or `#[cfg(test)]` code, `tests/` directories, `tests.rs` / `*_tests.rs` files, mocks, fuzzers, golden or snapshot files, motion audits, test benchmarks, or CI test steps.

Don't spend time writing, fixing, or running tests. Verify a change by building and running the app (`--scene`, `--fixture`, a story, or live).

Scenes, stories, and `--fixture` are app features for looking at the app, not tests: don't turn them into assertions.
