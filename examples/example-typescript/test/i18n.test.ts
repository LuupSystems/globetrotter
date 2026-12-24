import assert from "node:assert/strict";
import { test } from "node:test";
import { translator } from "../src/i18n.ts";

test("renders literals and templates in every language", () => {
  const render = (language: "en" | "de" | "fr") => {
    const t = translator(language);
    return [t("page.title"), t("page.greeting", { name: "Zoë & Co" }), t("page.unread", { count: 3 })];
  };
  assert.deepEqual(render("en"), ["Your inbox", "Hello Zoë & Co", "3 unread messages"]);
  assert.deepEqual(render("de"), ["Dein Posteingang", "Hallo Zoë & Co", "3 ungelesene Nachrichten"]);
  assert.deepEqual(render("fr"), ["Votre boîte de réception", "Bonjour Zoë & Co", "3 messages non lus"]);
});

// `npm run check` fails if one of these calls is no longer a type error.
// They are never run.
export function rejectedCalls(translate: ReturnType<typeof translator>) {
  // @ts-expect-error: no such key.
  translate("page.subtitle" as const);
  // @ts-expect-error: `name` is missing.
  translate("page.greeting", {});
  // @ts-expect-error: `count` is a number.
  translate("page.unread", { count: "3" });
}
