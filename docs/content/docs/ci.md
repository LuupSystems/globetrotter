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
git diff --exit-code -- generated/
```

Replace `generated/` with the output paths of your config. The check runs the same config as
developers do, so it needs no second list of the expected keys.

## GitHub Actions

This job installs a pinned release binary for the Ubuntu runner, avoiding a build of all the source
language parsers on every run:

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
        run: |
          version=0.0.18
          archive="globetrotter_${version}_linux_amd64.tar.gz"
          release="https://github.com/LuupSystems/globetrotter/releases/download/v${version}"
          cd "$(mktemp -d)"
          curl -fsSLO "$release/$archive"
          curl -fsSLO "$release/checksums.txt"
          sha256sum --check --ignore-missing checksums.txt
          tar -xzf "$archive"
          install -m 0755 -D globetrotter "$RUNNER_TEMP/globetrotter-bin/globetrotter"
          echo "$RUNNER_TEMP/globetrotter-bin" >> "$GITHUB_PATH"
      - name: Check formatting
        run: globetrotter format --check
      - name: Lint translations
        run: globetrotter lint
      - name: Verify generated files
        run: |
          globetrotter
          git diff --exit-code -- generated/
```

Update the pin and the generated files together. For a different runner, choose the corresponding
archive from the [releases](https://github.com/LuupSystems/globetrotter/releases).

If a release binary is unavailable for your platform, install the same version from crates.io
with a Rust toolchain instead. Allow extra time for compilation:

```sh
cargo install --locked globetrotter-cli --version 0.0.18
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
