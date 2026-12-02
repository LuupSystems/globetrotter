---
title: globetrotter
description: Generate runtime translations and type-safe bindings for every language in a polyglot application from one set of TOML translation files.
toc: false
intro:
  lead: Write each translation once, in **one TOML catalog**. `globetrotter` turns it into runtime JSON for every locale and typed bindings, so the compiler checks every key and argument.
  install:
    - via: Homebrew
      command: brew install --cask LuupSystems/tap/globetrotter
    - via: Cargo
      command: cargo install --locked globetrotter-cli
  route:
    from: translations.toml
    to:
      - file: translations_en.json
        what: runtime text, one file per language
      - file: translations.ts
        what: a type for every key and its arguments
      - file: translations.rs
        what: an enum with a variant per key
      - file: translations.typ
        what: a module for Typst documents
---

{{< terminal "checks" >}}

`globetrotter lint` finds a call that forgets the `count` its template needs, even where `t` is not
typed with the bindings.

## How it works

1. At build time, `globetrotter` writes the JSON and the bindings from the catalog.
2. Code typed with the bindings does not build with a misspelled key or a missing argument.
3. `globetrotter lint` checks the calls the compiler cannot see, and the catalog itself.
4. At runtime, the application loads one language's JSON and renders it with the application's
   template engine, so a new wording ships without a new build.

## Get started

Write a catalog, `translations.toml`:

```toml {title="translations.toml"}
[cart.summary]
en = "You have {{count}} items in your cart."
de = "Du hast {{count}} Artikel in deinem Warenkorb."
fr = "Vous avez {{count}} articles dans votre panier."
arguments = { count = "number" }
```

Describe it and the outputs in `globetrotter.yaml` beside it:

```yaml {title="globetrotter.yaml"}
version: 1
configs:
  app:
    languages: [en, de, fr]
    engine: handlebars
    inputs:
      - path: ./translations.toml
    outputs:
      json:
        - ./generated/translations_{{language}}.json
      typescript:
        type: ./generated/translations.ts
```

Then generate, and lint:

```sh
globetrotter && globetrotter lint
```

Continue with:

- **[Getting started]({{< ref "docs/getting-started.md" >}}):** a catalog for three languages, from
  installing to a clean lint.
- **[The README's configuration](https://github.com/LuupSystems/globetrotter#configuration):** a
  `globetrotter.yaml` with every common key.
