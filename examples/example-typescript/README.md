### Globetrotter TypeScript example

This example translates with the types that the `typescript` output generates and renders templates
with [Handlebars](https://handlebarsjs.com/).

- `globetrotter.yaml` generates one JSON file per language and `generated/translations.ts` from
  `translations.toml`.
- `src/i18n.ts` loads a language's JSON and returns a function `t(key, values)`. The generated
  `Translations` type decides which keys exist and which values each one needs.
- `test/i18n.test.ts` renders every language, and holds calls that must stay type errors.

```bash
# From the repository root; requires Node.js 24 or newer.
task example:typescript

# Or step by step, from this directory:
npm ci
globetrotter
globetrotter lint
npm run check
npm test
npm start -- --language fr --name Marie
```

`globetrotter lint` reads `src` as well, so it also reports a key that no code uses.
