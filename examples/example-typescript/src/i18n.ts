import { readFileSync } from "node:fs";
import Handlebars from "handlebars";
import type { Translations } from "../generated/translations.ts";

export type Language = "en" | "de" | "fr";

type Text = { literal: string } | { template: string };

/** Loads one language: a string for each literal and a function for each template. */
export function load(language: Language): Translations {
  const file = new URL(`../generated/translations_${language}.json`, import.meta.url);
  const texts: Record<string, Text> = JSON.parse(readFileSync(file, "utf8")).translations;

  const translations = Object.entries(texts).map(([key, text]) => [
    key,
    // The texts are not HTML, so values are inserted as they are.
    "literal" in text ? text.literal : Handlebars.compile(text.template, { noEscape: true }),
  ]);
  return Object.fromEntries(translations);
}
