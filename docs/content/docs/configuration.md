---
title: Configuration
weight: 2
description: Where globetrotter finds its YAML config, how inputs become keys, the output paths, and several builds in one repository.
---

# Configuration

`globetrotter` reads a versioned YAML file. It names the catalogs to read, the languages each key
must have, how templates are checked, and the files to write:

{{% example "quickstart/globetrotter.yaml" %}}

The repository's
[`globetrotter.schema.json`](https://github.com/LuupSystems/globetrotter/blob/main/globetrotter.schema.json)
describes every key. Editors that use the YAML language server complete and check the config with
it, given this first line:

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/LuupSystems/globetrotter/main/globetrotter.schema.json
```

## Where globetrotter looks

Without `--config`, `globetrotter` looks in the current directory for one of these files:

- **`.globetrotter.yaml`**, which wins when both exist;
- **`globetrotter.yaml`**.

`--config` (`-c`) names a file, or a directory to look in the same way. It is repeatable, so one
run can build several configs:

```sh
globetrotter -c packages/web -c packages/api/globetrotter.yaml
```

Every path inside a config is relative to that config file, not to the directory `globetrotter`
runs in. The same config therefore works from the repository root, a nested build script and CI.

## One build or several

A file starts with `version: 1`; without it, `globetrotter` assumes the latest version and warns.
It then holds one of these:

- **`config`:** one unnamed build, which diagnostics call `config`;
- **`configs`:** several builds by name, each with its own languages, inputs and outputs.

```yaml {title="globetrotter.yaml"}
version: 1
configs:
  web:
    languages: [en, de]
    inputs: [./web/translations.toml]
    outputs:
      json: ./web/generated/translations_{{language}}.json
  api:
    languages: [en, de, fr]
    inputs: [./api/translations.toml]
    outputs:
      json: ./api/generated/translations_{{language}}.json
```

Diagnostics name the build they come from, such as `web` or `api`. Use several builds for packages
that are deployed on their own, and one build with several inputs for one application.

## Languages

`languages` lists the languages every key must provide, and the JSON files to write:

```yaml
languages: [en, de, pt-BR, zh-Hans]
```

A language is its two-letter
[ISO 639-1](https://en.wikipedia.org/wiki/List_of_ISO_639_language_codes) code. A script, a region or
both can follow, as in `zh-Hans`, `pt-BR`, `es-419` and `zh-Hant-TW`. Upper and lower case matter, so
that a language has the same name in every catalog and file. Each language is on its own: a key needs a
text for `pt` and for `pt-BR` if both are listed.

Each code fills the `{{language}}` placeholder of the JSON output paths. Without `languages`,
`globetrotter` warns, writes no JSON and leaves the Typst module without translations; `lint` then
checks every key for each language that any key has.

## Templates and strictness

```yaml
engine: handlebars
check_templates: true
strict: true
```

- **`engine`:** how placeholders are read; `handlebars` reads `{{name}}`. Without an engine, `lint`
  skips the template checks.
- **`check_templates`:** compiles every template while generating. On by default. It supports only
  Handlebars, so set it to `false` for a catalog with arguments that has another engine or none.
- **`strict`:** turns warnings, such as a missing translation, into errors that stop generation. On by
  default. `globetrotter lint` follows only the `--strict` flag.

The [CLI flags]({{< ref "cli.md" >}}) `--engine`, `--check` and `--strict` override these for one
run.

## Inputs

An input is a path or glob:

```yaml
inputs:
  - ./translations.toml
```

or a mapping that also says how its keys are named:

```yaml
inputs:
  - path: ./translations/**/*.toml
    prefix: app
    prepend_filename: true
```

The optional fields add parts in front of every key the input's files define:

- **`prepend_relative_path`:** the file's path relative to the config file, without its
  extension, such as `translations.shop.cart` for `translations/shop/cart.toml`. It replaces
  `prepend_filename` when both are `true`.
- **`prepend_filename`:** the file's name without its extension, such as `cart`.
- **`prefix`:** a fixed part, which comes after the path or file name.
- **`separator`:** what joins the parts, `.` by default.

With the input above, `[checkout.submit]` in `translations/shop/cart.toml` becomes
`cart.app.checkout.submit`. Use the smallest namespace that keeps keys from colliding: a fixed
`prefix` per application or package is usually enough. The parts add up: `prefix: cart` with
`prepend_filename` on `cart.toml` gives `cart.cart.checkout.submit`. Set only one of the two when
both would give the same name.

`exclude` drops files the glob would otherwise read. It takes one pattern or a list, and a pattern
that matches nothing is not an error:

```yaml
inputs:
  - path: ./translations/**/*.toml
    exclude:
      - ./translations/drafts/*.toml
      - ./translations/legacy.toml
```

## Outputs

Each output takes one path or a list of paths:

```yaml
outputs:
  # One file per language; `{{language}}` is each code from `languages`.
  json: ./generated/translations_{{language}}.json

  # TypeScript types for every key and its arguments.
  typescript:
    type: ./generated/translations.ts

  # A Rust enum with one variant per key.
  rust: ./generated/translations.rs

  # A Typst module for the Typst runtime package.
  typst: ./generated/translations.typ

  # One function per key, for Python and other languages.
  python: ./generated/translations.py

  # The languages with packages or namespaces also need the one of the file.
  java:
    path: ./src/main/java/com/example/Translations.java
    package: com.example
```

Every output needs a file of its own. A JSON path without `{{language}}`, its only placeholder, works
for a single language only, and two builds cannot write the same file.

`globetrotter` creates missing directories, and writes nothing unless it could generate every output
of every build. [Generated outputs]({{< ref "outputs.md" >}}) shows what each file holds, and
[Typst documents]({{< ref "typst.md" >}}) the Typst module.

## Source usages

`usages` names the application sources that use a build's keys. With it, `globetrotter lint` finds
keys no code uses, and calls with an undefined key or the wrong arguments:

```yaml
usages:
  roots: [./src]
  calls: deny
```

[Unused keys and translation calls]({{< ref "usages.md" >}}) covers every `usages` key.

## Lint exceptions

`allow` turns lint codes off for every key of the build:

```yaml
allow: ["lint:duplicate", "lint:llm-drift"]
```

It uses the same `lint:` spelling as a key's own `allow` list, and the two add up: a code the config
allows cannot be turned back on for one key. Allow a code here only when it is noise across the
whole catalog. A single intentional exception belongs on its key, where the reason sits next to the
text, as [Translation files]({{< ref "translations.md#lint-exceptions" >}}) shows.
