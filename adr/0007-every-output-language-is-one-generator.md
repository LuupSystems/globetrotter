# 7. Every output language is one generator, and only heavy ones are features

**Status:** accepted · **Date:** 2026-12-24

## Context

A configured output used to have its own config type, parser, builder, generation method, error type and Cargo feature per language.
Adding a language meant changing all of them, so Go and Python were accepted in configs for a long time without generating anything.
[ADR 4](0004-the-library-leaves-heavy-features-off-by-default.md) made every output language a feature, although only TypeScript (swc) and Rust (syn) have heavy dependencies.

## Decision

A config holds its bindings as one list of targets and paths, and a target is a variant of `Target`.

- `Binding::generate` maps each target to its generator in one exhaustive match.
- Each language has a crate, `globetrotter-<language>`, with a function that turns a validated catalog into the text of one file.
- TypeScript, Rust and Typst have outputs of their own shape.
  Every other language gets one function per key, which returns the key with its arguments, so that its output needs no runtime library.
  `naming` in the model crate names these functions and their parameters, and rejects names that do not form identifiers.
- The executor owns everything else: paths, dry runs, conflicts between files, writing and errors.
- An output or option that nothing reads is an error in the config.
- Only generators with heavy dependencies are features: `typescript` and `rust`, both on by default. All others are always part of the library.
- `rayon`, `llm-judge` and `tree-sitter` stay off by default in the library, and the CLI turns them on.
- The workspace depends on `globetrotter-model` without its default features, so that no generator brings in `rayon`.

## Consequences

- A new language adds a crate, a dependency on it, a `Target` variant with its arm in `Binding::generate`, and a schema entry.
  A test compares the schema with `Target`.
- A config for a language whose feature is off fails with an error that names the feature.
- Every new heavy dependency still needs a feature that is off for library consumers who do not ask for it.

## References

- `crates/globetrotter/src/target.rs`
- `crates/globetrotter-model/src/naming.rs`
- `Binding` and `parse_bindings` in `crates/globetrotter/src/config/v1/mod.rs`
- `crates/globetrotter/Cargo.toml` and `crates/globetrotter-cli/Cargo.toml`, `[features]`
