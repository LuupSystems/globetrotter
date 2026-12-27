---
title: Typst documents
weight: 5
description: Translate a Typst document from the same catalog, with a generated module and a small Typst package that checks every call and renders a Handlebars subset.
---

# Typst documents

`globetrotter` can translate [Typst](https://typst.app/) documents from the same catalog as the
application. It writes one `.typ` module with the same translations as the JSON files plus the
argument types of every key. The module carries data only: the
[Typst runtime package](#rendering-with-the-typst-runtime) imports it, checks every call and renders
the templates.

## Generating the module

Configure one path or a list under `outputs.typst`:

```yaml
version: 1
config:
  languages: [en, de]
  engine: handlebars
  inputs: [translations.toml]
  outputs:
    typst: generated/translations.typ
```

For a catalog with a `greeting` template and a `plain` literal, the module contains:

```typst
#let version = "1"

#let engine = "handlebars"

#let languages = ("en", "de")

#let arguments = (
  "greeting": ("name": "string"),
  "plain": (:),
)

#let translations = (
  "en": (
    "greeting": "Hello {{name}}!",
    "plain": "Hello world",
  ),
  "de": (
    "greeting": "Hallo {{name}}!",
    "plain": "Hallo Welt",
  ),
)
```

| Name | Value |
|---|---|
| `version` | Format version, shared with the JSON output. |
| `engine` | The configured template engine name, or `none`. |
| `languages` | Language codes in configured order. |
| `arguments` | Key to a dictionary of argument names and their catalog types: `any`, `string`, `number`, `integer`, `float`, `isodatetime`, or `boolean`. |
| `translations` | Language to a dictionary of key and source string, with the same keys as `arguments`. |

Keys and argument names are dictionary strings, so dots and dashes need no escaping. A key without
arguments is a literal that a runtime returns verbatim; every other key is a template for `engine`.
A runtime uses `arguments` to reject unknown keys and missing, unexpected, or mistyped arguments
before rendering, so a faulty call fails the document's compilation. Missing translations follow
the JSON output: they fail generation in strict mode and become placeholder text otherwise.

## From a Rust build script

The Typst generator is always part of the library. A build script that needs no Rust or TypeScript
bindings turns off the default features, which only add those two generators:

```toml
[build-dependencies]
globetrotter = { version = "0", default-features = false }
```

Add this output to the same `Outputs` builder used for Rust or JSON, then run the executor as in
[`examples/example-rust/build.rs`](https://github.com/LuupSystems/globetrotter/blob/main/examples/example-rust/build.rs):

```rust
let outputs = Outputs::new()
    .with_binding(Binding::new(Target::Typst, out_dir.join("translations.typ")));
let config = Config::new("pdf")
    .with_languages([Language::En, Language::De])
    .with_template_engine(TemplateEngine::Handlebars)
    .with_input(Input::new("translations.toml"))
    .with_outputs(outputs);
```

The module can be embedded with `include_str!(concat!(env!("OUT_DIR"), "/translations.typ"))`
and handed to an embedded Typst compiler at the path its document imports.

## Rendering with the Typst runtime

The repository ships a small pure-Typst package in
[`runtime/typst/globetrotter`](https://github.com/LuupSystems/globetrotter/tree/main/runtime/typst/globetrotter),
versioned with the module format it reads. It is not published to Typst Universe: vendor its
`lib.typ`, or copy the directory to `{data-dir}/typst/packages/local/globetrotter/0.1.0` and import
`@local/globetrotter:0.1.0`.

```typst
#import "@local/globetrotter:0.1.0": translator
#import "generated/translations.typ" as catalog

#let t = translator(catalog, "en", helpers: (
  pluralize: (word, count) => if count == 1 { word } else { word + "s" },
))

#t("greeting", name: "Ada")   // "Hello Ada!"
#t("cart.items", count: 3)    // "3 items" for "{{count}} {{pluralize \"item\" count}}"
```

`translator(module, lang, helpers: (:))` returns `t(key, ..arguments)`, which renders a `str`.
Arguments are named. A key without arguments returns its literal verbatim; a module generated with
`engine: none` renders only literals. Helpers are Typst functions that receive the evaluated
parameters positionally and return a `str`, number, boolean, or `none`; close over anything else
they need, such as the language.

A faulty call panics, which fails the document's compilation, with a message that names the key
and the construct. These calls are faulty:

- an unknown language or key;
- a positional value;
- a missing or unexpected argument, or one of the wrong type, as the table below shows;
- an unknown helper;
- a template construct outside the subset below.

| Declared type | Accepted Typst types |
|---|---|
| `string`, `isodatetime` | `str` |
| `number`, `integer` | `int`, like the other generated bindings |
| `float` | `int` or `float` |
| `boolean` | `bool` |
| `any` | every type |

The runtime implements a Handlebars subset:

| Construct | Behavior |
|---|---|
| `{{path}}`, `{{{path}}}` | The value as plain text; neither form escapes HTML. |
| `{{[arg-name]}}`, `{{user.name}}` | Segment literals and dictionary fields of an argument. |
| `{{#if path}}…{{else}}…{{/if}}`, `{{#unless path}}…{{/unless}}` | Handlebars truthiness: `none`, `false`, zero, `""`, and `()` are false. |
| `{{! comment }}`, `{{!-- comment --}}` | Removed. |
| `{{name param …}}` | A registered helper, called with paths and string or number literals. |

Numbers render with an ASCII minus sign, booleans as `true` or `false`, and `none` as empty text.
As in Handlebars, a line that holds only one block tag or comment adds nothing to the text.
Braces inside a quoted string or a bracketed segment belong to it, and a backslash there escapes
its closing quote or bracket.

These Handlebars constructs panic:

- `{{#each}}` and `{{else if}}`;
- partials;
- whitespace control (`~`), in comments too;
- `this`, `../` and `@` data variables;
- subexpressions and hash arguments;
- `\{{` escapes, and a string or bracketed segment that ends in a backslash.

Keep the templates a Typst document renders within this subset: `check_templates` checks full
Handlebars syntax, not the subset.

The [`examples/example-typst`](https://github.com/LuupSystems/globetrotter/tree/main/examples/example-typst)
directory generates a module, lints its document's usages, and renders it with a registered helper.

## Checking the document

`globetrotter lint` scans Typst documents like other sources. Calls such as
`#t("greeting", name: "Ada")` keep their keys alive, and `t("status." + kind)` follows the
configured dynamic policy. Every call with a literal key is also checked for an undefined key and
for named arguments that contradict the declaration, including calls in branches the document
never renders; `calls: deny` makes those findings errors. The default `functions` recognize `t`,
`$t`, and `translate`; list the translator's name when you bind it differently:

```yaml
usages:
  roots: [./document]
  functions: [tr]
  calls: deny
```

See [Linting]({{< ref "usages.md#static-and-dynamic-usages" >}}) for the recognized call shapes
and [call checks]({{< ref "usages.md#check-translation-calls" >}}) for the argument rules.

