import { readFileSync } from "node:fs";
import Handlebars from "handlebars";
import type { Translations } from "../generated/translations.ts";

export const languages = ["en", "de", "fr"] as const;
export type Language = (typeof languages)[number];

type Text = { literal: string } | { template: string };

/** Loads one language: a string for each literal and a function for each template. */
export function load(language: Language): Translations {
  const file = new URL(`../generated/translations_${language}.json`, import.meta.url);
  const texts: Record<string, Text> = JSON.parse(readFileSync(file, "utf8")).translations;

  const translations = Object.entries(texts).map(([key, text]): [string, unknown] => [
    key,
    "literal" in text
      ? text.literal
      : // The texts are not HTML, and a missing value must not leave a gap.
        Handlebars.compile(text.template, { noEscape: true, strict: true }),
  ]);
  // The JSON and the type are generated from the same catalog.
  return Object.fromEntries(translations) as Translations;
}
