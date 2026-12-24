import { parseArgs } from "node:util";
import { languages, translator } from "./i18n.ts";

const { values } = parseArgs({
  options: {
    language: { type: "string", short: "l", default: "en" },
    name: { type: "string", short: "n", default: "Ada" },
  },
});
const language = languages.find((language) => language === values.language);
if (!language) {
  throw new Error(`unknown language ${values.language}, expected one of ${languages.join(", ")}`);
}

const t = translator(language);
console.log(t("page.title"));
console.log(t("page.greeting", { name: values.name }));
console.log(t("page.unread", { count: 3 }));
