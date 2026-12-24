### Globetrotter Python example

This example calls the functions that the `python` output generates and renders the texts with
[Jinja](https://jinja.palletsprojects.com/).

With `globetrotter` and [uv](https://docs.astral.sh/uv/) installed:

```bash
globetrotter
uv run mypy
uv run test_i18n.py
uv run main.py
```

In this repository, `task example:python` does the same with the checked-out `globetrotter`.
