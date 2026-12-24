local i18n = require("i18n")
local translations = require("generated.translations")

for language, expected in pairs({
  en = { "Inbox", "Hello Zoë & Co, you have 3 new messages." },
  de = { "Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten." },
  fr = { "Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages." },
}) do
  local texts = i18n.load(language)
  local title = i18n.render(texts, translations.inbox_title())
  local message = translations.inbox_greeting({ count = 3, name = "Zoë & Co" })
  local greeting = i18n.render(texts, message)
  assert(title == expected[1], title)
  assert(greeting == expected[2], greeting)
end
print("rendered every language")
