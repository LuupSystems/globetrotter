# 6. Output languages are tested together, not in every combination

**Status:** accepted · **Date:** 2026-12-24

## Context

The cargo-fc matrix treated the output languages as mutually exclusive alternatives, next to a `default` row that enables all of them.
Combined with the other features, the library and the CLI had 105 feature combinations, each tested on three systems and linted for three targets.
Every new language would have added sixteen more, while the shipped CLI and almost every library consumer enable the default set.

## Decision

The matrix varies only features whose combinations carry a risk of their own.

- The languages are excluded from the varied set, and `default` turns all of them on.
- `rayon` is excluded in the library and the CLI, because both only forward it to the model crate.
- `default`, `llm-judge`, `tree-sitter` and every new feature stay in the varied set.

## Consequences

- The library has 8 combinations and the CLI has 5.
- A new language adds a line to the exclusions and no combination.
- A build with a single language is not tested, so a mistake in its `cfg` gates shows up only for a consumer who selects that language alone.

## References

- `[package.metadata.cargo-fc]` in `crates/globetrotter/Cargo.toml` and `crates/globetrotter-cli/Cargo.toml`
- [ADR 4](0004-the-library-leaves-heavy-features-off-by-default.md)
