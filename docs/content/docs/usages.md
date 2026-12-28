---
title: Unused keys and translation calls
weight: 7
description: Point globetrotter lint at the application's sources to find unused keys, undefined keys and calls with the wrong arguments.
---

# Unused keys and translation calls

Given the application's source directories, `globetrotter lint` compares them with the catalog and
reports:

- **`unused-key`:** a key no source refers to;
- **`undefined-key`:** a call with a key no catalog defines;
- **`argument-mismatch`:** a call whose arguments differ from the key's declaration;
- **`dynamic-usage`:** a call that builds its key at runtime, when the policy asks for it.

[Linting]({{< ref "linting.md#findings" >}}) shows what these findings look like. Like every
finding, they make `lint` exit with an error.

## Point lint at your sources

Name the source directories on the command line:

```sh
globetrotter lint --usages ./src --usages ./packages
```

Or declare them on each config, which suits a monorepo where each build belongs to its own
packages:

```yaml {title="globetrotter.yaml"}
version: 1
configs:
  web:
    languages: [de, en, fr]
    inputs:
      - path: ./translations/**/*.toml
    usages:
      roots:
        - ../../apps/web
        - ../../packages/shared-components
```

- **`usages.roots`** are relative to the config file. Each config checks its own keys against its
  own roots, even when another config defines the same key.
- **`--usages`** paths are relative to the current directory, and replace the roots of every config
  the run reads.
- **Without either,** a config is not checked against any source.

### Which files are read

The scan follows `.ignore` and Git's ignore rules, each with its own switch:

- **`.ignore` files:** `--no-ignore`, or `usages.respect_ignore_files: false`;
- **`.gitignore`, Git's global excludes and `.git/info/exclude`:** `--no-gitignore`, or
  `usages.respect_gitignore: false`.

Hidden directories are read unless a rule excludes them, and no build or dependency directory is
skipped by name. The `.git` directory and the config's own generated files are never read.

The scan fails on:

- a root or a source file it cannot read;
- a source file over 4 MiB.

Exclude generated or vendored files with an ignore rule.

A syntax error in a source file does not stop the scan, since the bundled grammars do not know all
valid syntax either. The scan reads on behind the error, but does not check a call that contains
one outside of a type. When a key is reported as unused, a note names the files with syntax errors,
where the key may still be used. A script in a language without a parser, such as
`<script lang="coffee">`, is not read, and the note names its file too.

## Find unused keys

A key counts as used when its full spelling appears as a string literal in code: in a call, a
constant, a lookup table or a branch. Comments, documentation, types and regular expressions do not
count. A key with no such literal in its config's roots is reported as potentially unused, since the
scan does not prove that code runs.

A variant of a configured Rust output and a call of a function from the output for
[another language]({{< ref "outputs.md#other-languages" >}}) count as uses of their keys, since
deleting the key would break that code. The match is by name: a call of another function with the
same name counts too, and a function imported under another name does not. In C++, where functions
are often passed on without a call and macros hide calls, every mention of the name counts.
Generated files themselves do not keep keys alive.

When several configs read the same catalog section, one finding names every config it applies to.
A key unused by one config may still be used by another, perhaps under another prefix, so check all
of them before deleting a shared key.

### Supported languages

The scan parses each file as its language:

- **JavaScript and TypeScript,** with JSX and TSX, as React, Next.js and Remix use them;
- **Vue, Svelte and Astro,** whose scripts, template expressions, Vue's `v-bind(...)` in styles and
  Astro's `define:vars` are read as code, with findings at their place in the original file;
- **HTML templates,** with Angular interpolations, bound attributes, `translate` pipes, `@let`, and
  the control flow blocks `@if`, `@switch` and `@for`;
- **Inline templates** in JavaScript and TypeScript: the `template` of Angular's `@Component` is read
  like a template file. In any other string with that name, as in Vue's `defineComponent`, only the
  string literals count, and calls are not checked. The same goes for a template with a `${…}`;
- **Typst,** in markup and code;
- **Rust, Go, Python, Ruby, PHP, Java, Kotlin, Swift, Dart, Elixir, Lua, Zig and C#;**
- **C++,** in source, header, module and template files, `.h` included.

Files of other types, such as MDX, Razor and ERB, are not read as code, and neither are the
expressions of Blade templates. They are only searched for the keys that are reported as unused, up to
a size of 4 MiB. The finding names up to three files that contain the key, so that you can check them
before you delete it. A key without a dot, such as `title`, has to be in quotes there, since any text
can contain the word.

Server template engines that write HTML files, such as Jinja and Django templates, are not supported:
exclude their files with an ignore rule.

In a template, a plain attribute of a component is an argument, so the key in
`<Button label-key="cart.submit" />` counts. In an HTML element, as in `<p title="cart.submit">`, it is
text, and the key needs a reference in code to count. The name tells them apart: that of an HTML element
has only lowercase letters and digits, or also capital letters in an HTML file. Every other element is
taken for a component, and so is Vue's `component`.

In C++, only the preprocessor knows what a call is: `t("title")` can be a macro that makes another
key of it. So string literals, prefixes and generated functions count as everywhere, but no call is
checked against the catalog. The text of a `#define` is not code yet, so a key that is built in it,
as in `#define STATUS(kind) t("status." + kind)`, keeps no key alive.

