### Globetrotter Go example

This example translates with the functions that the `golang` output generates and renders templates
with [mustache](https://github.com/cbroglie/mustache), whose `{{name}}` placeholders are the same as
in Handlebars.

- `globetrotter.yaml` generates one JSON file per language and `translations/translations.go` from
  `translations.toml`.
- `i18n.go` embeds the JSON files and renders a generated message in one language.
- `main_test.go` renders every language, and stops compiling if a function takes other arguments.

The functions take their arguments by position, sorted by name.

From the repository root, with [Task](https://taskfile.dev), Rust and Go 1.24 or newer:

```bash
task example:golang
```

Then run it from this directory with `go run .`.
