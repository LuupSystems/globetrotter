local i18n = require("i18n")
local translations = require("generated.translations")

print(i18n.render(i18n.load("en"), translations.inbox_greeting({ count = 3, name = "Ada" })))
