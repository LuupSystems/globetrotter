# Changelog

## Unreleased

## v0.2.0

- **Breaking: in Typst documents, a comment ends where it does in Handlebars, and whitespace control in it is an error.** `{{!--}}` and `{{!-- note --~}}` used to drop the text up to the next comment.
- **Breaking: in Typst documents, braces that do not match are an error**, as in Handlebars. `{{name}}}` printed the extra brace.
- **Breaking: in Typst documents, a string or bracketed segment that ends in a backslash is an error**, since the backslash escapes the closing quote or bracket.
- **Breaking: in the Rust library, `Language` is no longer an enum.** `Language::En` and the others are constants now, `parse` reads a language from text, and `Language::iter`, `Language::name` and `Language::try_from` for `&str` are gone.
- **A language can have a script and a region**, as in `pt-BR`, `es-419`, `zh-Hans` and `zh-Hant-TW`.
- **An error shows only its message and causes.** The place in the source code of `globetrotter` is only shown with a backtrace, as with `RUST_BACKTRACE=1`.
- **`lint` reads C++ sources**, `.h` files included. Their string literals, the generated functions, and prefixes such as `t("status." + kind)` count as uses of keys. Calls are not checked against the catalog, since a macro can make another key of them.
- **`lint` names the files with an unused key in their text that it does not read as code**, such as `.mdx`, `.erb` and `.blade.php`, so that a key they need is not deleted by mistake.
- **`lint` also reads `.kts`, `.rake` and `.phtml` files.** Keys that only they use were reported as unused.
- **In Typst documents, a quoted helper argument and a bracketed segment may hold braces and escaped delimiters**, as in `{{say "{{name}}"}}` and `{{say "a \"quote\""}}`. A `}}` inside one used to end the tag.
- **A syntax error in a source file no longer stops `lint`.** That includes valid syntax that the parsers do not know, such as `export * from "./data.json" with { type: "json" }`. The scan reads on behind it, and a note names such files if a key is reported as unused.
- **`lint` reads the inline templates of Angular and Vue components**, as in `template: "<p>{{ 'cart.submit' | translate }}</p>"`. Keys in them were reported as unused. In Angular's `@Component`, calls in the template are checked too, unless it has a `${…}`.
- **`lint` understands Handlebars sections**, such as `{{#items}}{{price}}{{/items}}`. The argument is no longer reported as unused, nor the fields of its items as undeclared.
- **`lint` compares the fields of arguments and items between languages, however they are written.** `{{i.price}}` with a block parameter and `{{price}}` are the same value, and one that a language leaves out is reported by its path, such as `items.price`.
- **`lint` reports only what the templates establish.** What a helper of the application makes of a value that it is given is unknown, so a name in the block of `{{#list items}}` is no longer reported as undeclared.
- **`format` keeps the line endings of a file.** In a checkout with CRLF, as Git for Windows can make it, `format --check` failed on formatted files.
- **`lint` finds keys in the Angular control flow blocks `@if`, `@switch` and `@for`, and in interpolations with `<`, `>` or `&&`.** They were reported as unused.
- **`lint` finds keys in the plain attributes of components** in Vue, Svelte, Astro and Angular templates, such as `<Button label-key="cart.submit" />` and `<i18n-t keypath="cart.terms">`. They were reported as unused.

## v0.1.0