In a Typst document, calls count in markup, such as `#t("invoice.title")`, and in code: `#let`
bindings, `#{ … }` blocks, function arguments, `context` expressions, show rules and code in math.
Prose, comments, raw text, strings in math, labels, references and `#import` paths never count.

### Translation functions

A call is a translation call when its callee is one of `usages.functions`. The default list is `t`,
`$t` and `translate`. A list of your own replaces it:

```yaml
usages:
  roots: [./src]
  functions: [t, i18n.lookup]
```

- **A name without a dot,** such as `t`, matches that function and the last member of a callee,
  such as `i18n.t`.
- **A dotted name,** such as `i18n.lookup`, matches only that whole callee. A C++ callee is written
  as in the code, such as `i18n->lookup`.

The match is by name, without resolving imports or types, so an unrelated function named `t` also
matches unless the list is narrower. The key is the call's first argument; in Typst, the first
positional one, so `t("cart.items", count: n)` works.

## Keys built at runtime

A call whose key is visibly built from a literal prefix, such as ``t(`dialog.${kind}`)`` or
`t("dialog." + kind)`, follows the dynamic policy, `usages.dynamic`:

- **`allow`, the default:** a prefix with a dot keeps every key under it alive, and nothing is
  reported.
- **`warn`:** the same, and the call is reported as `dynamic-usage` for review.
- **`deny`:** the call is reported as an error, and the prefix keeps no key alive.

`--dynamic-usages deny` overrides the policy of every config for one run.

A call with an opaque key, such as `t(key)`, `t(keys[kind])` or `t(getKey(value))`, adds no use and
is not reported, since the scan does not follow variables or function results. Where the key's
literal is written elsewhere, such as in a lookup table, that literal still counts.

A key built without a known prefix, such as ``t(`${kind}.title`)``, is reported under `warn` and
`deny`, but keeps no key alive. A config-wide `allow: ["lint:dynamic-usage"]` hides the
`dynamic-usage` findings without changing which keys count as used.

## Check translation calls

Every translation call with a literal key is checked against the catalog, except in C++:

- **`undefined-key`:** no catalog defines the key. For a key built from a literal prefix, such as
  `t("status." + kind)`, no key starts with that prefix.
- **`argument-mismatch`:** a declared argument is missing, an argument is passed that is not
  declared, or a literal value does not fit the declared type.

A literal fits these types:

- **a string:** `string` and `isodatetime`;
- **a number:** `number`, `integer` and `float`;
- **a boolean:** `boolean`.

`any` accepts every value, and the types of variables and other expressions are not inferred.

The scan reads the source rather than running it, so it checks calls in branches that never run.
A Typst compile, for example, checks only the calls it evaluates: `#if false [#t("headline")]`
compiles without an error, while `globetrotter lint` reports the call.

### Where arguments are read

Arguments are checked where the call's shape shows them:

- **Typst:** named arguments, as in `t("key", name: value)`. Only the key is checked when the call
  spreads `..arguments`, passes a positional value or has a content body.
- **JavaScript and TypeScript,** in Vue, Svelte, Astro and the scripts of HTML too: an object
  literal after the key, as in `t("key", { name })`, and a call without one passes no arguments.
  Only the key is checked when the object spreads or computes a property name, or is not a literal.
- **Python:** keyword arguments, as in `t("key", name=value)`. Only the key is checked when the call
  passes `*args`, `**kwargs` or another positional value.
- **Angular templates and every other language:** only the key is checked.

Other languages are checked for undefined keys only, since their translation libraries pass
arguments by position or mix them with options, such as Rails' `default:` and `scope:`. In
JavaScript, the object after the key must hold only template arguments: wrap a library `t` that
takes options there, or allow the lint on the keys it affects.

### Arguments the application supplies

Some arguments come from a wrapper rather than from each call. For example, a `t` that passes a
formality flag from the user's settings:

```ts
const t = (key, values) => translate(key, { is_formal: isFormal(), ...values });
t("greeting", { name });
```

List them in `usages.implied_arguments`, and a call may leave them out; a value a call does pass is
still checked. A name that no key of the config declares is reported as a likely typo.

```yaml
usages:
  roots: [./src]
  implied_arguments: [is_formal]
```

### The call policy

`usages.calls` decides how `undefined-key` and `argument-mismatch` are reported:

- **`allow`:** not at all;
- **`warn`, the default:** as warnings, or errors with `--strict`;
- **`deny`:** as errors.

`--call-usages deny` overrides it for one run. To adopt the checks in a project with many findings,
set `calls: allow` and fix them over time. Each code can also be allowed on its own, in the config
or on a key, where `allow = ["lint:argument-mismatch"]` accepts any arguments for that key.

### Several configs over the same files

Several configs can read the same file with different `functions`. A config recognizes a call when
its roots hold the file and its `functions` match the callee. Then:

- **an undefined key** is reported only when no config that recognizes the call defines it;
- **a mismatch** is reported only when every recognizing config that defines the key rejects the
  arguments;
- **a config that does not recognize the call** neither vouches for it nor reports it.

Each finding lists the configs that report it.

## Builds without the parsers

The parsers come with the `tree-sitter` Cargo feature, which `globetrotter-cli` turns on by
default and library users opt into. A binary built without it says so in a note, and falls back to
matching text:

- an exact key anywhere, in comments and types too, counts as a use;
- `${...}` prefixes are found without knowing whether they are in a call;
- undefined keys and argument mismatches are not checked.

The released binaries and `cargo install --locked globetrotter-cli` include the parsers.
