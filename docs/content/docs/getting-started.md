---
title: Getting started
weight: 1
description: Install globetrotter, write a catalog for three languages, generate JSON and Rust and TypeScript bindings, and lint it.
---

# Getting started

This guide goes from an empty directory to generated translations for English, German and French,
with Rust and TypeScript bindings. Every file it shows is in the repository's
[`docs/examples/quickstart`](https://github.com/LuupSystems/globetrotter/tree/main/docs/examples/quickstart).

## 1. Install globetrotter

{{< tabs group="install" >}}
{{< tab name="homebrew" label="Homebrew" >}}

```sh
brew install --cask LuupSystems/tap/globetrotter
```

{{< /tab >}}
{{< tab name="cargo" label="Cargo" >}}

The `globetrotter-cli` crate builds the binary from source, which takes a few minutes:

```sh
cargo install --locked globetrotter-cli
```

{{< /tab >}}
{{< tab name="release" label="Release archive" >}}

Every [GitHub release](https://github.com/LuupSystems/globetrotter/releases) has an archive for
Linux, macOS and Windows. Extract it and put the `globetrotter` binary on your `PATH`.

{{< /tab >}}
{{< /tabs >}}

Check that it runs:

```console
$ globetrotter --version
globetrotter-cli 0.0.18
```

## 2. Write the catalog

A catalog is a TOML file with one table per translation key. Create `translations.toml`:

{{% example "quickstart/translations.toml" %}}

- **`[account.greeting]`:** the table path is the key, `account.greeting`.
- **`en`, `de` and `fr`:** one field per language, holding its text as a
  [Handlebars](https://handlebarsjs.com/) template.
- **`arguments`:** each placeholder with its type, which the generated bindings use.

[Translation files]({{< ref "translations.md" >}}) covers keys, the argument types and comments.

## 3. Configure the outputs

Create `globetrotter.yaml` beside it:

{{% example "quickstart/globetrotter.yaml" %}}

The config:

- **`languages`:** expects English, German and French for every key;
- **`engine`, `check_templates`:** compile every template as Handlebars;
- **`strict`:** turns warnings, such as a missing language, into errors;
- **`prefix`:** puts `app.` in front of every key from this file;
- **`outputs`:** writes one JSON file per language, and TypeScript and Rust bindings once.

Paths are relative to the config file, not to the directory you run `globetrotter` in.

## 4. Generate

Run `globetrotter` in the directory that holds the config. Without `--config`, it reads
`globetrotter.yaml` from the current directory:

{{< terminal "generate" >}}

Each language gets its own JSON file, which the application loads at runtime:

{{% example "quickstart/generated/translations_en.json" %}}

The bindings describe the same keys and arguments for the compiler:

{{< tabs group="binding" >}}
{{< tab name="typescript" label="TypeScript" >}}
{{% example "quickstart/generated/translations.ts" %}}
{{< /tab >}}
{{< tab name="rust" label="Rust" >}}
{{% example "quickstart/generated/translations.rs" %}}
{{< /tab >}}
{{< /tabs >}}

With the `Translations` type, a misspelled key or a missing argument is a compile error:

```typescript
declare const t: Translations;

// "You have 3 items in your cart."
t["app.cart.summary"]({ count: 3 });
// Error: property "count" is missing.
t["app.cart.summary"]({});
```

The German and French files have the same keys, so the application picks a language at runtime
without changing a lookup. Change the catalog or the config and run `globetrotter` again; never edit
the generated files. [Generated outputs]({{< ref "outputs.md" >}}) shows how an application uses
each of them.

## 5. Lint the catalog

`globetrotter lint` reads the same config, checks every translation and writes nothing:

{{< terminal "lint" >}}

It reports missing languages, templates that do not compile and placeholders that differ between
languages, and exits with an error on any finding, so CI can run it. Given your application's source directories, it also finds keys no code uses and calls
with an undefined key or the wrong arguments; [Linting]({{< ref "linting.md" >}}) lists every check.

## Next steps

- **[Unused keys and translation calls]({{< ref "usages.md" >}}):** point `lint` at the
  application's sources, and catch a call with a misspelled key or a missing argument.
- **[Configuration]({{< ref "configuration.md" >}}):** several catalogs, key prefixes and several
  builds in one repository.
- **[Continuous integration]({{< ref "ci.md" >}}):** fail a pull request on a lint finding or a
  stale generated file.
- **[Typst documents]({{< ref "typst.md" >}}):** translate a Typst document with the same catalog.
