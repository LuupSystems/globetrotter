---
title: Generated outputs
weight: 4
description: What the runtime JSON and the generated bindings hold, how an application uses them, and whether to commit them.
---

# Generated outputs

One run writes runtime JSON and the bindings the compiler checks. Every file on this page is what
`globetrotter` writes for the catalog in [Getting started]({{< ref "getting-started.md" >}}), and
[Typst documents]({{< ref "typst.md" >}}) covers the Typst module.

## Runtime JSON

`globetrotter` writes one JSON file per language. Its `translations` object maps each full key to
its text, as a `template` when the key has arguments and as a `literal` otherwise:

{{% example "quickstart/generated/translations_en.json" %}}

Every language's file has the same keys, so an application picks a file at runtime without changing
a lookup. The files are plain data: load them with the JSON and template libraries the application
already uses, without a `globetrotter` library at runtime. A new wording only needs a new JSON file,
not a new build of the application.

## TypeScript

The TypeScript output declares a `Translations` type: one member per key, a string for a literal,
and a function of the declared arguments for a template:

{{% example "quickstart/generated/translations.ts" %}}

Type the object your application looks translations up in with it, and keep the JSON as the source
of the text. The compiler then checks every key and every argument, while the text stays out of the
JavaScript bundle. [`examples/example-typescript`](https://github.com/LuupSystems/globetrotter/tree/main/examples/example-typescript)
does this with Handlebars.

## Rust

The Rust output is an enum with one variant per key, holding that key's arguments with their
declared types, and a `key()` method that returns the full key:

{{% example "quickstart/generated/translations.rs" %}}

Every key and argument becomes a Rust identifier: `user.sign-in` becomes `UserSignIn`, and an argument
named `type` becomes `r#type`. A name that cannot, such as the key `404`, is an error, as are two
keys, or two arguments of one key, that become the same identifier.

The enum serializes as its arguments, so it is the data a template engine renders with. A minimal
lookup with [Handlebars](https://crates.io/crates/handlebars) and the JSON types of the
[`globetrotter-model`](https://docs.rs/globetrotter-model) crate:

```rust {title="src/i18n.rs"}
use globetrotter_model::json::{Translation as Text, Translations};
use handlebars::Handlebars;

mod generated {
    include!("generated/translations.rs");
}
pub use generated::Translation;

/// Renders `translation` from one language's JSON file.
pub fn render(json: &str, translation: &Translation<'_>) -> Result<String, Box<dyn std::error::Error>> {
    let catalog: Translations = serde_json::from_str(json)?;
    match &catalog.translations[translation.key()] {
        Text::Literal(text) => Ok(text.clone()),
        Text::Template(template) => Ok(Handlebars::new().render_template(template, translation)?),
    }
}
```

`render(json, &Translation::AppAccountGreeting { name: "Ada" })` then returns
`Welcome back, Ada!` for the English file, and a misspelled key or a missing `name` does not
compile. [`examples/example-rust`](https://github.com/LuupSystems/globetrotter/tree/main/examples/example-rust)
generates both files in a `build.rs` instead, and registers each template with Handlebars once.

## Other languages

The outputs for all other languages are one function per key. It takes the key's arguments with their declared types and
returns a message, which holds the full key and the arguments by their names in the templates:

{{< tabs group="language" >}}
{{< tab name="go" label="Go" >}}

```go
func AppAccountGreeting(name string) Message {
	return Message{Key: "app.account.greeting", Arguments: map[string]any{"name": name}}
}
```

{{< /tab >}}
{{< tab name="python" label="Python" >}}

```python
def app_account_greeting(*, name: str) -> Message:
    return Message("app.account.greeting", {"name": name})
```

{{< /tab >}}
{{< /tabs >}}

To show a message, look its key up in the language's JSON and render the text with its arguments.
The example of each language does this with a template library that is common there, and the one for
Zig with a few lines of its own:

| Example          | Output   | `user.sign-in` | `string`, `isodatetime` | `integer`, `number` | `float`    | `boolean`   | `any`            |
| ---------------- | -------- | -------------- | ----------------------- | ------------------- | ---------- | ----------- | ---------------- |
| [C++][cpp]       | `cpp`    | `user_sign_in` | `std::string`           | `std::int64_t`      | `double`   | `bool`      | `std::any`       |
| [C#][csharp]     | `csharp` | `UserSignIn`   | `string`                | `long`              | `double`   | `bool`      | `object?`        |
| [Dart][dart]     | `dart`   | `userSignIn`   | `String`                | `int`               | `double`   | `bool`      | `Object?`        |
| [Elixir][elixir] | `elixir` | `user_sign_in` | `String.t()`            | `integer()`         | `number()` | `boolean()` | `term()`         |
| [Go][golang]     | `golang` | `UserSignIn`   | `string`                | `int64`             | `float64`  | `bool`      | `any`            |
| [Java][java]     | `java`   | `userSignIn`   | `String`                | `long`              | `double`   | `boolean`   | `Object`         |
| [Kotlin][kotlin] | `kotlin` | `userSignIn`   | `String`                | `Long`              | `Double`   | `Boolean`   | `Any?`           |
| [Lua][lua]       | `lua`    | `user_sign_in` | `string`                | `integer`           | `number`   | `boolean`   | `any`            |
| [PHP][php]       | `php`    | `userSignIn`   | `string`                | `int`               | `float`    | `bool`      | `mixed`          |
| [Python][python] | `python` | `user_sign_in` | `str`                   | `int`               | `float`    | `bool`      | `object`         |
| [Ruby][ruby]     | `ruby`   | `user_sign_in` | `String`                | `Integer`           | `Float`    | `bool`      | `untyped`        |
| [Swift][swift]   | `swift`  | `userSignIn`   | `String`                | `Int`               | `Double`   | `Bool`      | `any Sendable`   |
| [Zig][zig]       | `zig`    | `userSignIn`   | `[]const u8`            | `i64`               | `f64`      | `bool`      | `std.json.Value` |

[cpp]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-cpp
[csharp]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-csharp
[dart]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-dart
[elixir]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-elixir
[golang]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-golang
[java]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-java
[kotlin]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-kotlin
[lua]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-lua
[php]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-php
[python]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-python
[ruby]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-ruby
[swift]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-swift
[zig]: https://github.com/LuupSystems/globetrotter/tree/main/examples/example-zig

- **Names:** a keyword that cannot be a name gets a trailing underscore, so an argument `for` is the
  parameter `for_` in Go. Keys and arguments have to start with a letter and use only ASCII letters,
  digits, spaces and `_-.:/`, and two of them that become the same name are an error.
- **Arguments:** C++, Go and Java take the arguments by position, sorted by name. Dart, Python, Ruby
  and Swift take them by name, and C#, Kotlin and PHP accept both. Elixir takes one map, Lua one table
  and Zig one struct literal; in Lua and Zig its fields keep the names of the arguments.
- **Checks:** PHP rejects a wrong type when the call runs, but converts a value such as `"3"` for a
  caller without `declare(strict_types=1)`. Elixir rejects it when the call runs, and its compiler
  warns about many of them. Ruby only checks the names; the types are RBS comments. Lua checks nothing
  by itself: the types are annotations for the
  [Lua language server](https://luals.github.io/), and a value that is `nil` is missing from the
  arguments.
- **Packages, namespaces and modules:** Go, Java and Kotlin need the `package` of the file, C++, C# and
  PHP its `namespace`, and Elixir and Ruby its `module`, as in
  `golang: { path: ./translations/translations.go, package: translations }`.
- **Classes:** in C#, Java, Kotlin, PHP and Swift the functions are members of a type that is named
  like the file, such as `Translations` in `Translations.java`. In PHP the message is an instance of
  that class, and in Elixir a tuple of the key and the arguments.
- **Several files:** every C++, Dart and Go file declares the type `Message`, so give each C++ file a
  namespace and each Go file a package of its own.
- **Nested modules in Ruby:** `module: User::Translations` opens the module inside `User`, so load
  `User` first.

## Commit or generate

Both work:

- **Commit the generated files** when the application should build without `globetrotter`
  installed. CI then regenerates them and fails on a difference, as
  [Continuous integration]({{< ref "ci.md#check-committed-output" >}}) shows.
- **Generate them during the build** when every build runs in an environment you control, such as
  a `build.rs` or a step before the compiler.

Either way, never edit a generated file by hand: the next run overwrites it, and the bindings say so
in their first lines. A file whose contents stay the same is not written again, so a run without
changes makes no compiler or dev server rebuild.

## Preview without writing

A dry run reads the config and the catalogs, checks the templates when `check_templates` is on, and
generates everything, but writes no file:

```sh
globetrotter --dry-run
```

It prints the file each output would write or leave unchanged. For a large catalog, `--max-keys N` runs on only the
first `N` keys of each config and warns that it did, so a partial run is never mistaken for a full
one. `globetrotter lint` runs the broader checks.
