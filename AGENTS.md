# Agent guidelines

Project-specific instructions for coding agents working on globetrotter.

## Architecture decision records

Before changing an area that a decision governs, read its architecture decision record in `adr/`:

- [ADR 1](adr/0001-translation-drift-is-judged-by-an-llm-not-by-embedding-similarity.md): semantic drift review through an LLM judge
- [ADR 2](adr/0002-the-typst-output-is-data-rendered-by-a-pure-typst-runtime.md): the Typst output and its runtime package
- [ADR 3](adr/0003-usage-analysis-is-syntactic-and-counts-only-literal-evidence.md): unused-key detection and call checks
- [ADR 5](adr/0005-the-template-engine-is-configured-never-guessed.md): template engine resolution
- [ADR 6](adr/0006-output-languages-are-tested-together.md): the feature combinations CI tests
- [ADR 7](adr/0007-every-output-language-is-one-generator.md): output languages, their generators and the default features

A change that alters a recorded decision adds a new ADR that supersedes the old one and sets the old one's status to `superseded by [ADR N](NNNN-….md)`.
An accepted ADR is otherwise a record: fix its facts and code pointers, never its decision.

## Layout

- `crates/globetrotter-model`: the catalog model, TOML parsing, validation, template analysis and catalog lints.
- `crates/globetrotter`: the library that runs a config, writes outputs and scans source usages (`dead_keys/`).
- `crates/globetrotter-cli`: the `globetrotter` binary.
- `crates/globetrotter-<language>`: one output generator per language.
- `crates/globetrotter-llm-judge`: the LLM client behind `lint --llm-judge`.
- `crates/test-util`: the `#[test_util::test]` attribute every test uses.
- `runtime/typst/globetrotter`: the pure-Typst rendering package.
- `docs/`: the Hugo documentation site.

## Commands

Run the tasks in `taskfile.yaml` rather than the cargo commands behind them; they carry the flags CI uses.

- `task test:fc` and `task lint:fc` are the gates CI runs, across a few feature combinations and, for lint, every target.
  The output languages are always enabled together, see [ADR 6](adr/0006-output-languages-are-tested-together.md).
- `task test` and `task check` are the fast inner loop.
- `task test:typst` compiles the Typst runtime tests and the Typst example and needs `typst` from `mise.toml`.
- `task format` formats the workspace.
- `task docs` previews the documentation site in `docs/` (Hugo with the recto theme), and `task docs:build` builds it as the pages workflow does.
- `task docs:terminals` regenerates the docs examples and terminal captures after a change to CLI output, and `task docs:screenshots` the README's screenshot from them.

## Tests

Mark every test `#[test_util::test]`, not `#[test]` or `#[tokio::test]`.
The attribute installs `color_eyre` and lets the body use `?`.
Import `use color_eyre::eyre;` once per test module and qualify `eyre::Result`, `eyre::eyre!` and `eyre::bail!` through it.
Propagate fallible setup with `?`; `clippy.toml` keeps `unwrap` and `expect` denied in tests.

Golden tests compare generated output byte for byte with checked-in fixtures.
`.gitattributes` keeps LF line endings in every checkout for that reason.

## Changelog and versions

A pull request with a user-facing change (a feature, a fix users can notice, a behavior or breaking change) adds one bullet under `## Unreleased` in `CHANGELOG.md`: a bold one-line statement, optionally followed by one short sentence that names the config key, command or flag.
Lead a breaking change with `**Breaking:`.
CI, tooling, tests, refactors and dependency bumps get no entry.
A release moves the `## Unreleased` entries under a new `## vX.Y.Z` heading before the bump, which commits `CHANGELOG.md` through `.bumpversion.toml`.

A patch release keeps every user working without a change on their side.
Users rely on:

- the config file and the format of the translation files,
- the commands, flags and exit statuses of the CLI, and the lint codes in `allow` lists,
- the generated files: the shape of the JSON, and the names and types in the bindings,
- the functions and errors of the Typst runtime package,
- the parts of the `globetrotter` library that a build script needs: the config types and `Executor`.

Anything that can break one of them, or that users have to adapt to, such as a new default or input that is now refused, makes the release a minor one.
The other crates are internal layers and promise nothing of their own.
Major versions are not used.

## Configuration schema

`globetrotter.schema.json` is maintained by hand and rejects unknown keys.
Add every new config key, alias or enumeration value to it in the same change.

## Multiline strings

Use `indoc!` for multiline string literals and `formatdoc!` when they interpolate values.
