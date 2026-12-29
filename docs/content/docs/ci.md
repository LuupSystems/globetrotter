---
title: Continuous integration
weight: 10
description: Check in CI that catalogs are formatted and pass lint, and that committed generated files are current, with a GitHub Actions job.
---

# Continuous integration

Three checks keep translations right on every pull request:

1. **Format:** the catalogs are formatted.
2. **Lint:** the catalogs, and the code that uses them, pass `globetrotter lint`.
3. **Generate:** the committed generated files match the catalogs.

Keep them as separate steps, so a failure says which one broke.

## Check committed output

When the generated files are committed, run all three and fail on a difference:

```sh
globetrotter format --check
globetrotter lint
globetrotter
git add --intent-to-add generated/
git diff --exit-code HEAD -- generated/
```

Replace `generated/` with the output paths of your config. `git add --intent-to-add` makes a generated
file that nobody committed count as a difference too. The check runs the same config as
developers do, so it needs no second list of the expected keys.

## GitHub Actions

Pin the version in a [mise](https://mise.jdx.dev/) config, so that developers and CI generate the same
files. Update the pin and the generated files together:

```toml {title="mise.toml"}
[tools]
"github:LuupSystems/globetrotter" = "0.2.0"
```

If the project has a `mise.lock`, run `mise lock --platform linux-x64` and commit that file too, since
the job installs only what is locked for its platform.

This job installs the released binary:

```yaml {title=".github/workflows/translations.yaml"}
name: translations
on:
  pull_request:
  push:
    branches: [main]

jobs:
  translations:
    runs-on: ubuntu-24.04
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@v7
      - name: Install globetrotter
        uses: jdx/mise-action@v5
        with:
          install_args: github:LuupSystems/globetrotter
      - name: Check formatting
        run: globetrotter format --check
      - name: Lint translations
        run: globetrotter lint
      - name: Verify generated files
        run: |
          globetrotter
          git add --intent-to-add generated/
          git diff --exit-code HEAD -- generated/
```

## Generate instead of commit

When the generated files are not committed, generate them right before the build:

```yaml
- name: Generate translations
  run: globetrotter
- name: Build
  run: cargo build --locked
```

Cache the compiler's output, not the generated files, so every log shows what `globetrotter` wrote.

## The LLM review

Keep [`--llm-judge`]({{< ref "llm-review.md#in-ci" >}}) out of a required check: it depends on a
reachable model, and its findings are suggestions that never fail `lint`.
