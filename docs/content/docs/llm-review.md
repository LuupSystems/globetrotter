---
title: LLM drift review
weight: 8
description: Let a language model compare each key's languages and flag a translation that tells the user something different, with a local or hosted model.
---

# LLM drift review

The [lint checks]({{< ref "linting.md" >}}) catch structural mistakes, such as a missing language
or a placeholder that differs. They cannot tell that a German text says "delete" where the English
one says "archive". With `--llm-judge`, `globetrotter lint` asks a language model about each key:
it sends all of the key's languages in one prompt, and the model flags any language that tells the
user something different.

The review is experimental and advisory. Its findings are notes with the model's reason, and never
make `lint` fail. It is tuned to miss little, so expect findings that turn out to be fine.

## Run it

The model runs behind any OpenAI-compatible endpoint. By default, that is a local
[Ollama](https://ollama.com/) at `http://localhost:11434/v1` with `gemma4:12b`:

```sh
globetrotter lint --llm-judge
```

A hosted endpoint takes its address, model and the environment variable that holds its key:

```sh
globetrotter lint --llm-judge \
  --llm-base-url https://api.example.com/v1 \
  --llm-model my-model \
  --llm-api-key-env MY_API_KEY
```

Try a model or a prompt on the first 25 keys before paying for a full run:

```sh
globetrotter lint --llm-judge --max-keys 25
```

## Choose a model

The model matters more than any other setting:

- **4B-class models do not work well:** in testing they missed real drift and invented reasons
  against correct translations.
- **`gemma4:12b` and `qwen3.5:9b`** (Q4 quantization, 4K context) both worked well in testing at
  the default `--llm-effort medium`, and `gemma4:12b` was the more reliable. Larger and hosted
  models work too.
- **The prompt interacts with the model:** the same wording can make one model stricter and another
  noisier. When you switch models, consider a prompt of your own with `--llm-prompt <FILE>`, which
  must contain the `{key}` and `{languages}` placeholders.

Check a model against keys from your own catalog, and keep the temperature at its default `0`, so
verdicts stay the same from run to run.

## Read the findings

Each finding shows the model's confidence as a colored percentage. Every finding is reported by
default; `--llm-min-confidence 0.6` hides those below 60%. The confidence is the model's own and only
loosely calibrated, so treat it as an order in which to look at findings, not as a probability.

Turn the review off for a key whose languages differ on purpose:

```toml
[marketing.tagline]
en = "Travel light"
de = "Mit leichtem Gepäck"
allow = ["lint:llm-drift"]
```

## The verdict cache

Verdicts are cached by the content they judged, so a second run only asks about keys that changed.
The confidence filter applies after the cache, so a new `--llm-min-confidence` takes effect at once,
without a request.

- **Where:** a `globetrotter` folder in the user cache directory, such as `~/.cache/globetrotter` on
  Linux; `--cache-dir` or `GLOBETROTTER_CACHE_DIR` moves it.
- **How many:** at most 100,000 verdicts, dropping the least recently used;
  `--llm-cache-capacity 0` turns the cache off.

## In CI

Keep the review out of a required check. It depends on a model being reachable, and its findings
are suggestions. A separate, optional job can show them on a pull request without making the
deterministic checks depend on it. It does not replace a translator's review either: a small or
poorly matched model both misses real errors and reports false ones.

The [CLI reference]({{< ref "cli.md#lint" >}}) lists every `--llm-*` option with its default.