- **Breaking: a config with an unknown key is refused.** The error points at the key and lists the accepted ones. Such keys used to be ignored, so a typo generated the wrong files or none.
- **Breaking: two outputs with the same path are an error, and so is an unknown placeholder in a JSON path**, such as `{{lang}}`. The outputs used to overwrite each other, and the placeholder became an empty name.
- **Breaking: a key that is defined twice in one file is an error**, for example as `["a.b"]` and as `[a.b]`. One of the definitions used to be dropped silently.
- **Breaking: an `exclude` that removes every file of an input is an error in strict mode**, like a path that matches nothing. Strict mode is the default.
- **Breaking: generating without a config file is an error.** It used to do nothing and succeed.
- **Breaking: `-i`, `--translation` is an option of `lint` and `format` only.** Write `globetrotter lint -i <FILE>` instead of `globetrotter -i <FILE> lint`.
- **Breaking: `format` fails on an invalid input pattern**, and with `--strict` also on one that matches no files. It used to skip them, so `format --check` could pass without checking every file.
- **Breaking: the generated Rust enum no longer implements `Deserialize`.** Reading a value back returned the first variant whose fields fit, not the one that was written.
- **Breaking: in the Rust library, `Outputs::with_binding(Target::…, path)` replaces `with_rust`, `with_typescript`, `with_typst`, `with_golang` and `with_python`.** `Executor::execute` replaces `execute_config`, and the features `golang`, `python` and `typst` are gone, because these outputs are always included.
- **Typed bindings for Go, Python, Java, Kotlin, C#, Swift, Dart, C++, Zig, PHP, Ruby, Elixir and Lua.** They have one function per key, which takes the key's arguments and returns them with the key. `examples/` has a tested project for each language.
- **`lint` counts a call of a generated function as a use of its key.**
- **`outputs.typescript` also accepts a plain path.**
- **Generating leaves files alone whose contents did not change**, and reports them as `unchanged`, so compilers and dev servers do not rebuild.
- **A write that fails leaves the old file as it was**, when generating and in `format`. A full disk used to leave a cut-off file behind.
- **Nothing is written until every output was generated.** An output that failed used to leave the others already updated.
- **Generated files keep the order of the inputs in the config.** With several input files, the order of the keys used to change from run to run.
- **A language that is listed twice in the config is generated once.**
- **With `strict: false`, a missing translation of a key with arguments is a `template` in the JSON files**, as its TypeScript type says. It used to be a `literal`, on which a call failed.
- **Rust bindings accept keywords as keys and arguments**, such as `type`. A name that cannot be an identifier is an error that names the key and the argument.
- **The Docker image starts.** Its binary was not executable.
- **`lint` knows the fields of an item in `{{#each}}` and `{{#with}}`.** `{{label}}` and `{{this.label}}` are no longer reported as undeclared arguments.
- **`export type * from "./types"` and a default in a Vue slot, such as `v-slot="{ size = 1 }"`, no longer stop `lint` from reading the sources.**
- **`format` keeps a comment below the last entry of a table with that table**, if a blank line or the end of the file follows. It used to move to the next table.
- **`format` puts a blank line between the first table and entries above it.** `format --check` can therefore fail once for a file that has such entries.
- **`format --dry-run` and `dry_run: true` in the config leave the translation files unchanged.** `format` used to rewrite them anyway.
- **`format` checks every file before it writes any.** An invalid file used to leave the ones before it already formatted.
- **`format` prints relative paths like the other commands**, unless `--absolute` or `print_absolute_paths` asks for absolute ones.
- **`--dry-run` prints the same output paths as a real run.**
- **In Typst documents, a block tag or comment on a line of its own no longer leaves an empty line**, as in Handlebars.
- **`--color` and `NO_COLOR` apply to everything that is printed.** Diagnostics in a pipe or a CI log are plain now, unless `--color always` is given.
- **`--log-format json` prints each log event as one JSON object per line.**
- **`RUST_LOG` sets the log filter.** Its value used to be reported as invalid.
- **`-h` and `--help` wrap to the width of the terminal.**
- **A command finishes its work when the reader of its output goes away**, as in `globetrotter 2>&1 | head -n 1`. It used to crash.
- **Inputs are found when the config's directory has characters such as `[` in its name, and on Windows network shares.** On Windows, an absolute `exclude` now also applies to files that a relative input selects.

## v0.0.18

- **The Homebrew cask clears the macOS quarantine without the stanza that Homebrew deprecated.**

## v0.0.17

- **The first published version with the changes of v0.0.16**, whose release failed.

## v0.0.16

- **Translations in Typst documents.** The `typst` output writes a module with the translations and their arguments, and a small Typst package in `runtime/typst` checks and renders them.
- **`lint` checks translation calls against the catalog.** The new codes are `undefined-key` and `argument-mismatch`. Such calls can fail a `lint` run that passed before; `usages.calls: allow` or `--call-usages allow` turns the check off.
- **`usages.implied_arguments` names arguments that a wrapper function adds**, so calls may leave them out.
- **`lint` reads Typst documents when it looks for used keys.**

