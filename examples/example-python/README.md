### Globetrotter Python example

This example translates with the functions that the `python` output generates and renders templates
with [pystache](https://github.com/PennyDreadfulMTG/pystache), whose `{{name}}` placeholders are the
same as in Handlebars.

- `globetrotter.yaml` generates one JSON file per language and `generated/translations.py` from
  `translations.toml`.
- `i18n.py` loads a language's JSON and renders a generated message.
- `test_i18n.py` renders every language, and holds calls that must stay errors for
  [mypy](https://mypy-lang.org/).

From the repository root, with [Task](https://taskfile.dev), Rust and
[uv](https://docs.astral.sh/uv/):

```bash
task example:python
```

Then run it from this directory with `uv run main.py`.
