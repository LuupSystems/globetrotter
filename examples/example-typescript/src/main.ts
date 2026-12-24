import { load } from "./i18n.ts";

const t = load("en");
console.log(t["inbox.title"]);
console.log(t["inbox.greeting"]({ name: "Ada", count: 3 }));