## v0.0.15

- **Breaking: `usages.dynamic` covers only keys that are visibly put together**, such as `t("dialog." + kind)`. A variable or a function call as the key, such as `t(key)`, is no longer reported.
- **Unused keys are reported as potentially unused, and every key literal in the sources counts as a use**, wherever it appears.

## v0.0.14

- **Each config names the sources that use its keys in `usages.roots`.** `--usages` replaces the roots of every config.
- **`lint` finds used keys by parsing the sources**, in 16 languages and in Vue, Svelte, Astro and Angular templates. Comments and types no longer count as uses.
- **`usages.dynamic` and `--dynamic-usages` decide what happens to keys that are computed**: `allow`, `warn` or `deny`. The new code is `dynamic-usage`.
- **`--no-ignore` and `--no-gitignore` include ignored files when `lint` looks for used keys.**
- **`globetrotter.schema.json` describes the config file**, so editors can complete and check it.

## v0.0.13

- **`format` keeps comments that start with `#!` at the top of the file.**
- **`lint` skips the template checks when no `engine` is configured, and says so.** It used to assume Handlebars.
- **`engine` accepts any name in the config**, such as `engine: tera`, as `--engine` already did.
- **A list under `exclude` works.** Only a single pattern used to have an effect.
- **The error about a duplicate key points at the definitions of that key**, not at every key in the files.
- **An empty config prints a warning, and so do the `golang` and `python` outputs, which generate nothing yet.**

## v0.0.12

No user-facing changes.

## v0.0.11

- **Breaking: the `convert` command is gone.**
- **`globetrotter format` sorts the keys of translation files and cleans up blank lines.** Comments move with their keys. `--check` only reports unformatted files, and `--order` sets the direction.
- **`globetrotter lint` checks translation files without generating anything.** It reports missing languages, empty texts, invalid templates, placeholders that differ between languages, undeclared and unused arguments, conditions without an effect and duplicate texts.
- **`lint --usages <DIR>` reports keys that the sources never use.**
- **`allow = ["lint:duplicate"]` turns a check off** for a key, a table, a file or a whole config.
- **`lint --llm-judge` asks a language model whether the languages of a key say the same thing.** It is experimental and works with every OpenAI-compatible endpoint.
- **The argument types `boolean`, `integer` and `float`.**
- **Options such as `--config` also work after the command.**
- **`--strict`, `--check`, `--dry-run` and `--absolute` accept `=false`**, and the config accepts `dry_run` and `print_absolute_paths`. `strict` in the config used to have no effect.
- **`--engine` works.** Every value used to crash the command.
- **The generated Rust enum compiles with `any` arguments.**
- **A [documentation site](https://luupsystems.github.io/globetrotter/).**

## v0.0.10

- **Errors and warnings about the translation files are printed.** They used to be lost.

## v0.0.9

- **`prepend_relative_path` puts the path of an input file in front of its keys**, relative to the config.

## v0.0.8

- **The first version on crates.io with the changes of v0.0.6.**

## v0.0.7

- **The first binaries with the changes of v0.0.6.** This version is not on crates.io.

## v0.0.6

This version was tagged but never published.

- **Breaking: Homebrew installs a cask instead of a formula.** Use `brew install --cask LuupSystems/tap/globetrotter`.
- **Breaking: `convert --style` no longer accepts `toggle` and `alternating`.**
- **Binaries for Windows.**
- **The Rust library accepts a config that is built in code**, for example in a `build.rs`.
- **The generated Rust enum compiles when no argument is a string.** It used to have an unused lifetime.

## v0.0.5

- **The Linux binaries use the mimalloc allocator**, which is faster than the one of musl.

## v0.0.4

- **The Docker image holds the released binaries** instead of building them from source.

## v0.0.3

The first published version.

- **The Linux binaries are static**, so they do not depend on the system's glibc.

## v0.0.2

The initial version, which was tagged but never published.

- **Typed Rust and TypeScript bindings and one JSON file per language**, generated from translations in TOML.
- **`globetrotter convert` turns JSON, CSV and text files into translation files.**
