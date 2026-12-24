alias Example.{Texts, Translations}

"en"
|> Texts.load()
|> Texts.render(Translations.inbox_greeting(%{count: 3, name: "Ada"}))
|> IO.puts()
