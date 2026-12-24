import { readFileSync } from "node:fs";
import Handlebars from "handlebars";
import type { Translations } from "../generated/translations.ts";

export const languages = ["en", "de", "fr"] as const;
export type Language = (typeof languages)[number];

/** The values a key needs: one object for a template, nothing for a literal. */
type Values<Key extends keyof Translations> = Translations[Key] extends (values: infer V) => string
  ? [values: V]
  : [];

type Text = { literal: string } | { template: string };

/** Loads one language's texts and returns the function that translates a key. */
export function translator(language: Language) {
  const file = new URL(`../generated/translations_${language}.json`, import.meta.url);
  const { translations } = JSON.parse(readFileSync(file, "utf8")) as {
    translations: Record<keyof Translations, Text>;
  };

  return <Key extends keyof Translations>(key: Key, ...[values]: Values<Key>): string => {
    const text = translations[key];
    // The texts are not HTML, so values are inserted as they are.
    return "literal" in text
      ? text.literal
      : Handlebars.compile(text.template, { noEscape: true, strict: true })(values);
  };
}
