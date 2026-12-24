### Globetrotter TypeScript example

This example translates with the type that the `typescript` output generates and renders templates
with [Handlebars](https://handlebarsjs.com/).

- `globetrotter.yaml` generates one JSON file per language and `generated/translations.ts` from
  `translations.toml`.
- `src/i18n.ts` loads a language's JSON into an object of the generated `Translations` type, so the
  compiler knows every key and the values each template needs.
- `test/i18n.test.ts` renders every language, and holds lines that must stay type errors.

From the repository root, with [Task](https://taskfile.dev), Rust and Node.js 24 or newer:

```bash
task example:typescript
```

Then run it from this directory with `npm start`.
