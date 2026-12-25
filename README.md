<h1 align="center">globetrotter</h1>

<p align="center">Type-safe translations for every language of an application.</p>

<p align="center">
  <a href="https://luupsystems.github.io/globetrotter/">Documentation</a> ·
  <a href="#install">Install</a> · <a href="#example">Example</a> ·
  <a href="#configuration">Configuration</a> · <a href="#linting">Linting</a>
</p>

<p align="center">
  <a href="https://github.com/LuupSystems/globetrotter/actions/workflows/build.yaml"><img alt="build status" src="https://img.shields.io/github/actions/workflow/status/LuupSystems/globetrotter/build.yaml?branch=main&label=build"></a>
  <a href="https://github.com/LuupSystems/globetrotter/actions/workflows/test.yaml"><img alt="test status" src="https://img.shields.io/github/actions/workflow/status/LuupSystems/globetrotter/test.yaml?branch=main&label=test"></a>
  <a href="https://deps.rs/repo/github/LuupSystems/globetrotter"><img alt="dependency status" src="https://deps.rs/repo/github/LuupSystems/globetrotter/status.svg"></a>
  <a href="https://docs.rs/globetrotter"><img alt="docs.rs" src="https://img.shields.io/docsrs/globetrotter/latest?label=docs.rs"></a>
  <a href="https://crates.io/crates/globetrotter"><img alt="crates.io" src="https://img.shields.io/crates/v/globetrotter"></a>
</p>

<p align="center">
  <br />
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/LuupSystems/globetrotter/main/docs/screenshots/hero-light.png" />
    <img width="90%" alt="globetrotter lint reporting a translation call that misses its count argument" src="https://raw.githubusercontent.com/LuupSystems/globetrotter/main/docs/screenshots/hero.png" />
  </picture>
  <br />
  <code>globetrotter lint</code> finding a call in an application's TypeScript that misses an argument.
  <br /><br />
</p>

