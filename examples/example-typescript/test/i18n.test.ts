import assert from "node:assert/strict";
import { test } from "node:test";
import { languages, load, type Language } from "../src/i18n.ts";

const expected: Record<Language, string[]> = {
  en: ["Inbox", "Hello Zoë & Co, you have 3 new messages."],
  de: ["Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."],
  fr: ["Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."],
};

for (const language of languages) {
  test(`renders ${language}`, () => {
    const t = load(language);
    const texts: string[] = [t["inbox.title"], t["inbox.greeting"]({ name: "Zoë & Co", count: 3 })];
    assert.deepEqual(texts, expected[language]);
  });
}

// Never called: `npm run check` fails if one of these lines is no longer a type error.
function rejected(t: ReturnType<typeof load>) {
  // @ts-expect-error: no such key.
  t["inbox.subtitle"];
  // @ts-expect-error: `count` is missing.
  t["inbox.greeting"]({ name: "Ada" });
  // @ts-expect-error: `name` is missing.
  t["inbox.greeting"]({ count: 3 });
  // @ts-expect-error: `name` is a string.
  t["inbox.greeting"]({ name: 42, count: 3 });
  // @ts-expect-error: `count` is a number.
  t["inbox.greeting"]({ name: "Ada", count: "3" });
}
