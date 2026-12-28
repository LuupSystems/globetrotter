---
title: Linting
weight: 6
description: What globetrotter lint checks in a catalog, what a finding looks like, and how to turn one off for a key, a file or a build.
---

# Linting

`globetrotter lint` checks the catalogs a config reads, and writes no file. It reads the config the
same way generation does, so it runs where `globetrotter` runs:

```sh
globetrotter lint
```

It reports each finding under its code:

- **`missing-language`:** a key lacks a language the config expects.
- **`empty`:** a translation is empty.
- **`whitespace`:** a translation starts or ends with spaces or tabs.
- **`template`:** a template does not compile with the configured engine.
- **`placeholder`:** a value is substituted in some languages but not in another. A name that only
  selects a wording, such as `{{#if formal}}`, may be left out of a language without that
  distinction.
- **`dead-condition`:** a condition whose branches are identical, so it changes nothing.
- **`undeclared-argument`:** a template uses a placeholder `arguments` does not declare.
- **`unused-argument`:** a declared argument no language uses.
- **`identical-languages`:** two languages of one key have the same text, often an untranslated
  copy. Variants of one language, such as `en-US` and `en-GB`, may have the same text.
- **`duplicate`:** two keys have the same text.
- **`llm-drift`:** a language says something different, with the
  [LLM drift review]({{< ref "llm-review.md" >}}) turned on.

Given the application's sources, it also checks them against the catalog, as
[Unused keys and translation calls]({{< ref "usages.md" >}}) describes.

The template checks use the configured `engine` (or `--engine`) and are never run with a guessed
one: without an engine, or with one that has no template analysis yet, they are skipped and a note
says so. Handlebars is the only engine with template analysis today.

A value is known by the path that leads to it from the arguments, however a template writes it:
`{{#each items as |item|}}{{item.price}}{{/each}}` and `{{#each items}}{{price}}{{/each}}` both
substitute `items.price`, and so does `{{items.[0].price}}`: the items of a list are not told apart.
A finding is only made where the templates leave no other reading. What one of the application's
helpers makes of a value is unknown, so in the block of a helper that is given one, such as
`{{#list items}}`, no name is reported as undeclared or missing.

Most findings are warnings, and `--strict` turns them into errors. The config's `strict` applies to
generation only.

## Findings

Each finding names its code in brackets, shows where it is, and says what is wrong. Given the
application's sources, a lint that finds a call missing an argument prints:

{{< terminal "checks" >}}

`lint` exits with an error when it reports a warning or an error, so CI fails on any finding.

## Turning a finding off

Turn a code off by listing it with the `lint:` prefix in an `allow` list:

- **on a key or a table** in the catalog, for that key or every key below it, as
  [Translation files]({{< ref "translations.md#lint-exceptions" >}}) shows;
- **in the config**, for every key of the build, as
  [Configuration]({{< ref "configuration.md#lint-exceptions" >}}) shows.

```toml
[product.name]
en = "Globetrotter"
de = "Globetrotter"
allow = ["lint:identical-languages"]
```

`--no-duplicates` turns both duplicate checks off for one run.


