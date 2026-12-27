---
title: CLI reference
weight: 9
description: Every globetrotter command and option, with its default, as the binary prints them.
---

# CLI reference

`globetrotter` without a command generates every configured output. Two commands work on the same
configs and catalogs:

- **`format`** sorts the keys of each catalog in place.
- **`lint`** checks the catalogs, and with source roots the code that uses them.

## Generate

```sh
globetrotter [OPTIONS]
```

{{< terminal "help" >}}

The options every command takes:

- {{< def "flag-config" >}}-c, --config <PATH>{{< /def >}}: a config file, or a directory to
  look for one in. Repeatable. Without it, `globetrotter` reads `.globetrotter.yaml` or
  `globetrotter.yaml` from the current directory. Generating without a config is an error.
- {{< def "flag-engine" >}}--engine <ENGINE>{{< /def >}}: the template engine, in place of
  the config's `engine`.
- {{< def "flag-strict" >}}--strict[=<BOOL>]{{< /def >}}: turns warnings into errors.
- {{< def "flag-check" >}}--check[=<BOOL>]{{< /def >}}: compiles every template, as
  `check_templates` does.
- {{< def "flag-dry-run" >}}--dry-run[=<BOOL>]{{< /def >}}: runs without writing a file.
- {{< def "flag-absolute" >}}--absolute[=<BOOL>]{{< /def >}}: prints absolute paths instead
  of paths relative to the configs' common directory.
- {{< def "flag-max-keys" >}}--max-keys <N>{{< /def >}}: reads only the first `N` keys of
  each config, and warns that it did; for trying a change on a large catalog.
- {{< def "flag-cache-dir" >}}--cache-dir <DIR>{{< /def >}}: where cached data, such as
  LLM verdicts, is kept; `GLOBETROTTER_CACHE_DIR` sets it too.
- {{< def "flag-color" >}}--color <CHOICE>{{< /def >}}: `always`, `never` or `auto`;
  `GLOBETROTTER_COLOR` sets it too. `auto`, the default, uses colors only in a terminal, and not when
  `NO_COLOR` is set or `TERM` is `dumb`.
- {{< def "flag-log" >}}--log <LEVEL>{{< /def >}} and `--log-format <FORMAT>`: the log level
  unless `RUST_LOG` is set, and `pretty`, `pretty-compact` or `json` logs.

## Format

```sh
globetrotter format [OPTIONS]
```

{{< terminal "format-help" >}}

`format` sorts keys, ascending unless `--order descending`, and keeps every comment with the key it
belongs to. That is the key below the comment, or the one above it when the comment follows its last
entry directly and a blank line or the end of the file comes next. `#!` comments stay at the top of
the file, as [file-level comments]({{< ref "translations.md#file-level-comments" >}}) describes.
{{< def "flag-translation" >}}-i, --translation <FILE>{{< /def >}} formats a file beside the config's
inputs, or without a config. `lint` takes it too.
`--check` changes nothing and exits with an error when a file would change, for CI. `--dry-run`
changes nothing either and names the files that would change.
Without the flag, `dry_run: true` in a config entry does the same for files that only such entries
select.

## Lint

```sh
globetrotter lint [OPTIONS]
```

{{< terminal "lint-help" >}}

Its own options, in groups:

- **Source usages:** `--usages <DIR>` (repeatable), `--dynamic-usages` and `--call-usages`, each
  `allow`, `warn` or `deny`, and `--no-ignore` and `--no-gitignore`; see
  [Unused keys and translation calls]({{< ref "usages.md" >}}).
- **Duplicates:** `--no-duplicates` turns off the `duplicate` and `identical-languages` checks.
- **LLM review:** `--llm-judge` turns it on, and the `--llm-*` options choose the endpoint, model,
  prompt, requests and cache; see [LLM drift review]({{< ref "llm-review.md" >}}).