Write each translation once, in a TOML catalog. `globetrotter` turns it into runtime JSON for every
locale and typed bindings, so a wrong key or argument is an error in the code that uses it, while the
text stays data the application loads at runtime. There are bindings for TypeScript, Rust, C++, C#,
Dart, Elixir, Go, Java, Kotlin, Lua, PHP, Python, Ruby, Swift, Typst and Zig, each with a tested
[example](https://github.com/LuupSystems/globetrotter/tree/main/examples). The compiler or type
checker reports it before the program runs, or in
[some languages](https://luupsystems.github.io/globetrotter/docs/outputs/#other-languages) the call
itself.

Good for:

- **Applications in several languages,** such as a TypeScript frontend and a Rust backend that share
  one set of translations.
- **Text that changes without a rebuild:** a new wording is a new JSON file.
- **Catching mistakes before release:** a missing language, a template that differs between
  languages, an unused key, or a call with the wrong arguments.

Not for:

- **Rendering text:** the application renders each template with the engine it already uses, such
  as Handlebars.

## Install

Pick one:

```bash
# With Homebrew
brew install --cask LuupSystems/tap/globetrotter

# From source, which compiles it and takes a few minutes
cargo install --locked globetrotter-cli
```

[Every release](https://github.com/LuupSystems/globetrotter/releases) also has archives for Linux,
macOS and Windows.

## Example

1. Write a catalog, `translations.toml`, with each key's text in every language and the types of
   its arguments:

   ```toml
   [account.greeting]
   en = "Welcome back, {{name}}!"
   de = "Willkommen zurück, {{name}}!"
   fr = "Bon retour, {{name}} !"
   arguments = { name = "string" }

   [navigation.sign_out]
   en = "Sign out"
   de = "Abmelden"
   fr = "Se déconnecter"
   ```

2. Say what to generate in `globetrotter.yaml` beside it:

   ```yaml
   version: 1
   config:
     languages: [en, de, fr]
     engine: handlebars
     inputs: [./translations.toml]
     outputs:
       json: ./generated/translations_{{language}}.json
       typescript:
         type: ./generated/translations.ts
       rust: ./generated/translations.rs
   ```

3. Run `globetrotter` in that directory:

   ```text
      config[en]         wrote generated/translations_en.json (240 B, 168 B gzipped)
      config[de]         wrote generated/translations_de.json (246 B, 178 B gzipped)
      config[fr]         wrote generated/translations_fr.json (246 B, 177 B gzipped)
      config[typescript] wrote generated/translations.ts
      config[rust]       wrote generated/translations.rs
                         completed in 31.132154ms
   ```

4. Use the bindings. In TypeScript, every key is a member of the `Translations` type, and a template
   is a function of its declared arguments:

   ```typescript
   export type Translations = {
       readonly "account.greeting": (values: {
           readonly "name": string;
       }) => string;
       readonly "navigation.sign_out": string;
   };
   ```

   In Rust, `Translation::AccountGreeting { name: "Ada" }` names the key and carries its arguments
   for the template engine.

The [getting-started guide](https://luupsystems.github.io/globetrotter/docs/getting-started/) goes
through it step by step, and
[Generated outputs](https://luupsystems.github.io/globetrotter/docs/outputs/) shows how an
application loads and renders each file.

## Configuration

`globetrotter` reads `.globetrotter.yaml` or `globetrotter.yaml` from the current directory, or the
file or directory `--config` names. Every path is relative to the config file:

```yaml
version: 1

# Several builds by name; `config:` instead holds a single one.
configs:
  web:
    # The languages every key must have, and one JSON file each.
    languages: [en, de, fr]

    # How placeholders are read and checked: `handlebars`, or none.
    engine: handlebars
    check_templates: true

    # Turn warnings, such as a missing language, into errors; the default.
    strict: true

    # Catalogs as paths or globs; `prefix` puts a namespace before their keys.
    inputs:
      - path: ./translations/**/*.toml
        prefix: web
        exclude: ./translations/drafts/*.toml

    # The files to write; `{{language}}` is each code from `languages`.
    outputs:
      json: ./generated/translations_{{language}}.json
      typescript:
        type: ./generated/translations.ts
      rust: ./generated/translations.rs
      typst: ./generated/translations.typ

    # The sources that use the keys, for the unused-key and call checks.
    usages:
      roots: [./src]
      calls: deny

    # Lint codes turned off for every key of this build.
    allow: ["lint:duplicate"]
```

[Configuration](https://luupsystems.github.io/globetrotter/docs/configuration/) covers key prefixes
from file names and paths, and every `usages` key. The
[JSON schema](globetrotter.schema.json) lists every key, and editors read it through a
`# yaml-language-server: $schema=https://raw.githubusercontent.com/LuupSystems/globetrotter/main/globetrotter.schema.json`
first line.

## Linting

```bash
globetrotter lint
```

It checks every key of the catalog:

- **`missing-language` and `empty`:** a language the config expects is missing or empty;
- **`template`:** a template does not compile with the configured engine;
- **`placeholder`:** a value is substituted in one language but not in another;
- **`undeclared-argument` and `unused-argument`:** placeholders and `arguments` disagree;
- **`duplicate` and `identical-languages`:** text repeated across keys or languages.

With `usages.roots` or `--usages <DIR>`, it also reads the application's sources, in
[these languages](https://luupsystems.github.io/globetrotter/docs/usages/#supported-languages):

- **`unused-key`:** a key no code refers to;
- **`undefined-key`:** a call with a key no catalog defines;
- **`argument-mismatch`:** a call whose arguments differ from the declaration, read from Typst named
  arguments, JavaScript object literals and Python keyword arguments.

`lint` exits with an error on any finding. An `allow` list on a key, or in the config, turns a code
off, as in `allow = ["lint:duplicate"]`;
[Linting](https://luupsystems.github.io/globetrotter/docs/linting/) lists every check.

`--llm-judge` adds an experimental
[review by a language model](https://luupsystems.github.io/globetrotter/docs/llm-review/) that flags
a language whose text says something different, with a local Ollama or any OpenAI-compatible
endpoint.

## Outputs

- **JSON:** one file per language, loaded at runtime.
- **TypeScript:** a type with a member per key.
- **Rust:** an enum with a variant per key, which serializes as its arguments.
- **Typst:** a module, rendered in documents by the
  [Typst package](runtime/typst/globetrotter) in this repository; see
  [Typst documents](https://luupsystems.github.io/globetrotter/docs/typst/).

Each generator is a crate of its own; the [library documentation](https://docs.rs/globetrotter)
describes the interface a new one implements.

## License

MIT
